//! The program's own search on the public question sets: `cargo run --release --example recall_eval -- FOLDER SET…`.
//!
//! FOLDER has `sets/<set>.jsonl` and `questions/<set>.jsonl`, made by bench/retrieval/prep.py, and `models/`. The memory
//! of each set is kept in `stores/`, so a second run is quick. A question with a `haystack` gets a memory of its own, of
//! those sessions. Prints one JSON line a set and writes one line a question to `answers/<set>.jsonl`.

use serde_json::{Value, json};
use std::{collections::HashMap, fmt::Write, fs, path::Path, sync::Mutex, time::Instant};
use vixi_memory::{
    model::Models,
    recall::{Answer, Hit, Question, is_weak, recall, render, words_of},
    record::{Body, Id, Message, Session, Who},
    store::{Found, Store},
    text,
};

const BUDGETS: [usize; 5] = [250, 500, 1000, 2000, 4000];

fn lines(path: &Path) -> Vec<Value> {
    let text = fs::read_to_string(path).unwrap_or_else(|error| panic!("{}: {error}", path.display()));
    text.lines().map(|line| serde_json::from_str(line).unwrap()).collect()
}

/// The sessions of a set: only what was said, as the program does with real ones.
fn sessions(set: &Path) -> HashMap<String, Vec<Body>> {
    let mut sessions: HashMap<String, Vec<Body>> = HashMap::new();
    for line in lines(set) {
        let native = line["s"].as_str().unwrap();
        let id = Session::id("test", native);
        let bodies = sessions.entry(native.into()).or_insert_with(|| {
            let (agent, native) = ("test".to_string(), native.to_string());
            vec![Body::Session(Session {
                id: id.clone(),
                agent,
                native,
                project: "test".into(),
                title: String::new(),
                started: 1,
            })]
        });
        let who = match line["r"].as_str() {
            Some("user") => Who::Person,
            Some("assistant") => Who::Agent,
            _ => continue,
        };
        let seq = line["m"].as_i64().unwrap();
        let text = vixi_memory::redact::redact(line["say"].as_str().unwrap().trim()).into_owned();
        if !text.is_empty() {
            bodies.push(Body::Message(Message { id: message(native, seq), session: id, seq, who, said: 1, text }));
        }
    }
    sessions
}

/// Reads every passage that has no vector yet, and says how many.
fn read(store: &mut Store, models: &Models, set: &str) -> anyhow::Result<usize> {
    let mut passages = 0;
    while models.ready() {
        let (mut waiting, left) = store.waiting(1024)?;
        if waiting.is_empty() {
            break;
        }
        eprint!("\r{set}: {left} passages to read   ");
        waiting.sort_by_key(|(_, text)| text.len());
        for group in waiting.chunks(16) {
            let vectors = models.embed(group.iter().map(|(_, text)| text.clone()).collect())?;
            store.set_vectors(&group.iter().map(|(n, _)| *n).zip(vectors).collect::<Vec<_>>())?;
            passages += group.len();
        }
    }
    Ok(passages)
}

