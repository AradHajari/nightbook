//! How many memories come back when somebody needs them: `cargo run --release --example memories -- MODELS`.
//!
//! The 30 rules of bench/retrieval as Claude saved them, asked for with the person's question and with what agents made of
//! it. MODELS is a folder with the search models. The table is in bench/retrieval/RESULTS.md, section 8.

use serde_json::Value;
use std::{collections::BTreeSet, fs, sync::Mutex, time::Instant};
use vixi_memory::{
    model::{Models, READER},
    recall::{Asker, Question, answer},
    record::{Body, Id, Note},
    store::{Found, Store},
};

fn main() -> anyhow::Result<()> {
    let models = Models::new(std::env::args().nth(1).expect("a folder with the models").into());
    let lines = |name: &str| -> anyhow::Result<Vec<Value>> {
        let text = fs::read_to_string(format!("bench/retrieval/results/{name}.jsonl"))?;
        Ok(text.lines().map(serde_json::from_str).collect::<Result<_, _>>()?)
    };
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let rules = lines("asked_rules")?;
    let mut store = Store::in_memory()?;
    store.set_reader(READER)?;
    let note = |rule: &Value| Note {
        id: Id::of(&[&text(&rule["question"])]),
        text: text(&rule["note"]),
        about: rule["about"].as_array().into_iter().flatten().map(text).collect(),
        made: 1,
        agent: Some("claude".into()),
        ..Note::default()
    };
    store.write(rules.iter().map(note).map(Body::Note).collect())?;
    loop {
        let (numbers, texts): (Vec<_>, Vec<_>) = store.waiting(64)?.0.into_iter().unzip();
        if numbers.is_empty() {
            break;
        }
        store.set_vectors(&numbers.into_iter().zip(models.embed(texts)?).collect::<Vec<_>>())?;
    }
    let store = Mutex::new(store);
    let own: BTreeSet<_> = rules.iter().map(|rule| (text(&rule["question"]), text(&rule["question"]))).collect();
    // Sometimes an agent asked for nothing.
    let agents = lines("asked_short")?.into_iter().filter(|asked| asked["query"].is_string());
    let agents = agents.map(|asked| (text(&asked["query"]), text(&asked["question"])));
    // Some of them are about what no rule says.
    let (agents, foreign): (BTreeSet<_>, BTreeSet<_>) =
        agents.partition(|(_, question)| own.iter().any(|(own, _)| own == question));
    for (who, asked) in
        [("the person's question", own), ("the agents' queries", agents), ("queries about something else", foreign)]
    {
        let (mut right, mut others, mut silent, mut chats, mut time) = (0, 0, 0, 0, vec![]);
        for (query, question) in &asked {
            let start = Instant::now();
            let found = answer(
                &store,
                Some(&models),
                &Question { text: query.clone(), ..Question::default() },
                Asker::default,
            )?;
            time.push(start.elapsed().as_millis());
            let is_it = |found: &Found| matches!(found, Found::Note(view) if view.note.id == Id::of(&[question]));
            let count = found.memories.iter().filter(|hit| is_it(&hit.found)).count();
            right += count;
            others += found.memories.len() - count;
            silent += found.memories.is_empty() as usize;
            chats += found.chats.is_some() as usize;
        }
        time.sort();
        println!(
            "{who}: {right} of {} found, {others} others shown, no memory for {silent}, past chats searched for {chats}, median {} ms",
            asked.len(),
            time[time.len() / 2]
        );
    }
    Ok(())
}
