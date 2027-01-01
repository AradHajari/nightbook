//! Computers that share over a real place, each with its own home in a temporary folder:
//! `cargo run --release --example sharing -- git https://github.com/me/empty.git`, or `folder /some/path`, or
//! `s3 http://127.0.0.1:9000/bucket` with the key in S3_KEY and S3_SECRET. A second place after the first one must reach
//! the other computer by itself. Everything in it is made up. bench/sharing/run.sh prepares the places and cleans up.

use anyhow::{Context, Result, ensure};
use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::path::Path;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use vixi_memory::{
    record::{Body, Id, Message, Note, Session, Who, now},
    share::{Engine, S3Key, Stage, Where},
    store::Store,
};

const MESSAGES: usize = 5_000;
const ROUNDS: usize = 15;

struct Computer {
    engine: Arc<Engine>,
    store: Arc<Mutex<Store>>,
    home: tempfile::TempDir,
}

impl Computer {
    fn new(name: &str) -> Result<Computer> {
        let home = tempfile::tempdir()?;
        let store = Arc::new(Mutex::new(Store::open(&home.path().join("memory.db"))?));
        let engine = Arc::new(Engine::open(&home.path().join("share"), name, store.clone(), || {})?);
        Ok(Computer { engine, store, home })
    }

    fn id(&self) -> Result<Id> {
        let computers = self.engine.sharing().computers;
        Ok(computers.into_iter().find(|computer| computer.you).context("not in it")?.id)
    }

    fn add(&self, kind: &str, value: &str) -> Result<()> {
        let place = at(kind, value)?;
        self.engine.add_route(kind, place.value, place.s3, false).map(drop)
    }

    fn write(&self, body: Body) -> Result<()> {
        self.store.lock().unwrap().write(vec![body]).map(drop)
    }

    fn note(&self, text: &str) -> Result<()> {
        self.write(Body::Note(Note { id: Id::random(), text: text.into(), made: now(), ..Note::default() }))
    }

    /// One round, which must go well.
    fn sync(&self) -> Result<Duration> {
        let start = Instant::now();
        self.engine.sync()?;
        let took = start.elapsed();
        let sharing = self.engine.sharing();
        ensure!(sharing.problems.is_empty(), "{:?}", sharing.problems);
        for route in sharing.routes {
            ensure!(route.error.is_none(), "{}: {:?}", route.kind, route.error);
        }
        Ok(took)
    }

    /// Everything that was said, noted or erased.
    fn memory(&self) -> Result<Vec<String>> {
        let db = rusqlite::Connection::open(self.home.path().join("memory.db"))?;
        let mut query = db.prepare("SELECT id||' '||text FROM item UNION SELECT target FROM erased ORDER BY 1")?;
        let lines = query.query_map([], |row| row.get(0))?.collect::<Result<_, _>>()?;
        Ok(lines)
    }

    /// How many files with records its folder has, here and in the place.
    fn files(&self) -> Result<i64> {
        let db = rusqlite::Connection::open(self.home.path().join("memory.db"))?;
        Ok(db.query_row("SELECT count(*) FROM file", [], |row| row.get(0))?)
    }
}

/// The bytes in a folder.
fn size(path: &Path) -> std::io::Result<u64> {
    let mut sum = 0;
    for entry in std::fs::read_dir(path)?.flatten() {
        let about = entry.metadata()?;
        sum += if about.is_dir() { size(&entry.path())? } else { about.len() };
    }
    Ok(sum)
}

/// Where the memory is, for somebody who has only the words.
fn at<'a>(kind: &'a str, value: &'a str) -> Result<Where<'a>> {
    if kind != "s3" {
        return Ok(Where { kind: Some(kind), value: Some(value), s3: None });
    }
    let (endpoint, bucket) = value.rsplit_once('/').context("s3 needs an address/bucket")?;
    Ok(Where { kind: Some(kind), value: None, s3: Some(key(endpoint, bucket)?) })
}

fn key(endpoint: &str, bucket: &str) -> Result<S3Key> {
    let [key, secret] = ["S3_KEY", "S3_SECRET"].map(std::env::var);
    Ok(S3Key {
        endpoint: endpoint.into(),
        region: "us-east-1".into(),
        bucket: bucket.into(),
        key: key?,
        secret: secret?,
        virtual_host: false,
    })
}

