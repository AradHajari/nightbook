//! The two small models that make search understand meaning. They run on the CPU, inside this program, and nothing is
//! sent anywhere. Until they are downloaded, search works with words alone.

use anyhow::{Result, anyhow, bail, ensure};
use ort::{
    environment::Environment,
    session::{
        Session,
        builder::{AutoDevicePolicy, GraphOptimizationLevel, SessionBuilder},
    },
    value::Tensor,
};
use sha2::{Digest, Sha256};
use std::{
    collections::HashSet,
    fs::{self, File},
    io::{Read, Seek, Write},
    path::{Path, PathBuf},
    sync::{
        LazyLock, Mutex, MutexGuard,
        atomic::{AtomicU64, AtomicUsize, Ordering::Relaxed},
    },
    time::Duration,
};
use tokenizers::{EncodeOptions, Tokenizer, TruncationParams};

use crate::recall::lock;

/// A file at a fixed revision, with the hash it must have.
struct Remote {
    model: &'static str,
    revision: &'static str,
    file: &'static str,
    bytes: u64,
    sha256: &'static str,
}

const EMBED: [Remote; 2] = [
    Remote {
        model: "hotchpotch/bekko-embedding-v1-a8m",
        revision: "c721113d59a1d91b447450324f51c4b3332c924a",
        file: "onnx/model.onnx",
        bytes: 130_099_079,
        sha256: "96d8cc6199e96357b21b2fb12f6d7ffd2d4abc7b182fe94b5468fbd6dc819af7",
    },
    Remote {
        model: "hotchpotch/bekko-embedding-v1-a8m",
        revision: "c721113d59a1d91b447450324f51c4b3332c924a",
        file: "tokenizer.json",
        bytes: 34_363_442,
        sha256: "8bd47075711f75a143d1b78e01a41cc65c1c591b00d3cfeffc23db07adce1392",
    },
];

const RERANK: [Remote; 2] = [
    Remote {
        model: "hindsight-ai/hs-rerank-1",
        revision: "6bc7caf42bfcd5873ed76309cd0785cb1f550f51",
        file: "onnx/model.onnx",
        bytes: 160_582_339,
        sha256: "c866580692c6bf274b11ca622db4329f4cbfd6f08f96af964badc31d748ef243",
    },
    Remote {
        model: "hindsight-ai/hs-rerank-1",
        revision: "6bc7caf42bfcd5873ed76309cd0785cb1f550f51",
        file: "tokenizer.json",
        bytes: 34_363_188,
        sha256: "609d8f4c067cd3950f88594c5a802616cea245823836ef5848ee4fc40aab5b6f",
    },
];

/// Names the model that makes the vectors.
pub const READER: &str = EMBED[0].sha256;

/// For the first word of the server's answer, and for all of it. What came until then is kept for the next try.
const ANSWER: Duration = Duration::from_secs(30);
const WHOLE: Duration = Duration::from_secs(30 * 60);

/// Longer passages are cut here. Ours are far shorter.
const MOST_TOKENS: usize = 512;

pub struct Models {
    folder: PathBuf,
    embed: Mutex<Option<Network>>,
    rerank: Mutex<Option<Network>>,
    /// Bytes on disk so far.
    done: AtomicU64,
    /// Questions being answered now.
    asked: AtomicUsize,
    /// The hashes of files that did not load although nothing is wrong with them. They are not read again to find out.
    whole: Mutex<HashSet<&'static str>>,
    /// Half the cores, at most four: search stays quick and the person's work does not slow down.
    pub threads: usize,
}

/// A question is being answered until this is dropped.
pub struct Asking<'a>(&'a AtomicUsize);

impl Drop for Asking<'_> {
    fn drop(&mut self) {
        self.0.fetch_sub(1, Relaxed);
    }
}

struct Network {
    session: Session,
    tokenizer: Tokenizer,
}

impl Remote {
    fn path(&self, folder: &Path) -> PathBuf {
        folder.join(format!("{}-{}", &self.sha256[..12], self.file.rsplit('/').next().unwrap_or(self.file)))
    }

    fn url(&self) -> String {
        format!("https://huggingface.co/{}/resolve/{}/{}", self.model, self.revision, self.file)
    }

    /// Whether the whole file is there. Its hash was checked when it came; reading all of it at each start would take long.
    fn is_here(&self, folder: &Path) -> bool {
        self.path(folder).metadata().is_ok_and(|data| data.len() == self.bytes)
    }

