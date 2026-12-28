//! `nightbook share`, `join` and `recover`: the same steps as in the window, for a terminal.

use anyhow::{Context, Result, bail};
use nightbook::{
    client::Client,
    share::{Needs, Trouble},
};
use serde_json::{Value, json};
use std::{io::Write, path::Path, time::Duration};

/// A place to share through, as the person names it.
#[derive(clap::Args)]
pub struct Way {
    /// github, git, tailscale or folder. Without it, you choose from what this computer has
    kind: Option<String>,
    /// For git the repository's address, for folder its path
    value: Option<String>,
}

pub fn share(client: &Client, way: Way) -> Result<()> {
    let before = client.ask("GET", "/api/sharing", None)?;
    let was_on = before["sharing"]["on"] == true;
    let adds_way = way.kind.is_some() || !was_on;
    if adds_way {
        let (kind, value) = choose(&before["offers"], way)?;
        println!("Trying it…");
        client.ask("POST", "/api/sharing/routes", Some(&json!({"kind": kind, "value": value})))?;
        println!("It works. Everything is encrypted before it leaves this computer.");
    }
    if was_on && adds_way {
        return Ok(());
    }
    let pairing = client.ask("POST", "/api/sharing/invite", None)?;
    println!("\nOn the other computer, run:\n\n  nightbook join {}\n", text(&pairing["code"]));
    pair(client)?;
    recovery_words(client)
}

pub fn join(client: &Client, code: &str, folder: Option<&Path>) -> Result<()> {
    let mut body = json!({"code": code, "value": folder});
    // A bucket's key stays out of the command, where the shell would remember it.
    if let (Ok(key), Ok(secret)) = (std::env::var("AWS_ACCESS_KEY_ID"), std::env::var("AWS_SECRET_ACCESS_KEY")) {
        body["s3"] = json!({"key": key, "secret": secret});
    }
    if let Err(error) = client.ask("POST", "/api/sharing/join", Some(&body)) {
        if Trouble::of(&error).needs != Some(Needs::Folder) || folder.is_some() {
            return Err(error);
        }
        println!("{error}");
        body["value"] = read("Its path on this computer: ")?.into();
        client.ask("POST", "/api/sharing/join", Some(&body))?;
    }
    pair(client)
}

pub fn recover(client: &Client, way: Way) -> Result<()> {
    let offers = client.ask("GET", "/api/sharing", None)?["offers"].clone();
    println!("Where is the shared memory?");
    let (kind, value) = choose(&offers, way)?;
    let words = read("The 24 recovery words: ")?;
    client.ask("POST", "/api/sharing/check", Some(&json!({"words": words})))?;
    println!("Bringing it back…");
    client.ask("POST", "/api/sharing/recover", Some(&json!({"words": words, "kind": kind, "value": value})))?;
    println!("Your memory is here. This computer now adds the others: nightbook share");
    Ok(())
}

/// What `nightbook status` says about it.
pub fn status(sharing: &Value) {
    if sharing["on"] != true {
        println!("Not shared with other computers: nightbook share");
        return;
    }
    let names = |list: &Value, name: &str| {
        list.as_array().into_iter().flatten().map(|one| text(&one[name])).collect::<Vec<_>>().join(", ")
    };
    println!("Shared by {} through {}.", names(&sharing["computers"], "name"), names(&sharing["routes"], "label"));
    for route in sharing["routes"].as_array().into_iter().flatten().filter(|route| !route["error"].is_null()) {
        println!("{}: {} {}", text(&route["label"]), text(&route["error"]["text"]), text(&route["error"]["help"]));
    }
    for problem in sharing["problems"].as_array().into_iter().flatten() {
        println!("{}", text(problem));
    }
}

fn choose(offers: &Value, way: Way) -> Result<(String, Option<String>)> {
    // A bucket has five fields. The window is the better place for them.
    let offers: Vec<&Value> = offers.as_array().into_iter().flatten().filter(|offer| offer["kind"] != "s3").collect();
    let kind = match way.kind {
        Some(kind) => kind,
        None => {
            println!("Share through:");
            for (n, offer) in offers.iter().enumerate() {
                let detail = if offer["ready"] == true { &offer["detail"] } else { &offer["help"] };
                println!("  {}. {}: {}", n + 1, text(&offer["label"]), text(detail));
            }
            println!("  For a storage bucket: nightbook open");
            text(&number(&offers)?["kind"]).to_string()
        }
    };
    let kind = if kind == "github" { "git".into() } else { kind };
    if way.value.is_some() || kind != "folder" {
        return Ok((kind, way.value));
    }
    let folder = offers.iter().find(|offer| offer["kind"] == "folder").map(|offer| offer["choices"].clone());
    let found: Vec<Value> = folder.as_ref().and_then(Value::as_array).cloned().unwrap_or_default();
    let value = match found.as_slice() {
        [] => read("Path of the folder: ")?,
        [one] => text(&one["value"]).to_string(),
        several => {
            several.iter().enumerate().for_each(|(n, one)| println!("  {}. {}", n + 1, text(&one["label"])));
            text(&number(several)?["value"]).to_string()
        }
    };
    Ok((kind, Some(value)))
}

/// Waits for the other computer, lets the person compare the numbers, and waits until both are done.
fn pair(client: &Client) -> Result<()> {
    println!("Waiting for the other computer…");
    let mut answered = false;
    loop {
        let now = client.ask("GET", "/api/sharing/pairing", None)?;
        match text(&now["stage"]) {
            "compare" if !answered => {
                let numbers: Vec<&str> = now["numbers"].as_array().into_iter().flatten().map(text).collect();
                println!("\n  {}\n", numbers.join("   "));
                let same = crate::agree(&format!("Does {} show the same numbers?", other(&now)))?;
                client.ask("POST", "/api/sharing/answer", Some(&json!({"same": same})))?;
                if !same {
                    bail!("Stopped. Nothing was shared.");
                }
                answered = true;
                println!("Now say yes on the other computer too.");
            }
            "done" => {
                println!("{} and this computer now share one memory.", other(&now));
                return Ok(());
            }
            "failed" => bail!("{}", text(&now["error"])),
            "none" => bail!("Stopped. Nothing was shared."),
            _ => {}
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn other(pairing: &Value) -> &str {
    pairing["other"].as_str().unwrap_or("The other computer")
}

fn recovery_words(client: &Client) -> Result<()> {
    if client.ask("GET", "/api/sharing", None)?["sharing"]["recoverySaved"] == true {
        return Ok(());
    }
    let words = client.ask("POST", "/api/sharing/recovery", None)?;
    println!(
        "\nIf you lose all your computers, only these 24 words bring the memory back. Write them down on paper:\n"
    );
    let words: Vec<&str> = text(&words["words"]).split(' ').collect();
    words.chunks(6).for_each(|line| println!("  {}", line.join(" ")));
    println!();
    if crate::agree("Are they written down?")? {
        client.ask("POST", "/api/sharing/recovery/saved", None)?;
    }
    Ok(())
}

fn number<T>(list: &[T]) -> Result<&T> {
    let answer = read("Which number? ")?;
    let place = answer.parse::<usize>().ok().and_then(|n| n.checked_sub(1));
    place.and_then(|place| list.get(place)).context("That is not one of the numbers")
}

fn read(question: &str) -> Result<String> {
    print!("{question}");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(answer.trim().to_string()).and_then(
        |answer: String| {
            if answer.is_empty() { bail!("Nothing was entered.") } else { Ok(answer) }
        },
    )
}

fn text(value: &Value) -> &str {
    value.as_str().unwrap_or_default()
}
