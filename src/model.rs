//! The two small models that make search understand meaning. They run on the CPU, inside this program, and nothing is
//! sent anywhere. Until they are downloaded, search works with words alone.

use crate::store::DIMENSIONS;
use anyhow::{Result, anyhow, bail, ensure};
use ort::{
    environment::Environment,
    session::{
        Session,
        builder::{AutoDevicePolicy, GraphOptimizationLevel, PrepackedWeights, SessionBuilder},
    },
    value::Tensor,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, SeekFrom, Write},
    path::{Path, PathBuf},
    sync::{
        Arc, LazyLock, Mutex, MutexGuard,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};
use tokenizers::{EncodeOptions, Tokenizer, TruncationParams};

use crate::recall::lock;

mod tables;

/// A file at a fixed revision, with the hash it must have.
struct Remote {
    model: &'static str,
    revision: &'static str,
    file: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const EMBED: Remote = Remote {
    model: "hotchpotch/bekko-embedding-v1-a8m",
    revision: "c721113d59a1d91b447450324f51c4b3332c924a",
    file: "onnx/model.onnx",
    bytes: 130_099_079,
    sha256: "96d8cc6199e96357b21b2fb12f6d7ffd2d4abc7b182fe94b5468fbd6dc819af7",
};

const RERANK: Remote = Remote {
    model: "hindsight-ai/hs-rerank-1",
    revision: "6bc7caf42bfcd5873ed76309cd0785cb1f550f51",
    file: "onnx/model.onnx",
    bytes: 160_582_339,
    sha256: "c866580692c6bf274b11ca622db4329f4cbfd6f08f96af964badc31d748ef243",
};

/// How a text becomes the numbers that a model reads. The file of the other model says the same, so both use this one.
const WORDS: Remote = Remote {
    model: "hotchpotch/bekko-embedding-v1-a8m",
    revision: "c721113d59a1d91b447450324f51c4b3332c924a",
    file: "tokenizer.json",
    bytes: 34_363_442,
    sha256: "8bd47075711f75a143d1b78e01a41cc65c1c591b00d3cfeffc23db07adce1392",
};

const ALL: [&Remote; 3] = [&EMBED, &RERANK, &WORDS];

/// Names the model that makes the vectors.
pub const READER: &str = EMBED.sha256;

/// For the first word of the server's answer, and for all of it. What came until then is kept for the next try.
const ANSWER: Duration = Duration::from_secs(30);
const WHOLE: Duration = Duration::from_secs(30 * 60);

/// Longer passages are cut here. Ours are far shorter.
const MOST_TOKENS: usize = 512;

pub struct Models {
    folder: PathBuf,
    embed: Mutex<Option<Network>>,
    rerank: Mutex<Option<Network>>,
    words: Mutex<Option<Arc<Tokenizer>>>,
    /// Bytes on disk so far.
    done: AtomicU64,
    /// Questions being answered now.
    asked: AtomicUsize,
    /// The hashes of files that did not load although nothing is wrong with them. They are not read again to find out.
    whole: Mutex<HashSet<&'static str>>,
}

/// A question is being answered until this is dropped.
pub struct Asking<'a>(&'a AtomicUsize);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}

/// The same model several times, for as many texts at once.
struct Network(Vec<Session>);

impl Remote {
    fn name(&self) -> String {
        format!("{}-{}", &self.sha256[..12], self.file.rsplit('/').next().unwrap_or(self.file))
    }

    fn path(&self, folder: &Path) -> PathBuf {
        folder.join(self.name())
    }

    /// Where its authors keep it, and our copy for when it cannot be had there.
    fn urls(&self) -> [String; 2] {
        [
            format!("https://huggingface.co/{}/resolve/{}/{}", self.model, self.revision, self.file),
            format!("https://github.com/AradHajari/vixi-memory/releases/download/models/{}", self.name()),
        ]
    }

    /// Whether the whole file is there. Its hash was checked when it came; reading all of it at each start would take long.
    fn is_here(&self, folder: &Path) -> bool {
        self.path(folder).metadata().is_ok_and(|data| data.len() == self.bytes)
    }

