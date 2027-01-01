//! Plans and checkpoints on the terminal.

use super::{agree, memories, open};
use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use std::io::{IsTerminal, Write};
use vixi_memory::{
    client::Client,
    mcp::in_short,
    record::Id,
    store::{
        checkpoints::{Changed, Checkpoint, WayBack},
        plans::{Group, Kind, Plan, Seen, State},
    },
    text::one_line,
    topics,
};

pub fn review(client: &Client) -> Result<()> {
    let mut plans = Vec::<Plan>::deserialize(&client.ask("GET", "/api/plans", None)?["plans"])?;
    plans.retain(|plan| plan.state == State::Waiting);
    if plans.is_empty() {
        println!("No plan waits for you.");
    }
    for plan in plans {
        let why = plan.why.as_deref().map(|why| format!("{}\n", shown(why))).unwrap_or_default();
        println!("{why}{}, says {}\n", in_short(&plan.counts), plan.agent);
        plan.groups.iter().for_each(print_group);
        // The yes is for a person who can read this.
        if !std::io::stdin().is_terminal() {
            println!("Run this in a terminal to answer.\n");
            continue;
        }
        print!("Do it? y: yes, n: no, o: open the window to choose parts, Enter: later ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        let decide = |what| client.ask("POST", &format!("/api/plans/{}", plan.id), Some(&what));
        match answer.trim().to_lowercase().as_str() {
            "y" | "yes" => {
                let groups: Vec<usize> =
                    plan.groups.iter().filter(|group| !group.outdated).map(|group| group.n).collect();
                decide(json!({"do": "apply", "groups": groups}))?;
                println!("Done. To take it back: vixi-memory checkpoints\n");
            }
            "n" | "no" => {
                decide(json!({"do": "refuse"}))?;
                println!("Refused. Nothing changed.\n");
            }
            "o" | "open" => return open(client, false),
            _ => println!("It waits.\n"),
        }
    }
    Ok(())
}

fn print_group(group: &Group) {
    let Group { kind, before, after, from, to, count, outdated, .. } = group;
    let what = match kind {
        Kind::Topic => "Another name",
        Kind::Merge => "Merged",
        Kind::Reword => "Reworded",
        Kind::Move if before.iter().map(|seen| &seen.place).eq(after.iter().map(|new| &new.place)) => "Renamed",
        Kind::Move => "Moved",
        Kind::Split => "Split",
        Kind::Forget => "Forgotten",
        Kind::Add => "New",
    };
    println!("{what}{}", if *outdated { " (changed since, so this is left out)" } else { "" });
    if let (Some(from), Some(to)) = (from, to) {
        let many = memories(count.unwrap_or_default() as i64);
        println!("  {}", shown(&format!("{} -> {} ({many})", topics::write(from), topics::write(to))));
    }
    for seen in before {
        let approved = if seen.state == "approved" { " (approved)" } else { "" };
        println!("  - {}{approved}", line(&seen.place, &seen.title, &seen.text));
    }
    for new in after {
        println!("  + {}", line(&new.place, &new.title, &new.text));
    }
    println!();
}

fn line(place: &[String], title: &str, text: &str) -> String {
    let line = format!("{} · {}: {}", topics::write(place), one_line(title), one_line(text));
    shown(&line)
}

/// Without signs that would make a terminal show something else than what is there.
fn shown(text: &str) -> String {
    text.chars().filter(|c| !c.is_control()).collect()
}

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
    let WayBack { back, change, goes, since, stays } = WayBack::deserialize(&client.ask("GET", &path, None)?)?;
    let print = |head: &str, all: &[Seen]| {
        if !all.is_empty() {
            println!("{head}:");
            all.iter().for_each(|seen| println!("  {}", line(&seen.place, &seen.title, &seen.text)));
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
        let before = Id::deserialize(&client.ask("POST", &path, Some(&json!({})))?["checkpoint"])?;
        println!("Done. To undo this: vixi-memory checkpoints {}", before.short());
    }
    Ok(())
}

fn time(at: i64) -> String {
    let time = jiff::Timestamp::from_millisecond(at).unwrap_or_default();
    time.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string()
}