fn until(what: &str, mut done: impl FnMut() -> Result<bool>) -> Result<()> {
    let start = Instant::now();
    while !done()? {
        ensure!(start.elapsed() < Duration::from_secs(300), "waited too long for {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
    Ok(())
}

/// The middle one, and the first and last.
fn spread(mut times: Vec<Duration>) -> String {
    times.sort();
    let [first, middle, last] = [0, times.len() / 2, times.len() - 1].map(|n| times[n].as_secs_f64());
    format!("{middle:.2} s ({first:.2} to {last:.2}, n = {})", times.len())
}

fn main() -> Result<()> {
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (places, _) = arguments.as_chunks::<2>();
    let places: Vec<_> = places.iter().map(|[kind, value]| (kind.as_str(), value.as_str())).collect();
    let (kind, value) = *places.first().context("say a kind of place and where it is")?;
    let [first, second, third] = [Computer::new("First")?, Computer::new("Second")?, Computer::new("Third")?];

    // Word n is used about 1/n as often as the first, as in real text.
    let mut dice = StdRng::seed_from_u64(1);
    let mut bytes = 0;
    let mut bodies = Vec::new();
    for n in 0..MESSAGES {
        let session = Session::id("test", &(n / 40).to_string());
        let words = 40 + dice.random_range(0..160);
        let text = (0..words).map(|_| format!("w{}", 50_000f64.powf(dice.random::<f64>()) as u32));
        let text = text.collect::<Vec<_>>().join(" ") + if n == 1234 { " a-sentence-to-erase" } else { "" };
        bytes += text.len();
        let id = Message::id(&session, &n.to_string());
        let who = if n % 2 == 0 { Who::Person } else { Who::Agent };
        bodies.push(Body::Message(Message { id, session, seq: n as i64, who, said: now(), text }));
    }
    let Body::Message(Message { id: regret, .. }) = bodies[1234].clone() else { unreachable!() };
    first.store.lock().unwrap().write(bodies)?;
    println!("| {MESSAGES} made-up messages | {:.1} MB of text |", bytes as f64 / 1e6);

    let start = Instant::now();
    first.add(kind, value)?;
    println!("| Checking and adding the place | {:.2} s |", start.elapsed().as_secs_f64());
    println!("| First round, which publishes everything | {:.2} s |", first.sync()?.as_secs_f64());
    let room = || -> Result<String> {
        let bytes = if kind == "folder" {
            format!(", {:.2} MB in all", size(Path::new(value))? as f64 / 1e6)
        } else {
            "".into()
        };
        Ok(format!("{} files with records{bytes}", first.files()?))
    };
    println!("| In the place then | {} |", room()?);

    // The person compares the numbers at once.
    let code = first.engine.invite()?.code.context("no code")?;
    let start = Instant::now();
    let folder = (kind == "folder").then_some(value);
    let s3 = (kind == "s3").then(|| key("", "")).transpose()?;
    second.engine.join(&code, folder, s3, false)?;
    let stages = || [&first, &second].map(|computer| computer.engine.pairing());
    let both = |stage| {
        let now = stages();
        ensure!(now.iter().all(|pairing| pairing.stage != Stage::Failed), "{:?}", now.map(|pairing| pairing.error));
        Ok(now.iter().all(|pairing| pairing.stage == stage))
    };
    until("the numbers", || both(Stage::Compare))?;
    let [ours, theirs] = stages().map(|pairing| pairing.numbers);
    ensure!(ours.is_some() && ours == theirs, "the numbers differ");
    println!("| Joining, until both show the numbers | {:.1} s |", start.elapsed().as_secs_f64());
    first.engine.answer(true)?;
    second.engine.answer(true)?;
    let start = Instant::now();
    until("the end of joining", || both(Stage::Done))?;
    println!("| Then, until the new computer has everything | {:.1} s |", start.elapsed().as_secs_f64());
    ensure!(first.memory()? == second.memory()?, "they differ after joining");

    // Each still writes what it has read into its own folder.
    for _ in 0..3 {
        first.sync()?;
        second.sync()?;
    }
    let quiet = (0..ROUNDS).map(|_| first.sync()).collect::<Result<_>>()?;
    println!("| A round with nothing new | {} |", spread(quiet));
    let (mut sent, mut read) = (Vec::new(), Vec::new());
    for n in 0..ROUNDS {
        first.note(&format!("A made-up note, number {n}."))?;
        sent.push(first.sync()?);
        read.push(second.sync()?);
        ensure!(first.memory()? == second.memory()?, "a note did not arrive");
        first.sync()?;
    }
    println!("| A round that sends one new note | {} |", spread(sent));
    println!("| A round that gets it and writes it into its own folder | {} |", spread(read));

    first.write(Body::Erased { target: regret })?;
    let start = Instant::now();
    first.engine.sync()?;
    let erased = start.elapsed();
    let problems = first.engine.sharing().problems;
    ensure!(problems.iter().any(|text| text.contains("may still have")), "nobody asks about the second");
    second.sync()?;
    first.sync()?;
    ensure!(first.memory()? == second.memory()?, "they differ after erasing");
    ensure!(!second.memory()?.concat().contains("a-sentence-to-erase"), "the text is still there");
    println!("| A round that erases one message, and so writes its file again | {:.2} s |", erased.as_secs_f64());

    for (kind, value) in &places[1..] {
        let start = Instant::now();
        first.add(kind, value)?;
        first.sync()?;
        second.sync()?;
        ensure!(second.engine.sharing().routes.len() == places.len(), "the second place did not spread");
        println!("| A second place ({kind}), until both use it | {:.2} s |", start.elapsed().as_secs_f64());
    }

    second.note("Written by the second computer.")?;
    second.sync()?;
    first.engine.remove_computer(&second.id()?, true)?;
    first.note("Written after the removal.")?;
    first.sync()?;
    second.engine.sync()?;
    let problems = second.engine.sharing().problems;
    ensure!(problems.iter().any(|text| text.contains("was removed")), "it does not know that it was removed");
    ensure!(!second.memory()?.concat().contains("after the removal"), "a removed computer reads on");
    println!("| In the place at the end | {} |", room()?);

    let (words, before) = (first.engine.recovery_words()?, first.memory()?);
    let start = Instant::now();
    let found = third.engine.find(&words, at(kind, value)?)?;
    let [found] = found.as_slice() else { anyhow::bail!("the words open {} memories", found.len()) };
    ensure!(found.missing.is_empty(), "{:?}", found.missing);
    third.engine.take_over(&words, at(kind, value)?, &found.vault, &[], false)?;
    third.engine.recovery_saved()?;
    third.sync()?;
    println!("| Recovery with the 24 words | {:.1} s |", start.elapsed().as_secs_f64());
    ensure!(third.memory()? == before, "the words did not bring everything back");
    ensure!(before.concat().contains("by the second") && !before.concat().contains("to-erase"), "wrong records");
    Ok(())
}