    /// From the first of these places that has it. If none has, the first one says why.
    fn fetch_any(&self, urls: &[String], folder: &Path, done: &AtomicU64, is_wanted: &dyn Fn() -> bool) -> Result<()> {
        let before = done.load(Relaxed);
        let mut why = None;
        for url in urls {
            done.store(before, Relaxed);
            match self.fetch(url, folder, done, is_wanted) {
                Err(error) if is_wanted() => why.get_or_insert(error),
                result => return result,
            };
        }
        why.map_or(Ok(()), Err)
    }

    /// Continues a download that was cut off, and keeps the file only if its hash is right.
    fn fetch(&self, url: &str, folder: &Path, done: &AtomicU64, is_wanted: &dyn Fn() -> bool) -> Result<()> {
        if self.is_here(folder) {
            done.fetch_add(self.bytes, Relaxed);
            return Ok(());
        }
        let path = self.path(folder);
        let part = path.with_extension("part");
        // Not `append`: Windows does not let such a file be emptied.
        let mut file = File::options().read(true).write(true).create(true).truncate(false).open(&part)?;
        let mut have = file.seek(SeekFrom::End(0))?;
        if have < self.bytes {
            let request = ureq::get(url).header("Range", format!("bytes={have}-")).config();
            let request = request.timeout_connect(Some(ANSWER)).timeout_recv_response(Some(ANSWER));
            let mut answer = request.timeout_recv_body(Some(WHOLE)).build().call()?;
            if answer.status() != 206 {
                // The server sends all of it again.
                file.set_len(0)?;
                file.rewind()?;
                have = 0;
            }
            done.fetch_add(have, Relaxed);
            have += pump(&mut answer.body_mut().with_config().limit(self.bytes + 1).reader(), |bytes| {
                ensure!(is_wanted(), "it was turned off");
                file.write_all(bytes)?;
                done.fetch_add(bytes.len() as u64, Relaxed);
                Ok(())
            })?;
            ensure!(have >= self.bytes, "the connection was cut");
        }
        file.rewind()?;
        if hash_of(&mut file)? != (self.bytes, self.sha256.to_string()) {
            drop(file);
            fs::remove_file(&part)?;
            bail!("a file arrived damaged and was deleted");
        }
        // On the disk before it gets its name, so that a power cut cannot leave a file that only looks right.
        file.sync_all()?;
        drop(file);
        Ok(fs::rename(part, path)?)
    }
}

/// The size and the SHA-256 of what follows in a file.
fn hash_of(file: &mut File) -> Result<(u64, String)> {
    let mut hash = Sha256::new();
    let bytes = pump(file, |bytes| {
        hash.update(bytes);
        Ok(())
    })?;
    Ok((bytes, data_encoding::HEXLOWER.encode(&hash.finalize())))
}

/// Hands over everything a reader has, piece by piece, and says how much it was.
fn pump(from: &mut impl Read, mut to: impl FnMut(&[u8]) -> Result<()>) -> Result<u64> {
    let mut buffer = vec![0; 1 << 16];
    let mut total = 0;
    loop {
        let n = from.read(&mut buffer)?;
        if n == 0 {
            return Ok(total);
        }
        to(&buffer[..n])?;
        total += n as u64;
    }
}

impl Models {
    pub fn new(folder: PathBuf) -> Models {
        Models {
            folder,
            embed: Mutex::default(),
            rerank: Mutex::default(),
            words: Mutex::default(),
            done: AtomicU64::new(0),
            asked: AtomicUsize::new(0),
            whole: Mutex::default(),
        }
    }

