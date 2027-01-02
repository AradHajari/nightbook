//! `vixi-memory share`, `join` and `recover`: the same steps as in the window, for a terminal.

use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{io::Write, path::Path, time::Duration};
use vixi_memory::{
    client::Client,
    recall::day,
    record::now,
    share::{Needs, Trouble},
};

/// A place to share through, as the person names it.
#[derive(clap::Args)]
pub struct Way {
    /// github, git, tailscale or folder. Without it, you choose from what this computer has. A bucket is added in the window
    kind: Option<String>,
    /// For git the repository's address, for folder its path
    value: Option<String>,
}

pub fn share(client: &Client, way: Way) -> Result<()> {
    let before = client.ask("GET", "/api/sharing", None)?;
    let was_on = before["sharing"]["on"] == true;
    if before["sharing"]["wordsWait"] == true {
        write_down(
            client,
            "The words that open your memory are new. Write them down on paper before it is shared again:",
        )?;
    }
    let adds_way = way.kind.is_some() || !was_on;
    if adds_way {
        let (kind, value) = choose(&before["offers"], way)?;
        println!("Trying it…");
        let answer = ask(client, "/api/sharing/routes", &mut json!({"kind": kind, "value": value}))?;
        println!("It works. Everything is encrypted before it leaves this computer.");
        left_behind(&answer);
    }
    if was_on && adds_way {
        return Ok(());
    }
    let pairing = client.ask("POST", "/api/sharing/invite", None)?;
    println!(
        "\nOn the other computer, with Vixi Memory 0.3 or newer, run:\n\n  vixi-memory join {}\n",
        text(&pairing["code"])
    );
    pair(client)?;
    if client.ask("GET", "/api/sharing", None)?["sharing"]["recoverySaved"] == true {
        return Ok(());
    }
    write_down(
        client,
        "If you lose all your computers, only these 24 words bring the memory back. Write them down on paper:",
    )
}

pub fn join(client: &Client, code: &str, folder: Option<&Path>) -> Result<()> {
    let mut body = json!({"code": code, "value": folder});
    // A bucket's key stays out of the command, where the shell would remember it.
    if let (Ok(key), Ok(secret)) = (std::env::var("AWS_ACCESS_KEY_ID"), std::env::var("AWS_SECRET_ACCESS_KEY")) {
        body["s3"] = json!({"key": key, "secret": secret});
    }
    if let Err(error) = ask(client, "/api/sharing/join", &mut body) {
        if Trouble::of(&error).needs != Some(Needs::Folder) || folder.is_some() {
            return Err(error);
        }
        println!("{error}");
        body["value"] = read("Its path on this computer: ")?.into();
        ask(client, "/api/sharing/join", &mut body)?;
    }
    pair(client)
}

/// Asks for something that leaves another memory. If not all of that can be read now, the person says whether to go on.
fn ask(client: &Client, path: &str, body: &mut Value) -> Result<Value> {
    let done = client.ask("POST", path, Some(body));
    let Err(error) = &done else { return done };
    if Trouble::of(error).needs != Some(Needs::Anyway) {
        return done;
    }
    println!("{error}");
    if !crate::agree("Go on anyway?", false)? {
        bail!("Stopped. Nothing was changed. Try again in a while.");
    }
    body["anyway"] = true.into();
    client.ask("POST", path, Some(body))
}

pub fn recover(client: &Client, way: Way) -> Result<()> {
    let offers = client.ask("GET", "/api/sharing", None)?["offers"].clone();
    println!("Where is the shared memory?");
    let (kind, value) = choose(&offers, way)?;
    let words = read("The 24 recovery words: ")?;
    client.ask("POST", "/api/sharing/check", Some(&json!({"words": words})))?;
    println!("Reading it…");
    let mut body = json!({"words": words, "kind": kind, "value": value});
    let answer = client.ask("POST", "/api/sharing/recover", Some(&body))?;
    let found = answer["found"].as_array().map(Vec::as_slice).unwrap_or_default();
    for (n, one) in found.iter().enumerate() {
        let of = |name: &str| one[name].as_i64().unwrap_or_default();
        println!("  {}. {} and {}", n + 1, crate::count(of("sessions"), "past chat"), crate::memories(of("notes")));
        one["missing"].as_array().into_iter().flatten().for_each(|missing| println!("     {}", text(missing)));
    }
    let one = if let [one] = found { one } else { number(found)? };
    println!("This computer becomes its owner, and other words will open it.");
    let mut keep = Vec::new();
    for computer in one["computers"].as_array().into_iter().flatten().filter(|computer| computer["you"] != true) {
        if crate::agree(&format!("Do you still have {}?", text(&computer["name"])), false)? {
            keep.push(computer["id"].clone());
        }
    }
    if !crate::agree("Bring it back to this computer?", false)? {
        bail!("Stopped. Nothing was changed.");
    }
    (body["sure"], body["vault"], body["keep"]) = (true.into(), one["vault"].clone(), keep.into());
    let answer = ask(client, "/api/sharing/recover", &mut body)?;
    left_behind(&answer);
    write_down(client, "Your memory is here. From now on only these 24 words open it. Write them down on paper:")?;
    println!("To add another computer: vixi-memory share");
    Ok(())
}

/// What `vixi-memory status` says about it.
pub fn status(sharing: &Value) {
    said_about(sharing, now()).iter().for_each(|line| println!("{line}"));
}