fn message(session: &str, seq: i64) -> Id {
    Message::id(&Session::id("test", session), &seq.to_string())
}

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = std::path::PathBuf::from(arguments.next().expect("a folder"));
    let models = Models::new(folder.join("models"));
    ["stores", "answers"].iter().try_for_each(|name| fs::create_dir_all(folder.join(name)))?;
    for set in arguments {
        let sessions = sessions(&folder.join(format!("sets/{set}.jsonl")));
        let (mut passages, mut embedding) = (0, 0.0);
        // A memory with some of the sessions, or all of them.
        let mut remember = |name: &str, some: Option<&Vec<Value>>| -> anyhow::Result<Mutex<Store>> {
            let mut store = Store::open(&folder.join(format!("stores/{name}.db")))?;
            match some {
                Some(some) => {
                    some.iter().try_for_each(|s| store.write(sessions[s.as_str().unwrap()].clone()).map(drop))?
                }
                None => sessions.values().try_for_each(|bodies| store.write(bodies.clone()).map(drop))?,
            }
            let start = Instant::now();
            passages += read(&mut store, &models, name)?;
            embedding += start.elapsed().as_secs_f64();
            Ok(Mutex::new(store))
        };
        let questions = lines(&folder.join(format!("questions/{set}.jsonl")));
        let own = questions.iter().any(|question| question["haystack"].is_array());
        let mut store = if own { Mutex::new(Store::in_memory()?) } else { remember(&set, None)? };
        let mut lines = String::new();
        let mut first = [0; 3];
        let mut reciprocal = 0.0;
        let mut within = BUDGETS.map(|_| 0);
        let mut whole = within;
        let mut cost = BUDGETS.map(|_| vec![]);
        let mut time = vec![];
        for question in &questions {
            if let Some(haystack) = question["haystack"].as_array() {
                store = remember(&format!("{set}-{}", question["id"].as_str().unwrap()), Some(haystack))?;
            }
            let start = Instant::now();
            let asked =
                Question { text: question["question"].as_str().unwrap().into(), chats: true, ..Question::default() };
            let hits = recall(&store, Some(&models), &asked)?;
            time.push(start.elapsed());
            let gold: Vec<Id> = question["gold"]
                .as_array()
                .unwrap()
                .iter()
                .map(|gold| message(gold["session_id"].as_str().unwrap(), gold["message"].as_i64().unwrap()))
                .collect();
            let is_gold = |found: &Found| matches!(found, Found::Message(message) if gold.contains(&message.id));
            if let Some(rank) = hits.iter().take(8).position(|hit| is_gold(&hit.found)) {
                [1, 5, 8].iter().zip(&mut first).for_each(|(most, count)| *count += (rank < *most) as usize);
                reciprocal += 1.0 / (rank + 1) as f64;
            }
            let answer = Answer { chats: Some(hits.clone()), ..Answer::default() };
            let mut read = vec![];
            for (at, budget) in BUDGETS.into_iter().enumerate() {
                let text = render(&answer, budget, "").0;
                let inside = gold.iter().any(|id| text.contains(id.short()));
                within[at] += inside as usize;
                // Not cut around its match.
                let is_whole = |hit: &&Hit| {
                    is_gold(&hit.found) && text.contains(&text::quoted(&words_of(&hit.found)[hit.range.clone()]))
                };
                whole[at] += hits.iter().any(|hit| is_whole(&hit)) as usize;
                read.push(inside);
                cost[at].push(text::tokens(&text));
            }
            let native = |hit: &Hit| hit.session.as_ref().map(|view| view.session.native.clone());
            let line = json!({
                "question": question["question"], "gold": hits.iter().map(|hit| is_gold(&hit.found)).collect::<Vec<_>>(),
                "sessions": hits.iter().map(native).collect::<Vec<_>>(), "within": read, "weak": is_weak(&hits),
                "ms": time.last().unwrap().as_millis() as u64,
            });
            writeln!(lines, "{line}")?;
        }
        fs::write(folder.join(format!("answers/{set}.jsonl")), lines)?;
        time.sort();
        cost.iter_mut().for_each(|cost| cost.sort());
        let middle = |cost: &Vec<usize>| cost[cost.len() / 2];
        println!(
            "{}",
            json!({
                "set": set, "questions": questions.len(), "hit@1": first[0], "hit@5": first[1], "hit@8": first[2],
                "mrr": (reciprocal / questions.len() as f64 * 1000.0).round() / 1000.0,
                "budgets": BUDGETS, "evidence_within": within, "whole": whole, "tokens_median": cost.iter().map(middle).collect::<Vec<_>>(),
                "ms_median": time[time.len() / 2].as_millis() as u64, "ms_p95": time[time.len() * 95 / 100].as_millis() as u64,
                "passages_embedded": passages, "embedding_seconds": embedding.round(),
            })
        );
    }
    Ok(())
}