    pub fn asking(&self) -> Asking<'_> {
        self.asked.fetch_add(1, Relaxed);
        Asking(&self.asked)
    }

    /// Someone who waits for an answer goes before reading that can wait.
    pub fn let_questions_first(&self) {
        while self.asked.load(Relaxed) > 0 {
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    pub fn ready(&self) -> bool {
        ALL.iter().all(|file| file.is_here(&self.folder))
    }

    /// Bytes downloaded and bytes in all.
    pub fn progress(&self) -> (u64, u64) {
        let total = ALL.iter().map(|file| file.bytes).sum();
        (if self.ready() { total } else { self.done.load(Relaxed) }, total)
    }

    /// It ends when the models are no longer wanted, and what is there by then stays for the next time.
    pub fn download(&self, is_wanted: &dyn Fn() -> bool) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        self.done.store(0, Relaxed);
        ALL.iter().try_for_each(|file| file.fetch_any(&file.urls(), &self.folder, &self.done, is_wanted))
    }

    /// Frees about 700 MB. The next question loads the models again.
    pub fn rest(&self) {
        *lock(&self.embed) = None;
        *lock(&self.rerank) = None;
        *lock(&self.words) = None;
    }

    /// Loads all of it at the same time, for a question, which needs both models. If that fails, whoever uses them says why.
    pub fn wake(&self) {
        std::thread::scope(|scope| {
            scope.spawn(|| self.words().map(drop));
            scope.spawn(|| self.load(&self.rerank, &RERANK).map(drop));
            self.load(&self.embed, &EMBED).map(drop).ok();
        });
    }

    /// One vector for each text: its direction in 384 dimensions, a byte each.
    pub fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<i8>>> {
        let encoded = self.words()?.encode(texts, &options()).wait().map_err(anyhow::Error::msg)?;
        let mut network = self.load(&self.embed, &EMBED)?;
        network.as_mut().unwrap().run(encoded.iter().map(|text| text.ids()).collect(), |values| {
            // One vector for the text, or one for each token that we average.
            let mut sum = [0f32; DIMENSIONS];
            for token in values.chunks(DIMENSIONS) {
                sum.iter_mut().zip(token).for_each(|(sum, v)| *sum += v);
            }
            let norm = sum.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
            sum.iter().map(|v| (v / norm * 127.0).round() as i8).collect()
        })
    }

    /// How well each passage answers the question: higher is better, and the scale is the same for every question.
    pub fn rerank(&self, question: &str, passages: Vec<String>) -> Result<Vec<f32>> {
        let pairs: Vec<(String, String)> =
            passages.into_iter().map(|passage| (question.to_string(), passage)).collect();
        let encoded = self.words()?.encode(pairs, &options()).wait().map_err(anyhow::Error::msg)?;
        let mut network = self.load(&self.rerank, &RERANK)?;
        network.as_mut().unwrap().run(encoded.iter().map(|pair| pair.ids()).collect(), |values| values[0])
    }

    fn load<'a>(&self, slot: &'a Mutex<Option<Network>>, file: &Remote) -> Result<MutexGuard<'a, Option<Network>>> {
        let mut slot = lock(slot);
        if slot.is_none() {
            *slot = Some(self.open(file, Network::load)?);
        }
        Ok(slot)
    }

    fn words(&self) -> Result<Arc<Tokenizer>> {
        let mut slot = lock(&self.words);
        if slot.is_none() {
            let load = |path: &Path| tokenizers::from_file(path).map_err(anyhow::Error::msg);
            *slot = Some(Arc::new(self.open(&WORDS, load)?));
        }
        Ok(slot.clone().unwrap())
    }

    fn open<T>(&self, file: &Remote, load: impl Fn(&Path) -> Result<T>) -> Result<T> {
        let loaded = load(&file.path(&self.folder));
        if loaded.is_err() {
            self.throw_away_if_damaged(file)?;
        }
        loaded
    }

    /// Reads a file that did not load, and deletes it if it is not what it should be, so that it comes again.
    fn throw_away_if_damaged(&self, file: &Remote) -> Result<()> {
        let (mut whole, path) = (lock(&self.whole), file.path(&self.folder));
        if whole.contains(file.sha256) || !path.exists() {
            return Ok(());
        }
        if hash_of(&mut File::open(&path)?)?.1 == file.sha256 {
            whole.insert(file.sha256);
        } else {
            eprintln!("{} is damaged and is downloaded again", path.display());
            fs::remove_file(path)?;
        }
        Ok(())
    }
}

fn options() -> EncodeOptions {
    // The files ask for padding, which would count as text.
    EncodeOptions::default().without_padding().with_truncation(TruncationParams::new(MOST_TOKENS))
}