fn said_about(sharing: &Value, now: i64) -> Vec<String> {
    let mut said = Vec::new();
    let list = |what: &str| sharing[what].as_array().into_iter().flatten();
    let names = |what: &str, name: &str| list(what).map(|one| text(&one[name])).collect::<Vec<_>>().join(", ");
    let is_on = sharing["on"] == true;
    if is_on {
        said.push(format!("Shared by {} through {}.", names("computers", "name"), names("routes", "label")));
        for (name, day) in list("computers").filter_map(|one| Some((text(&one["name"]), silent_since(one, now)?))) {
            said.push(format!("{name} has not been heard from since {day}."));
        }
    } else if sharing["stopped"].is_null() {
        said.push("Not shared with other computers: vixi-memory share".into());
    }
    for route in list("routes").filter(|route| !route["error"].is_null()) {
        let error = &route["error"];
        said.push(format!("{}: {} {}", text(&route["label"]), text(&error["text"]), text(&error["help"])));
    }
    said.extend(list("problems").map(|problem| text(problem).to_owned()));
    if sharing["stopped"] == "restored" {
        let words = "With the recovery words: vixi-memory recover";
        let ways = if sharing["owner"] == true {
            [words, "To start sharing anew: vixi-memory share"]
        } else {
            ["With a code from the owner's computer: vixi-memory join <code>", words]
        };
        said.extend(ways.map(Into::into));
    }
    if sharing["wordsWait"] == true {
        said.push("Nothing is shared before you have written down the new recovery words: vixi-memory share".into());
    }
    if !sharing["newOwner"].is_null() || list("former").next().is_some() {
        said.push("There is a question for you about your computers: vixi-memory open".into());
    }
    said
}

/// The day of the last word from another computer, if that is two days ago, as in the window.
fn silent_since(computer: &Value, now: i64) -> Option<String> {
    let seen = computer["seen"].as_i64().filter(|_| computer["you"] == false)?;
    (now - seen >= 2 * 24 * 60 * 60 * 1000).then(|| day(seen))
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
            println!("  For a storage bucket: vixi-memory open");
            let offer = number(&offers)?;
            // Any repository will do, also without an account at GitHub.
            if offer["kind"] == "git" && offer["ready"] == false {
                println!("{}", text(&offer["help"]));
                return Ok(("git".into(), Some(read("Address of the repository: ")?)));
            }
            text(&offer["kind"]).to_string()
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
                let name = now["other"].as_str().unwrap_or("the other computer");
                let mut question = format!("Does {name} show the same numbers?");
                if let Some(name) = now["replaces"].as_str() {
                    println!("This takes the place of {name} in your list.");
                    question = "Are the numbers there the same, and is that the right place?".into();
                }
                let same = crate::agree(&question, false)?;
                client.ask("POST", "/api/sharing/answer", Some(&json!({"same": same})))?;
                if !same {
                    bail!("Stopped. Nothing was shared.");
                }
                answered = true;
                println!("Now say yes on the other computer too.");
            }
            "done" => {
                println!("{} and this computer now share one memory.", other(&now));
                left_behind(&now);
                return Ok(());
            }
            "failed" => bail!("{}", text(&now["error"])),
            "none" => {
                bail!("Vixi Memory was started again meanwhile. Look at the list of computers: vixi-memory status")
            }
            _ => {}
        }
        std::thread::sleep(Duration::from_secs(1));
    }
}

fn other(pairing: &Value) -> &str {
    pairing["other"].as_str().unwrap_or("The other computer")
}

/// Says where the files are that this computer shared before.
fn left_behind(answer: &Value) {
    for place in answer["stays"].as_array().into_iter().flatten() {
        println!(
            "What was shared before stays there, encrypted. Delete it only when none of your computers shares there any more: {}",
            text(place)
        );
    }
}

/// Shows the recovery words, and says so once the person has them on paper.
fn write_down(client: &Client, why: &str) -> Result<()> {
    let words = client.ask("POST", "/api/sharing/recovery", None)?;
    println!("\n{why}\n");
    let words: Vec<&str> = text(&words["words"]).split(' ').collect();
    words.chunks(6).for_each(|line| println!("  {}", line.join(" ")));
    println!();
    if crate::agree("Are they written down?", false)? {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_computer_is_silent_after_two_days() {
        let (now, hour) = (1_800_000_000_000, 60 * 60 * 1000);
        let since = |you: bool, hours: i64| silent_since(&json!({"you": you, "seen": now - hours * hour}), now);
        assert_eq!((since(false, 47), since(true, 480)), (None, None));
        assert_eq!(since(false, 48), Some(day(now - 48 * hour)));
    }

    /// While sharing had stopped, neither a way that fails nor a question about a new owner was there to see.
    #[test]
    fn status_hides_nothing_while_sharing_has_stopped() {
        let error = json!({"text": "GitHub cannot be reached.", "help": "Check the connection."});
        let sharing = |stopped: &str| {
            json!({
                "on": false, "stopped": stopped, "owner": false, "problems": ["Sharing stopped."],
                "routes": [{"label": "GitHub", "error": error}], "newOwner": {"name": "Sea", "known": true},
            })
        };
        let last = "There is a question for you about your computers: vixi-memory open";
        let expected = ["GitHub: GitHub cannot be reached. Check the connection.", "Sharing stopped.", last];
        assert_eq!(said_about(&sharing("twoOwners"), 0), expected);
        // Whoever is not the owner is not told to begin anew.
        let ways = said_about(&sharing("restored"), 0);
        assert!(ways.iter().any(|line| line.ends_with("vixi-memory join <code>")));
        assert!(ways.iter().any(|line| line.ends_with("vixi-memory recover")));
        assert!(ways.iter().all(|line| !line.ends_with("vixi-memory share")));
    }
}
