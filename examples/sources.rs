//! Reads the sessions of every agent on this computer and prints counts, never text, except for how prompts that look
//! like something a program wrote begin. `cargo run --release --example sources`

use std::collections::{HashMap, HashSet};
use std::time::Instant;
use vixi_memory::record::Who;
use vixi_memory::{project, sources};

fn main() -> anyhow::Result<()> {
    println!("agent        places sessions projects titles | person  agent program |      chars | repeated seconds");
    let mut starts: HashMap<String, usize> = HashMap::new();
    for source in sources::all() {
        let begin = Instant::now();
        let places = source.places();
        let (mut sessions, mut projects, mut titles) = (HashSet::new(), HashSet::new(), HashSet::new());
        let mut messages = HashMap::new();
        let mut repeated = 0;
        for place in &places {
            let mut cursor = String::new();
            loop {
                let batch = source.read(place, &cursor)?;
                for about in batch.sessions {
                    projects.extend(about.folder.map(|folder| project::name(&folder)));
                    titles.extend(about.title.map(|_| about.session));
                }
                for turn in batch.turns {
                    sessions.insert(turn.session.clone());
                    let old = messages.insert((turn.session, turn.id), (turn.who, turn.text));
                    repeated += usize::from(old.is_some());
                }
                cursor = batch.cursor;
                if !batch.more {
                    break;
                }
            }
        }
        let count = |who| messages.values().filter(|(w, _)| *w == who).count();
        println!(
            "{:12} {:6} {:8} {:8} {:6} | {:6} {:6} {:7} | {:10} | {:8} {:7.1}",
            source.agent(),
            places.len(),
            sessions.len(),
            projects.len(),
            titles.len(),
            count(Who::Person),
            count(Who::Agent),
            count(Who::Program),
            messages.values().map(|(_, text)| text.chars().count()).sum::<usize>(),
            repeated,
            begin.elapsed().as_secs_f64(),
        );
        for (_, text) in messages.values().filter(|(who, text)| *who == Who::Person && text.starts_with(['<', '['])) {
            *starts.entry(text.chars().take(20).collect()).or_default() += 1;
        }
    }
    let mut starts: Vec<_> = starts.into_iter().collect();
    starts.sort_by_key(|(start, count)| (std::cmp::Reverse(*count), start.clone()));
    for (start, count) in starts.iter().take(10) {
        println!("{count:6}  {start:?}");
    }
    Ok(())
}