impl Network {
    fn load(model: &Path) -> Result<Network> {
        static RUNTIME: LazyLock<Environment> =
            LazyLock::new(|| ort::init().with_telemetry(false).build().expect("ONNX Runtime is part of this program"));
        // Half the cores, at most four: search stays quick and the person's work does not slow down. Each reads a text of
        // its own, which is much faster than all of them sharing the work on one, above all when the computer is busy.
        let cores = std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4));
        let (tables, weights) = (tables::of(&fs::read(model)?), PrepackedWeights::new());
        let start = || -> std::result::Result<Session, String> {
            let says = |error: ort::Error<SessionBuilder>| error.to_string();
            let builder = Session::builder(&RUNTIME).map_err(|error| error.to_string())?;
            // On a Mac, the automatic choice includes Core ML, which cannot run these models.
            let builder = builder.with_auto_device(AutoDevicePolicy::PreferCPU).map_err(says)?;
            let builder = builder.with_optimization_level(GraphOptimizationLevel::Level3).map_err(says)?;
            let mut builder = builder.with_prepacked_weights(&weights).map_err(says)?;
            for (name, table) in &tables {
                builder = builder.with_initializer(name, table.clone()).map_err(says)?;
            }
            builder.with_intra_threads(1).map_err(says)?.commit_from_file(model).map_err(|error| error.to_string())
        };
        let sessions = (0..cores).map(|_| start()).collect::<std::result::Result<_, _>>();
        Ok(Network(sessions.map_err(|error| anyhow!("The search model does not start: {error}"))?))
    }

    /// What the model says about each text, in the order of the texts.
    fn run<T: Send>(&mut self, texts: Vec<&[u32]>, read: impl Fn(&[f32]) -> T + Sync) -> Result<Vec<T>> {
        let next = AtomicUsize::new(0);
        let work = |session: &mut Session| {
            let mut out = vec![];
            while let at = next.fetch_add(1, Relaxed)
                && let Some(text) = texts.get(at)
            {
                let ids: Vec<i64> = text.iter().map(|id| *id as i64).collect();
                let (shape, mask) = ([1, ids.len()], vec![1i64; ids.len()]);
                let inputs = ort::inputs!["input_ids" => Tensor::from_array((shape, ids))?, "attention_mask" => Tensor::from_array((shape, mask))?];
                out.push((at, read(session.run(inputs)?[0].try_extract_tensor::<f32>()?.1)));
            }
            Ok(out)
        };
        let mut all: Vec<(usize, T)> = std::thread::scope(|scope| {
            let workers: Vec<_> = self.0.iter_mut().map(|session| scope.spawn(|| work(session))).collect();
            workers.into_iter().map(|worker| worker.join().unwrap()).collect::<Result<Vec<_>>>()
        })?
        .into_iter()
        .flatten()
        .collect();
        all.sort_by_key(|(at, _)| *at);
        Ok(all.into_iter().map(|(_, value)| value).collect())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{
        io::{BufRead, BufReader},
        net::TcpListener,
    };

    const TEXT: &[u8] = b"all the weights of a small model";
    const SMALL: Remote = Remote {
        model: "",
        revision: "",
        file: "model.onnx",
        bytes: TEXT.len() as u64,
        sha256: "0425f1b6c3ff85b93321d20dcbf0d43c9ae227fa53f43fa96d0b44a5560e10ee",
    };

    /// Answers one download after the other with these heads and bodies, and gives its address.
    fn server(answers: Vec<(&'static str, &'static [u8])>) -> String {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/", listener.local_addr().unwrap());
        std::thread::spawn(move || {
            for (status, body) in answers {
                let (mut stream, _) = listener.accept().unwrap();
                let request = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
                request.take_while(|line| !line.is_empty()).for_each(drop);
                let head = format!("HTTP/1.1 {status}\r\nconnection: close\r\ncontent-length: {}\r\n\r\n", body.len());
                stream.write_all(&[head.as_bytes(), body].concat()).unwrap();
            }
        });
        url
    }

    #[test]
    fn a_download_goes_on_where_it_stopped_or_starts_again() {
        for (status, body) in [("206 Partial Content", &TEXT[10..]), ("200 OK", TEXT)] {
            let (folder, done) = (tempfile::tempdir().unwrap(), AtomicU64::new(0));
            let path = SMALL.path(folder.path());
            fs::write(path.with_extension("part"), &TEXT[..10]).unwrap();
            // A file of the wrong size in its place does not count.
            fs::write(&path, "").unwrap();
            SMALL.fetch(&server(vec![(status, body)]), folder.path(), &done, &|| true).unwrap();
            assert_eq!(fs::read(&path).unwrap(), TEXT, "{status}");
            assert_eq!(done.load(Relaxed), SMALL.bytes, "{status}");
        }
    }

    #[test]
    fn what_was_cut_off_is_kept_and_what_is_damaged_is_not() {
        let (folder, done) = (tempfile::tempdir().unwrap(), AtomicU64::new(0));
        let url = server(vec![("206 Partial Content", &TEXT[..9]), ("206 Partial Content", &[0; TEXT.len() - 9])]);
        let part = SMALL.path(folder.path()).with_extension("part");
        assert!(SMALL.fetch(&url, folder.path(), &done, &|| true).unwrap_err().to_string().contains("cut"));
        assert_eq!(fs::read(&part).unwrap(), &TEXT[..9]);
        assert!(SMALL.fetch(&url, folder.path(), &done, &|| true).unwrap_err().to_string().contains("damaged"));
        assert!(!part.exists() && !SMALL.is_here(folder.path()));
    }

    #[test]
    fn what_the_first_place_does_not_have_comes_from_the_second() {
        let (folder, done) = (tempfile::tempdir().unwrap(), AtomicU64::new(5));
        // The first one breaks off, and the second goes on from there.
        let urls = [vec![("200 OK", &TEXT[..9])], vec![("206 Partial Content", &TEXT[9..])]].map(server);
        SMALL.fetch_any(&urls, folder.path(), &done, &|| true).unwrap();
        assert_eq!(fs::read(SMALL.path(folder.path())).unwrap(), TEXT);
        assert_eq!(done.load(Relaxed), 5 + SMALL.bytes);

        let folder = tempfile::tempdir().unwrap();
        let urls = [vec![("404 Not Found", &TEXT[..0])], vec![("500 Internal Server Error", &TEXT[..0])]].map(server);
        let error = SMALL.fetch_any(&urls, folder.path(), &done, &|| true).unwrap_err();
        assert!(error.to_string().contains("404"), "{error}");
    }

    #[test]
    fn a_download_that_is_turned_off_ends_and_keeps_what_came() {
        let (folder, done) = (tempfile::tempdir().unwrap(), AtomicU64::new(0));
        let part = SMALL.path(folder.path()).with_extension("part");
        fs::write(&part, &TEXT[..10]).unwrap();
        let url = server(vec![("206 Partial Content", &TEXT[10..])]);
        assert!(SMALL.fetch(&url, folder.path(), &done, &|| false).is_err());
        assert_eq!(fs::read(&part).unwrap(), &TEXT[..10]);
    }

    /// Needs the models: `VIXI_MEMORY_MODELS=folder cargo test --release -- --ignored`.
    #[test]
    #[ignore]
    fn the_models_read_a_text_the_same_way_alone_and_in_company() {
        let models = Models::new(std::env::var("VIXI_MEMORY_MODELS").unwrap().into());
        models.download(&|| true).unwrap();
        let texts = [
            "Which package manager do we use?",
            "Always install with pnpm, never npm.",
            "The manager signed the package.",
        ];
        let texts = texts.map(String::from).to_vec();
        let cosine =
            |a: &[i8], b: &[i8]| a.iter().zip(b).map(|(a, b)| *a as f32 * *b as f32).sum::<f32>() / (127.0 * 127.0);
        let together = models.embed(texts.clone()).unwrap();
        for (text, vector) in texts.iter().zip(&together) {
            assert!(cosine(&models.embed(vec![text.clone()]).unwrap()[0], vector) > 0.99);
        }
        // What the model's authors' own code gives for these three.
        assert!((cosine(&together[0], &together[1]) - 0.273).abs() < 0.01);
        assert!((cosine(&together[0], &together[2]) - 0.564).abs() < 0.01);
        // The second model puts the answer before the sentence that only shares its words.
        let scores = models.rerank(&texts[0], texts[1..].to_vec()).unwrap();
        assert!(scores[0] > scores[1], "{scores:?}");
        assert!((models.rerank(&texts[0], vec![texts[1].clone()]).unwrap()[0] - scores[0]).abs() < 0.01);
    }
}
