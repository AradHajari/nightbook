//! How the store behaves as it grows: `cargo run --release --example scale -- 100000`.
//! Made-up prose with a natural spread of words, and random vectors.

use rand::{RngExt, SeedableRng, rngs::StdRng};
use std::time::Instant;
use vixi_memory::{
    record::{Body, Id, Message, Note, Session, Who},
    store::{Among, DIMENSIONS, Store},
    text,
};

fn main() -> anyhow::Result<()> {
    let count: usize = std::env::args().nth(1).map_or(10_000, |n| n.parse().unwrap());
    let folder = tempfile::tempdir()?;
    let path = folder.path().join("memory.db");
    let mut store = Store::open(&path)?;
    let mut dice = StdRng::seed_from_u64(1);
    // Word n is used about 1/n as often as the first, as in real text.
    let mut word = move || format!("w{}", (50_000f64.powf(dice.random::<f64>())) as u32);

    let start = Instant::now();
    let mut bytes = 0;
    for part in 0..count / 200 {
        let native = part.to_string();
        let id = Session::id("test", &native);
        let mut bodies = vec![Body::Session(Session {
            id: id.clone(),
            agent: "test".into(),
            native,
            project: format!("p{}", part % 40),
            title: "A session".into(),
            started: part as i64,
        })];
        for seq in 0..200 {
            let text = (0..90).map(|_| word()).collect::<Vec<_>>().join(" ");
            bytes += text.len();
            bodies.push(Body::Message(Message {
                id: Message::id(&id, &seq.to_string()),
                session: id.clone(),
                seq,
                who: Who::Agent,
                said: seq,
                text,
            }));
        }
        store.write(bodies)?;
    }
    println!("{count} messages, {} MB of text: written in {:.1?}", bytes / 1_000_000, start.elapsed());

    let mut dice = StdRng::seed_from_u64(2);
    let mut vector = || (0..DIMENSIONS).map(|_| dice.random_range(-20i8..20)).collect::<Vec<i8>>();
    let start = Instant::now();
    loop {
        let (waiting, _) = store.waiting(2048)?;
        if waiting.is_empty() {
            break;
        }
        store.set_vectors(&waiting.iter().map(|(n, _)| (*n, vector())).collect::<Vec<_>>())?;
    }
    println!("vectors stored in {:.1?}", start.elapsed());

    let mut time = |name: &str, times: u32, mut job: Box<dyn FnMut(&mut Store) + '_>| {
        let mut all: Vec<_> = (0..times)
            .map(|_| {
                let start = Instant::now();
                job(&mut store);
                start.elapsed()
            })
            .collect();
        all.sort();
        println!("{name}: median {:.1?}, slowest {:.1?}", all[all.len() / 2], all[all.len() - 1]);
    };
    time(
        "first question, loads the vectors",
        1,
        Box::new(|store| drop(store.near(&vector(), &Among::default(), 300).unwrap())),
    );
    time("nearest in meaning", 50, Box::new(|store| drop(store.near(&vector(), &Among::default(), 300).unwrap())));
    time("the map, for the window", 50, Box::new(|store| drop(store.standing().unwrap())));
    let mut n = 0;
    time(
        "best by words, 8 words",
        50,
        Box::new(move |store| {
            n += 1;
            let words =
                text::terms(&(0..8).map(|k| format!("w{}", 3 + n * (k * k * k + 1))).collect::<Vec<_>>().join(" "));
            store.matching(&words, false, &Among::default(), 100).unwrap();
        }),
    );
    time(
        "one new message",
        50,
        Box::new(|store| {
            let id = Id::random();
            let message = Message {
                id,
                session: Session::id("test", "1"),
                seq: 1,
                who: Who::Person,
                said: 1,
                text: "a short new message".into(),
            };
            store.write(vec![Body::Message(message)]).unwrap();
        }),
    );
    let quotes = (0..200).map(|n| Some(format!("w{} w{} w{}", n % 9, n % 7, n)));
    let notes: Vec<_> = quotes
        .map(|quote| Body::Note(Note { id: Id::random(), text: "a note".into(), quote, ..Note::default() }))
        .collect();
    time(
        "200 notes look for their quotes",
        10,
        Box::new(move |store| {
            // As if they had just come.
            store.write(notes.clone()).unwrap();
            store.link_quotes().unwrap();
        }),
    );
    drop(time);
    store.tidy()?;
    let size = path.metadata()?.len();
    println!("on disk: {} MB, {:.1} times the text", size / 1_000_000, size as f64 / bytes as f64);
    Ok(())
}
