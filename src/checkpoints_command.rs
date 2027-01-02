//! Checkpoints on the terminal.

use super::{agree, memories};
use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use std::io::IsTerminal;
use vixi_memory::{
    client::Client,
    record::Id,
    store::{
        checkpoints::{Changed, Checkpoint, WayBack},
        plans::Seen,
    },
    text::one_line,
    topics,
};

pub fn checkpoints(client: &Client, id: Option<&str>) -> Result<()> {
    let Some(id) = id else {
        let all = Vec::<Checkpoint>::deserialize(&client.ask("GET", "/api/checkpoints", None)?["checkpoints"])?;
        if all.is_empty() {
            println!("There is none yet. One is kept before something changes many memories.");
        }
        for Checkpoint { id, at, why, memories: many } in all {
            println!("{} {} {}, {}", id.short(), time(at), shown(&why), memories(many));
        }
        return Ok(());
    };
    let path = format!("/api/checkpoints/{id}");
    let WayBack { mark, back, change, goes, since, stays } = WayBack::deserialize(&client.ask("GET", &path, None)?)?;
    let print = |head: &str, all: &[Seen]| {
        if !all.is_empty() {
            println!("{head}:");
            all.iter().for_each(|seen| println!("  {}", line(seen)));
            println!();
        }
    };
    print("Comes back", &back);
    print("Goes", &goes);
    if !change.is_empty() {
        println!("Gets its old place or title again:");
        for Changed { now, then } in &change {
            let [now, then] = [now, then].map(|seen| format!("{} · {}", topics::write(&seen.place), seen.title));
            println!("  {}", shown(&format!("{now} -> {then}")));
        }
        println!();
    }
    print("Was saved since, and stays", &since);
    print("You corrected it since, so it stays", &stays);
    if back.is_empty() && goes.is_empty() && change.is_empty() {
        println!("Everything is as it was then.");
        return Ok(());
    }
    if !std::io::stdin().is_terminal() {
        println!("Run this in a terminal to go back.");
    } else if agree("Go back to this?", false)? {
        let before = Id::deserialize(&client.ask("POST", &path, Some(&json!({"mark": mark})))?["checkpoint"])?;
        println!("Done. To undo this: vixi-memory checkpoints {}", before.short());
    }
    Ok(())
}

fn line(seen: &Seen) -> String {
    let approved = if seen.state == "approved" { " (approved)" } else { "" };
    shown(&format!("{} · {}: {}{approved}", topics::write(&seen.place), seen.title, seen.text))
}

/// In one line, and without signs that would make a terminal show something else than what is there.
fn shown(text: &str) -> String {
    one_line(text).chars().filter(|c| !is_hidden(*c)).collect()
}

/// Commands to the terminal, and signs that turn the direction of a line around or that nobody sees.
fn is_hidden(c: char) -> bool {
    c.is_control()
        || matches!(c, '\u{ad}' | '\u{61c}' | '\u{200b}' | '\u{200e}' | '\u{200f}' | '\u{2028}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
}

fn time(at: i64) -> String {
    let time = jiff::Timestamp::from_millisecond(at).unwrap_or_default();
    time.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string()
}
