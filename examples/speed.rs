//! How long a question takes: `cargo run --release --example speed -- FOLDER SET…`, after `recall_eval` has filled
//! `stores/<set>.db`. Real questions and passages. Prints one JSON line a set.

use serde_json::{Value, json};
use std::{fs, path::PathBuf, sync::Mutex, time::Instant};
use vixi_memory::{
    model::Models,
    recall::{Question, recall, words_of},
    store::{Among, DIMENSIONS, Store},
    text,
};

/// What a job gives, and the milliseconds it took.
fn timed<T>(job: impl FnOnce() -> anyhow::Result<T>) -> anyhow::Result<(T, f64)> {
    let start = Instant::now();
    Ok((job()?, start.elapsed().as_secs_f64() * 1000.0))
}

fn median_and_p95(mut times: Vec<f64>) -> [f64; 2] {
    times.sort_by(f64::total_cmp);
    [times.len() / 2, times.len() * 95 / 100].map(|at| (times[at] * 10.0).round() / 10.0)
}

fn main() -> anyhow::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let folder = PathBuf::from(arguments.next().expect("a folder"));
    let models = Models::new(folder.join("models"));
    for set in arguments {
        let store = Mutex::new(Store::open(&folder.join(format!("stores/{set}.db")))?);
        let questions: Vec<String> = fs::read_to_string(folder.join(format!("questions/{set}.jsonl")))?
            .lines()
            .map(|line| serde_json::from_str::<Value>(line).unwrap()["question"].as_str().unwrap().to_string())
            .collect();
        let ask = |text: &String| {
            recall(&store, Some(&models), &Question { text: text.clone(), chats: true, ..Question::default() })
        };

        // After half an hour without questions, the models and vectors are gone from memory.
        let mut rested = vec![];
        for question in questions.iter().take(5) {
            models.rest();
            store.lock().unwrap().rest();
            rested.push(timed(|| ask(question))?.1);
        }
        let mut whole = vec![];
        let (mut meaning, mut near, mut words, mut second) = (vec![], vec![], vec![], vec![]);
        let mut texts = vec![];
        for question in &questions {
            whole.push(timed(|| ask(question))?.1);
            // Its parts, once more by themselves.
            let (vectors, time) = timed(|| models.embed(vec![question.clone()]))?;
            meaning.push(time);
            let mut store = store.lock().unwrap();
            let (found, time) = timed(|| store.near(&vectors[0], &Among::default(), 300))?;
            near.push(time);
            words.push(timed(|| store.matching(&text::terms(question), false, &Among::default(), 100))?.1);
            let mut some = vec![];
            for (passage, _) in found.iter().take(24) {
                let item = store.item(passage.item)?.unwrap();
                some.push(store.in_context(passage.item, &words_of(&item)[passage.range.clone()])?);
            }
            texts.extend(some.iter().cloned());
            second.push(timed(|| models.rerank(question, some))?.1);
        }
        texts.truncate(1024);
        texts.sort_by_key(String::len);
        let (_, time) = timed(|| texts.chunks(8).try_for_each(|group| models.embed(group.to_vec()).map(drop)))?;
        println!(
            "{}",
            json!({
                "set": set, "passages": store.lock().unwrap().near(&[0; DIMENSIONS], &Among::default(), usize::MAX)?.len(),
                "questions": questions.len(), "ms, median and p95": {
                    "question": median_and_p95(whole), "first after a rest": median_and_p95(rested), "vector of the question": median_and_p95(meaning),
                    "nearest passages": median_and_p95(near), "words": median_and_p95(words), "second model": median_and_p95(second),
                }, "passages read a second": (texts.len() as f64 * 1000.0 / time).round(),
            })
        );
    }
    Ok(())
}