    /// Continues a download that was cut off, and keeps the file only if its hash is right.
    fn fetch(&self, url: &str, folder: &Path, done: &AtomicU64) -> Result<()> {
        if self.is_here(folder) {
            done.fetch_add(self.bytes, Relaxed);
            return Ok(());
        }
        let path = self.path(folder);
        let part = path.with_extension("part");
        let mut file = File::options().read(true).append(true).create(true).open(&part)?;
        let mut have = file.metadata()?.len();
        if have < self.bytes {
            let request = ureq::get(url).header("Range", format!("bytes={have}-")).config();
            let request = request.timeout_connect(Some(ANSWER)).timeout_recv_response(Some(ANSWER));
            let mut answer = request.timeout_recv_body(Some(WHOLE)).build().call()?;
            if answer.status() != 206 {
                // The server sends all of it again.
                file.set_len(0)?;
                have = 0;
            }
            done.fetch_add(have, Relaxed);
            have += pump(&mut answer.body_mut().with_config().limit(self.bytes + 1).reader(), |bytes| {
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
            done: AtomicU64::new(0),
            asked: AtomicUsize::new(0),
            whole: Mutex::default(),
            threads: std::thread::available_parallelism().map_or(2, |n| (n.get() / 2).clamp(1, 4)),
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
        EMBED.iter().chain(&RERANK).all(|file| file.is_here(&self.folder))
    }

    /// Bytes downloaded and bytes in all.
    pub fn progress(&self) -> (u64, u64) {
        let total = EMBED.iter().chain(&RERANK).map(|file| file.bytes).sum();
        (if self.ready() { total } else { self.done.load(Relaxed) }, total)
    }

    pub fn download(&self) -> Result<()> {
        fs::create_dir_all(&self.folder)?;
        self.done.store(0, Relaxed);
        EMBED.iter().chain(&RERANK).try_for_each(|file| file.fetch(&file.url(), &self.folder, &self.done))
    }

    /// Frees about a gigabyte. The next question loads the models again.
    pub fn rest(&self) {
        *lock(&self.embed) = None;
        *lock(&self.rerank) = None;
    }

    /// One vector for each text: its direction in 384 dimensions, a byte each.
    pub fn embed(&self, texts: Vec<String>) -> Result<Vec<Vec<i8>>> {
        let mut network = self.load(&self.embed, &EMBED)?;
        let network = network.as_mut().unwrap();
        let encoded = network.tokenizer.encode(texts, &options()).wait().map_err(anyhow::Error::msg)?;
        let rows: Vec<Vec<u32>> = encoded.iter().map(|text| text.ids().to_vec()).collect();
        network.run(rows, |shape, values, mask| {
            // One vector a text, or one a token that we average.
            let (texts, size) = (shape[0] as usize, *shape.last().unwrap() as usize);
            let length = if shape.len() == 3 { shape[1] as usize } else { 1 };
            let pool = |text: usize| {
                let mut sum = vec![0f32; size];
                for token in (0..length).filter(|token| shape.len() == 2 || mask[text * length + token] == 1) {
                    let at = (text * length + token) * size;
                    sum.iter_mut().zip(&values[at..at + size]).for_each(|(sum, v)| *sum += v);
                }
                let norm = sum.iter().map(|v| v * v).sum::<f32>().sqrt().max(1e-9);
                sum.iter().map(|v| (v / norm * 127.0).round() as i8).collect()
            };
            (0..texts).map(pool).collect()
        })
    }

    /// How well each passage answers the question: higher is better, and the scale is the same for every question.
    pub fn rerank(&self, question: &str, passages: Vec<String>) -> Result<Vec<f32>> {
        let mut network = self.load(&self.rerank, &RERANK)?;
        let network = network.as_mut().unwrap();
        let mut order: Vec<usize> = (0..passages.len()).collect();
        order.sort_by_key(|at| passages[*at].len());
        let mut scores = vec![0f32; passages.len()];
        for group in order.chunks(8) {
            let pairs: Vec<(String, String)> =
                group.iter().map(|at| (question.to_string(), passages[*at].clone())).collect();
            let encoded = network.tokenizer.encode(pairs, &options()).wait().map_err(anyhow::Error::msg)?;
            let rows = encoded.iter().map(|pair| pair.ids().to_vec()).collect();
            let some: Vec<f32> = network.run(rows, |shape, values, _| {
                let width = values.len() / shape[0] as usize;
                values.iter().step_by(width).copied().collect()
            })?;
            group.iter().zip(some).for_each(|(at, score)| scores[*at] = score);
        }
        Ok(scores)
    }

    fn load<'a>(
        &self,
        slot: &'a Mutex<Option<Network>>,
        files: &[Remote; 2],
    ) -> Result<MutexGuard<'a, Option<Network>>> {
        let mut slot = lock(slot);
        if slot.is_none() {
            let network = Network::load(&files[0].path(&self.folder), &files[1].path(&self.folder), self.threads);
            if network.is_err() {
                self.throw_away_damaged(files)?;
            }
            *slot = Some(network?);
        }
        Ok(slot)
    }

    /// Reads files that did not load, and deletes those that are not what they should be, so that they come again.
    fn throw_away_damaged(&self, files: &[Remote; 2]) -> Result<()> {
        let mut whole = lock(&self.whole);
        for file in files {
            let path = file.path(&self.folder);
            if whole.contains(file.sha256) || !path.exists() {
                continue;
            }
            if hash_of(&mut File::open(&path)?)?.1 == file.sha256 {
                whole.insert(file.sha256);
            } else {
                eprintln!("{} is damaged and is downloaded again", path.display());
                fs::remove_file(path)?;
            }
        }
        Ok(())
    }
}

fn options() -> EncodeOptions {
    // The files ask for padding. Without a mask it would count as text; `run` pads, with one.
    EncodeOptions::default().without_padding().with_truncation(TruncationParams::new(MOST_TOKENS))
}

impl Network {
    fn load(model: &Path, tokenizer: &Path, threads: usize) -> Result<Network> {
        static RUNTIME: LazyLock<Environment> =
            LazyLock::new(|| ort::init().with_telemetry(false).build().expect("ONNX Runtime is part of this program"));
        let start = |builder: ort::Result<SessionBuilder>| -> std::result::Result<Session, String> {
            let says = |error: ort::Error<SessionBuilder>| error.to_string();
            let builder = builder.map_err(|error| error.to_string())?;
            // On a Mac, the automatic choice includes Core ML, which cannot run these models.
            let builder = builder.with_auto_device(AutoDevicePolicy::PreferCPU).map_err(says)?;
            let builder = builder.with_optimization_level(GraphOptimizationLevel::Level3).map_err(says)?;
            builder
                .with_intra_threads(threads)
                .map_err(says)?
                .commit_from_file(model)
                .map_err(|error| error.to_string())
        };
        let session =
            start(Session::builder(&RUNTIME)).map_err(|error| anyhow!("The search model does not start: {error}"))?;
        let tokenizer = tokenizers::from_file(tokenizer).map_err(anyhow::Error::msg)?;
        Ok(Network { session, tokenizer })
    }

