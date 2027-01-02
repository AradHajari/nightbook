//! Which memories an app gets for everyday requests that do not name them: `cargo run --release --example everyday -- MODELS [a|b|ab]`.
//!
//! Two made-up people, and what they ask for: "What should I cook tonight?" matters to somebody who is vegetarian. MODELS
//! is a folder with the search models. With `ab` the memories of both are one memory. The table is in bench/retrieval/RESULTS.md, section 10.

use serde_json::Value;
use std::{collections::HashMap, fs, sync::Mutex};
use vixi_memory::{
    model::{Models, READER},
    recall::{BUDGET, Question, recall, render},
    record::{Body, Id, Note},
    store::{Found, Store},
};

fn main() -> anyhow::Result<()> {
    let models = Models::new(std::env::args().nth(1).expect("a folder with the models").into());
    let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
    let only = std::env::args().nth(2);
    for set in only.as_deref().map_or(vec!["a", "b", "ab"], |only| vec![only]) {
        let read = |one: char| -> anyhow::Result<Value> {
            Ok(serde_json::from_str(&fs::read_to_string(format!("bench/retrieval/results/everyday_{one}.json"))?)?)
        };
        let all = set.chars().map(read).collect::<anyhow::Result<Vec<_>>>()?;
        let note = |(key, one): (&String, &Value)| Note {
            id: Id::of(&[key]),
            text: text(&one["text"]),
            title: Some(text(&one["title"])),
            place: text(&one["place"]).split('/').map(String::from).collect(),
            made: 1,
            agent: Some("claude".into()),
            ..Note::default()
        };
        let mut store = Store::in_memory()?;
        store.set_reader(READER)?;
        let memories = all.iter().filter_map(|one| one["memories"].as_object()).flatten();
        store.write(memories.map(note).map(Body::Note).collect())?;
        loop {
            let (numbers, texts): (Vec<_>, Vec<_>) = store.waiting(64)?.0.into_iter().unzip();
            if numbers.is_empty() {
                break;
            }
            store.set_vectors(&numbers.into_iter().zip(models.embed(texts)?).collect::<Vec<_>>())?;
        }
        let store = Mutex::new(store);
        // By who wrote the query, and with the models or with words alone.
        let mut sums: HashMap<(usize, bool), [usize; 6]> = HashMap::new();
        // What the card in the chat names: one that matters, one where nothing matters, and how many requests are such.
        let mut cards: HashMap<(usize, bool), [usize; 4]> = HashMap::new();
        let questions: Vec<&Value> = all.iter().filter_map(|one| one["questions"].as_array()).flatten().collect();
        for question in &questions {
            let needs: Vec<Id> =
                question["needs"].as_array().into_iter().flatten().map(|key| Id::of(&[&text(key)])).collect();
            let queries: Vec<String> = question["queries"].as_array().into_iter().flatten().map(text).collect();
            let both = format!("{} {}", text(&question["says"]), queries[0]);
            // `asked` is what two models wrote when they were told only what `recall` says of itself.
            let asked = question["asked"].as_array().into_iter().flatten().map(text);
            let says = std::iter::once(text(&question["says"]));
            for (who, query) in says.chain(queries).chain([both]).chain(asked).enumerate() {
                for with in [true, false] {
                    let asked = Question { text: query.clone(), ..Question::default() };
                    let memories = recall(&store, with.then_some(&models), &asked)?;
                    let answer = vixi_memory::recall::Answer { memories, ..Default::default() };
                    let (said, shown) = render(&answer, BUDGET, "");
                    let has = |id: &Id, close: bool| {
                        let is_it = |found: &Found| matches!(found, Found::Note(view) if view.note.id == *id);
                        shown.iter().any(|hit| is_it(&hit.found) && !(close && hit.far))
                    };
                    let sum = sums.entry((who, with)).or_default();
                    let found = needs.iter().filter(|id| has(id, false)).count();
                    if !needs.is_empty() {
                        sum[0] += needs.len();
                        sum[1] += found;
                        sum[2] += needs.iter().filter(|id| has(id, true)).count();
                        sum[3] += 1;
                        sum[4] += (found == needs.len()) as usize;
                    }
                    sum[5] += vixi_memory::text::tokens(&said);
                    let is_sure = shown.iter().any(|hit| hit.enough);
                    let named: Vec<_> =
                        shown.iter().filter(|hit| if is_sure { hit.enough } else { hit.likely }).collect();
                    let is_right = needs.iter().any(|id| {
                        named.iter().any(|hit| matches!(&hit.found, Found::Note(view) if view.note.id == *id))
                    });
                    let card = cards.entry((who, with)).or_default();
                    if needs.is_empty() {
                        (card[2], card[3]) = (card[2] + !named.is_empty() as usize, card[3] + 1);
                    } else {
                        (card[0], card[1]) = (card[0] + is_right as usize, card[1] + 1);
                    }
                }
            }
        }
        for with in [true, false] {
            let names = [
                "the person's words",
                "key words",
                "a question",
                "words and key words",
                "as Haiku asks",
                "as Sonnet asks",
            ];
            for (who, name) in names.iter().enumerate() {
                let [needs, found, close, with_needs, whole, tokens] = sums[&(who, with)];
                let [right, of, idle, others] = cards[&(who, with)];
                println!(
                    "{set}, {}, {name}: {:.0}% of what matters ({:.0}% by the old rule), all of it for {:.0}%, {} tokens; \
                     the card names one that matters for {right} of {of}, and one for {idle} of the {others} without",
                    if with { "models" } else { "words alone" },
                    100.0 * found as f64 / needs as f64,
                    100.0 * close as f64 / needs as f64,
                    100.0 * whole as f64 / with_needs as f64,
                    tokens / questions.len(),
                );
            }
        }
    }
    Ok(())
}
