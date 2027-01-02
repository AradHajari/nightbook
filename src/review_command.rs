//! Plans and checkpoints on the terminal.

use super::{agree, memories, open};
use anyhow::Result;
use serde::Deserialize;
use serde_json::json;
use std::io::{IsTerminal, Write};
use vixi_memory::{
    agents::Agent,
    client::Client,
    mcp::in_short,
    record::Id,
    share::{Needs, Trouble},
    store::{
        checkpoints::{Changed, Checkpoint, WayBack},
        plans::{Also, Group, Kind, Plan, Seen, State},
    },
    text::one_line,
    topics,
};

pub fn review(client: &Client) -> Result<()> {
    let mut waiting: Vec<Id> = waiting(client)?.into_iter().map(|plan| plan.id).collect();
    if waiting.is_empty() {
        println!("No plan waits for you.");
    }
    waiting.reverse();
    // Each one is read again before it is shown, for the one before can have changed what it does.
    while let Some(id) = waiting.pop() {
        let Some(plan) = self::waiting(client)?.into_iter().find(|plan| plan.id == id) else { continue };
        print_plan(&plan);
        // The yes is for a person who can read this.
        if !std::io::stdin().is_terminal() {
            println!("Run this in a terminal to answer.\n");
            continue;
        }
        print!("Do it? y: yes, n: no, o: open it in the window to choose parts, Enter: later ");
        std::io::stdout().flush()?;
        let mut answer = String::new();
        std::io::stdin().read_line(&mut answer)?;
        let decide = |what| client.ask("POST", &format!("/api/plans/{id}"), Some(&what));
        match answer.trim().to_lowercase().as_str() {
            "y" | "yes" => {
                let groups: Vec<usize> =
                    plan.groups.iter().filter(|group| !group.outdated).map(|group| group.n).collect();
                match decide(json!({"do": "apply", "groups": groups, "mark": plan.mark})) {
                    Ok(_) => println!("Done. To take it back: vixi-memory checkpoints\n"),
                    Err(error) if has_changed(&error) => {
                        println!("{error}\n");
                        waiting.push(id);
                    }
                    Err(error) => return Err(error),
                }
            }
            "n" | "no" => {
                decide(json!({"do": "refuse"}))?;
                println!("Refused. Nothing changed.\n");
            }
            "o" | "open" => return open(client, false, &format!("/plan/{id}")),
            _ => println!("It waits.\n"),
        }
    }
    Ok(())
}

fn waiting(client: &Client) -> Result<Vec<Plan>> {
    let mut plans = Vec::<Plan>::deserialize(&client.ask("GET", "/api/plans", None)?["plans"])?;
    plans.retain(|plan| plan.state == State::Waiting);
    Ok(plans)
}

/// It does something else by now than what was shown.
fn has_changed(error: &anyhow::Error) -> bool {
    error.downcast_ref::<Trouble>().is_some_and(|trouble| trouble.needs == Some(Needs::Reading))
}

fn print_plan(plan: &Plan) {
    if let Some(why) = &plan.why {
        println!("{}", shown(why));
    }
    println!("{}, says {}\n", in_short(&plan.counts), name_of(&plan.agent));
    let (mut groups, old): (Vec<&Group>, Vec<&Group>) = plan.groups.iter().partition(|group| !group.outdated);
    groups.sort_by_key(|group| order(group));
    groups.iter().for_each(|group| print_group(group));
    if !old.is_empty() {
        println!("Left out, because it changed since:");
        for seen in old.iter().flat_map(|group| &group.before) {
            println!("  {}", shown(&seen.title));
        }
        println!();
    }
}

fn name_of(agent: &str) -> String {
    Agent::find(agent).map_or_else(|_| shown(agent), |agent| agent.name.into())
}

/// As in the window: new names of topics say where everything is, then comes what the person approved, and moves are last.
fn order(group: &Group) -> (bool, u8, u8, usize) {
    let approved = group.before.iter().any(|seen| seen.state == "approved");
    let first = if group.kind == Kind::Topic { 0 } else { 2 - u8::from(approved) };
    let kind = [Kind::Topic, Kind::Forget, Kind::Reword, Kind::Merge, Kind::Split, Kind::Add, Kind::Move];
    let kind = kind.iter().position(|kind| *kind == group.kind).unwrap_or_default() as u8;
    (group.kind == Kind::Move, first, kind, group.n)
}

fn print_group(group: &Group) {
    let Group { kind, before, after, from, to, count, also, .. } = group;
    let [old, new] = [before.first(), None].map(|seen| seen.map(|seen| (&seen.place, &seen.title)));
    let new = new.or(after.first().map(|new| (&new.place, &new.title)));
    let what = match kind {
        Kind::Topic => "Rename",
        Kind::Merge => "Merge",
        Kind::Reword => "Reword",
        Kind::Move if old.map(|old| old.0) != new.map(|new| new.0) => "Move",
        Kind::Move if old != new => "Rename",
        Kind::Move => "Topics",
        Kind::Split => "Split",
        Kind::Forget => "Let go",
        Kind::Add => "New",
    };
    println!("{what}");
    if let (Some(from), Some(to)) = (from, to) {
        println!("  {}", shown(&format!("{} -> {}", topics::write(from), topics::write(to))));
        match count.unwrap_or_default() {
            0 => {}
            1 => println!("  One memory goes with it"),
            many => println!("  {many} memories go with it"),
        }
    }
    // What it is about is only said where that changes.
    let same = before.iter().all(|seen| after.iter().all(|new| new.about == seen.about));
    let about = |about: &[String]| match about {
        _ if same => String::new(),
        [] => " (about no other topic)".into(),
        about => format!(" (also about {})", shown(&about.join(", "))),
    };
    for seen in before {
        println!("  - {}{}", line(seen), about(&seen.about));
    }
    for new in after {
        println!("  + {}{}", said(&new.place, &new.title, &new.text), about(&new.about));
    }
    for Also { seen, goes } in also {
        println!("  {}: {}", if *goes { "Goes too" } else { "Changes with it" }, line(seen));
    }
    println!();
}

fn line(seen: &Seen) -> String {
    let approved = if seen.state == "approved" { " (approved)" } else { "" };
    format!("{}{approved}", said(&seen.place, &seen.title, &seen.text))
}

fn said(place: &[String], title: &str, text: &str) -> String {
    shown(&format!("{} · {title}: {text}", topics::write(place)))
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

fn time(at: i64) -> String {
    let time = jiff::Timestamp::from_millisecond(at).unwrap_or_default();
    time.to_zoned_datetime(jiff::tz::TimeZone::system()).strftime("%Y-%m-%d %H:%M").to_string()
}