    fn run<T>(&mut self, rows: Vec<Vec<u32>>, read: impl Fn(&[i64], &[f32], &[i64]) -> T) -> Result<T> {
        let (count, length) = (rows.len(), rows.iter().map(Vec::len).max().unwrap_or(0));
        let mut ids = vec![0i64; count * length];
        let mut mask = vec![0i64; count * length];
        for (row, tokens) in rows.iter().enumerate() {
            for (column, token) in tokens.iter().enumerate() {
                ids[row * length + column] = *token as i64;
                mask[row * length + column] = 1;
            }
        }
        let shape = [count, length];
        let inputs = ort::inputs!["input_ids" => Tensor::from_array((shape, ids))?, "attention_mask" => Tensor::from_array((shape, mask.clone()))?];
        let outputs = self.session.run(inputs)?;
        let (shape, values) = outputs[0].try_extract_tensor::<f32>()?;
        Ok(read(shape, values, &mask))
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
            SMALL.fetch(&server(vec![(status, body)]), folder.path(), &done).unwrap();
            assert_eq!(fs::read(&path).unwrap(), TEXT, "{status}");
            assert_eq!(done.load(Relaxed), SMALL.bytes, "{status}");
        }
    }

    #[test]
    fn what_was_cut_off_is_kept_and_what_is_damaged_is_not() {
        let (folder, done) = (tempfile::tempdir().unwrap(), AtomicU64::new(0));
        let url = server(vec![("206 Partial Content", &TEXT[..9]), ("206 Partial Content", &[0; TEXT.len() - 9])]);
        let part = SMALL.path(folder.path()).with_extension("part");
        assert!(SMALL.fetch(&url, folder.path(), &done).unwrap_err().to_string().contains("cut"));
        assert_eq!(fs::read(&part).unwrap(), &TEXT[..9]);
        assert!(SMALL.fetch(&url, folder.path(), &done).unwrap_err().to_string().contains("damaged"));
        assert!(!part.exists() && !SMALL.is_here(folder.path()));
    }

    /// Needs the models: `NIGHTBOOK_MODELS=folder cargo test --release -- --ignored`.
    #[test]
    #[ignore]
    fn the_models_read_a_text_the_same_way_alone_and_in_company() {
        let models = Models::new(std::env::var("NIGHTBOOK_MODELS").unwrap().into());
        models.download().unwrap();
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
