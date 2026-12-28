mod share_command;

use anyhow::{Result, bail};
use clap::{Parser, Subcommand};
use nightbook::{
    agents::{AGENTS, Agent},
    app::Settings,
    browser,
    client::Client,
    home::Home,
    share::Trouble,
    store::Saved,
};
use serde_json::{Map, Value, json};
use std::{
    io::{IsTerminal, Write},
    path::Path,
};

/// One memory for all your coding agents, on all your computers.
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Line {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Connect your agents and open the window
    Setup {
        /// Connect every agent found, without asking
        #[arg(long)]
        yes: bool,
    },
    /// Open the window
    Open {
        /// Print the address instead. It works once, within a minute
        #[arg(long)]
        print: bool,
    },
    /// Search your memory
    Recall { question: Vec<String> },
    /// Save a note
    Remember {
        text: Vec<String>,
        /// Only for the project in this folder
        #[arg(long)]
        here: bool,
    },
    /// Bring notes from another memory: a file with one JSON object a line, {"text", "about", "project", "agent",
    /// "made"}. All but "text" are optional; "made" is a time in milliseconds
    Import { file: std::path::PathBuf },
    /// Hide a note, message or session. `--undo` brings it back
    Forget {
        id: String,
        #[arg(long)]
        undo: bool,
    },
    /// Erase a note, message or session for good, on all your computers
    Erase { id: String },
    /// Share this memory with another computer of yours, or add a way to share through
    Share {
        #[command(flatten)]
        way: share_command::Way,
    },
    /// On the other computer: join with the code that `nightbook share` shows
    Join {
        code: String,
        /// Where the shared folder is on this computer, if it is not found by itself
        #[arg(long)]
        folder: Option<std::path::PathBuf>,
    },
    /// Bring a shared memory back with the 24 recovery words, when all your computers are lost
    Recover {
        #[command(flatten)]
        way: share_command::Way,
    },
    /// What is remembered, what is connected and what needs you
    Status,
    /// Make a new file from what can still be read in a damaged one
    Repair,
    /// Take Nightbook out of your agents' settings and stop it. Your memory stays
    Uninstall,
    /// Stop the background process
    Stop,
    /// For agents: the tools, over standard input and output
    #[command(hide = true)]
    Mcp,
    #[command(hide = true)]
    Daemon,
    /// The floating window. The background process starts and ends it
    #[command(hide = true)]
    Float,
}

fn main() {
    let command = Line::parse().command;
    // `nightbook status | head` ends without a word when `head` has enough.
    #[cfg(unix)]
    if matches!(command, Command::Recall { .. } | Command::Status) {
        unsafe { libc::signal(libc::SIGPIPE, libc::SIG_DFL) };
    }
    if let Err(error) = run(command) {
        let Trouble { text, help, .. } = Trouble::of(&error);
        eprintln!("{text}\n{}", help.unwrap_or_default());
        std::process::exit(1);
    }
}

fn run(command: Command) -> Result<()> {
    let home = Home::open()?;
    let client = Client::new(home.clone());
    match command {
        Command::Daemon => nightbook::server::run(home),
        Command::Float => nightbook::float::run(home),
        Command::Mcp => nightbook::client::pipe(home),
        Command::Setup { yes } => setup(&client, &home, yes),
        Command::Open { print } => open(&client, print),
        Command::Recall { question } => {
            let answer = client.ask("GET", &format!("/api/search?q={}", encode(&question.join(" "))), None)?;
            let hits = answer["hits"].as_array().cloned().unwrap_or_default();
            if hits.is_empty() {
                println!("Nothing relevant.");
            } else if answer["weak"] == true {
                println!("Weak matches: they may not answer this.\n");
            }
            for hit in hits {
                let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
                let day = nightbook::recall::day(hit["at"].as_i64().unwrap_or_default());
                let note = &hit["note"];
                // Who said it, and with which agent.
                let agent = hit["session"]["agent"].as_str().or(note["agent"].as_str());
                let who = match (hit["who"].as_str(), agent) {
                    (Some("person"), Some(agent)) => format!("you to {agent}"),
                    (Some("program"), Some(agent)) => format!("a program to {agent}"),
                    (_, agent) => agent.unwrap_or("you").to_string(),
                };
                let mut facts = vec![day, text(&hit["project"]), who];
                if note["confirmed"] == false && note["accepted"] == false {
                    facts.push("unconfirmed".into());
                }
                if note["conflictsWith"].as_array().is_some_and(|others| !others.is_empty()) {
                    facts.push("another note says something else".into());
                }
                facts.retain(|fact| !fact.is_empty());
                println!("{} {}\n{}\n", short(&hit["id"]), facts.join(" · "), text(&hit["text"]));
            }
            Ok(())
        }
        Command::Remember { text, here } => {
            let project = if here { Some(nightbook::project::name(&std::env::current_dir()?)) } else { None };
            let note = client.ask("POST", "/api/notes", Some(&json!({"text": text.join(" "), "project": project})))?;
            println!("Saved as {}.", short(&note["id"]));
            Ok(())
        }
        Command::Import { file } => import(&client, &file),
        Command::Forget { id, undo } => {
            let mark = json!({"id": id, "field": "hidden", "on": !undo});
            client.ask("POST", "/api/marks", Some(&json!({"marks": [mark]})))?;
            println!("{}", if undo { "It is back." } else { "Forgotten. Bring it back with --undo." });
            Ok(())
        }
        Command::Erase { id } => {
            let toll = client.ask("GET", &format!("/api/erase?id={id}"), None)?;
            let of =
                |name: &str| toll[name].as_array().into_iter().flatten().filter_map(Value::as_str).collect::<Vec<_>>();
            let (notes, alike, again) = (of("taken"), of("alike"), of("againWithNotes"));
            if !alike.is_empty() {
                println!("These have some of the same words, and stay:");
                alike.iter().for_each(|note| println!("- {note}"));
                println!();
            }
            if !notes.is_empty() {
                println!("These came from it and quote it. They are erased too:");
                notes.iter().for_each(|note| println!("- {note}"));
                println!();
            }
            if !again.is_empty() {
                println!("These older notes count again:");
                again.iter().for_each(|note| println!("- {note}"));
                println!();
            }
            let also = match notes.len() {
                0 => "",
                1 => ", with the note that came from it",
                _ => ", with the notes that came from it",
            };
            if !agree(&format!("This cannot be undone. Erase it{also}?"), false)? {
                bail!("Nothing was erased.");
            }
            client.ask("POST", "/api/erase", Some(&json!({"id": id, "notes": true, "state": toll["state"]})))?;
            println!("Erased here. Your other computers erase it when they next share.");
            Ok(())
        }
        Command::Share { way } => share_command::share(&client, way),
        Command::Join { code, folder } => share_command::join(&client, &code, folder.as_deref()),
        Command::Recover { way } => share_command::recover(&client, way),
        Command::Status => status(&client),
        Command::Uninstall => {
            for agent in AGENTS.iter().filter(|agent| agent.is_connected()) {
                agent.connect(None)?;
                println!("Removed from {}.", agent.name);
            }
            stop(&client)?;
            nightbook::login::set(false)?;
            println!("Your memory is still in {}. Delete that folder to erase it.", home.folder().display());
            let more = if cfg!(windows) { ", with four .dll files beside it" } else { "" };
            println!("The program is {}{more}. Delete it too if you want.", std::env::current_exe()?.display());
            Ok(())
        }
        Command::Stop => stop(&client),
        Command::Repair => repair(&client, &home),
    }
}

/// The background process does it if it runs. It cannot start at all if the first page is damaged.
fn repair(client: &Client, home: &Home) -> Result<()> {
    let saved = if client.running().is_some() {
        serde_json::from_value(client.ask("POST", "/api/repair", None)?["saved"].take())?
    } else {
        nightbook::server::repair(home)?
    };
    let Some(Saved { sessions, messages, notes, incomplete, without_logs }) = saved else {
        println!("Nothing is damaged.");
        return Ok(());
    };
    let (messages, sessions) = (count(messages as i64, "message"), count(sessions as i64, "session"));
    println!("Saved {messages} from {sessions}, and {}.", count(notes as i64, "note"));
    if incomplete && without_logs {
        println!("The rest comes back if it is on another computer you share with.");
        println!("It is not read from your agents' logs again, because something you erased could come back.");
    } else if incomplete {
        println!("The rest comes back if it is still in your agents' logs or on another computer you share with.");
    }
    println!("The damaged file is still in {}. Its name begins with memory.db-damaged.", home.folder().display());
    Ok(())
}

/// Brings notes in, one JSON object a line. What is here already does not come twice, so a file can be imported again.
fn import(client: &Client, file: &Path) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    let (mut new, mut known, mut erased) = (0, 0, 0);
    for (n, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
        let bring = || -> Result<Value> {
            let mut note: Map<String, Value> = serde_json::from_str(line)?;
            // Without an agent it would count as the person's own words.
            if note.get("agent").is_none_or(Value::is_null) {
                note.insert("agent".into(), "import".into());
            }
            client.ask("POST", "/api/notes", Some(&note.into()))
        };
        let note = bring().map_err(|error| {
            let text = format!("Line {} was not saved, and nothing after it: {}", n + 1, Trouble::of(&error).text);
            Trouble { text, help: Some("Mend it, and import the whole file again.".into()), needs: None }
        })?;
        match (note["erased"] == true, note["known"] == true) {
            (true, _) => erased += 1,
            (_, true) => known += 1,
            _ => new += 1,
        }
    }
    println!("{} came in.", count(new, "note"));
    match known {
        0 => {}
        1 => println!("1 was already here."),
        _ => println!("{known} were already here."),
    }
    match erased {
        0 => {}
        1 => println!("1 was erased here before, and stays away."),
        _ => println!("{erased} were erased here before, and stay away."),
    }
    if new > 0 {
        println!("Approve what is right: nightbook open");
    }
    Ok(())
}

/// Whether the conversations of an agent are read. Without the process this goes into its settings, so that it does not
/// begin with what it should leave alone.
fn read_agent(client: &Client, home: &Home, agent: &Agent, read: bool) -> Result<()> {
    if client.running().is_some() {
        return client.ask("POST", &format!("/api/agents/{}", agent.id), Some(&json!({"read": read}))).map(drop);
    }
    let mut settings: Settings = home.read_chosen("settings.json")?.unwrap_or_default();
    settings.read(agent.id, read);
    home.write("settings.json", &settings)
}

fn setup(client: &Client, home: &Home, yes: bool) -> Result<()> {
    let program = std::env::current_exe()?;
    let can_ask = !yes && std::io::stdin().is_terminal();
    let agents: Vec<_> = AGENTS.iter().filter(|agent| agent.is_installed()).collect();
    if agents.is_empty() {
        let names: Vec<_> = AGENTS.iter().map(|agent| agent.name).collect();
        println!("None of the agents that Nightbook knows is here: {}.", names.join(", "));
        println!("Run this again when you have one: nightbook setup");
    }
    if can_ask && agents.iter().any(|agent| !agent.is_connected()) {
        println!(
            "An agent that you connect can use the memory. Its past conversations are read into it and stay here."
        );
    }
    let mut is_new = false;
    for agent in agents {
        let is_connected = agent.is_connected();
        if !is_connected && !yes && !can_ask {
            println!("{} is not connected. To connect every agent: nightbook setup --yes", agent.name);
        } else if is_connected || yes || agree(&format!("Connect {}?", agent.name), true)? {
            // An agent that is connected may still start this program from the place it was in before. And one agent's
            // broken settings must not keep the others from working.
            match agent.connect(Some(&program)) {
                Ok(()) if agent.is_off() => {
                    println!("{} is connected, but switched off in its own settings.", agent.name)
                }
                Ok(()) if is_connected => println!("{} is connected.", agent.name),
                Ok(()) => {
                    is_new = true;
                    println!("Connected {}. Restart it to use the memory.", agent.name)
                }
                Err(error) => println!("{} was not connected. {error:#}", agent.name),
            }
        } else if agent.is_readable() {
            let read = agree(&format!("Read the past conversations of {} all the same?", agent.name), false)?;
            read_agent(client, home, agent, read)?;
        }
    }
    let is_terminal = std::io::stdout().is_terminal();
    let state = client.ask("GET", "/api/state", None)?;
    // After an update there is nothing new to decide, and the settings have this too.
    if can_ask
        && is_terminal
        && is_new
        && state["settings"]["floating"] == false
        && agree("Show what agents remember in a small window for a few seconds?", false)?
    {
        client.ask("POST", "/api/settings", Some(&json!({"floating": true})))?;
    }
    if is_terminal { open(client, false) } else { Ok(()) }
}

fn open(client: &Client, print: bool) -> Result<()> {
    let answer = client.ask("POST", "/api/ticket", None)?;
    let url = answer["url"].as_str().unwrap_or_default();
    if print || browser::open(url).is_err() {
        println!("{url}");
    }
    Ok(())
}

fn status(client: &Client) -> Result<()> {
    let state = client.ask("GET", "/api/state", None)?;
    if let Some(text) = state["damage"]["text"].as_str() {
        println!("{text}\n{}\n", state["damage"]["help"].as_str().unwrap_or_default());
    }
    let of = |name: &str| state["counts"][name].as_i64().unwrap_or_default();
    let (sessions, projects) = (count(of("sessions"), "session"), count(of("projects"), "project"));
    println!("{sessions} in {projects}, {}.", count(of("notes"), "note"));
    match of("review") {
        0 => {}
        1 => println!("1 note waits for you: nightbook open"),
        review => println!("{review} notes wait for you: nightbook open"),
    }
    for agent in state["agents"].as_array().into_iter().flatten().filter(|agent| agent["installed"] == true) {
        let connected = match (agent["connected"] == true, agent["off"] == true) {
            (true, false) => "connected",
            (true, true) => "connected, but switched off in its own settings",
            _ => "not connected: nightbook setup",
        };
        let name = agent["name"].as_str().unwrap_or_default();
        let read = count(agent["sessions"].as_i64().unwrap_or_default(), "session");
        println!("{name}: {connected}, {read} read{}", if agent["read"] == false { ", new ones are not" } else { "" });
    }
    let models = &state["models"];
    match models["state"].as_str().unwrap_or_default() {
        "ready" if models["waiting"] == 0 => println!("Search understands meaning."),
        "ready" => println!("Search is learning {} more passages.", models["waiting"]),
        "downloading" => println!(
            "Downloading the search models: {} of {} MB.",
            megabytes(&models["done"]),
            megabytes(&models["total"])
        ),
        _ => println!("Search uses words only."),
    }
    if let Some(text) = models["error"]["text"].as_str() {
        println!("{text}\n{}", models["error"]["help"].as_str().unwrap_or_default());
    }
    share_command::status(&state["sharing"]);
    Ok(())
}

fn stop(client: &Client) -> Result<()> {
    if client.running().is_some() {
        client.ask("POST", "/api/stop", None)?;
        println!("Stopped.");
    }
    Ok(())
}

/// Asks on the terminal. The answer in capitals is the one that Enter alone gives.
fn agree(question: &str, usual: bool) -> Result<bool> {
    print!("{question} {} ", if usual { "[Y/n]" } else { "[y/N]" });
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(is_yes(&answer, usual))
}

/// A line that ends without Enter is the end of the input, and nobody has answered.
fn is_yes(answer: &str, usual: bool) -> bool {
    match answer.trim().to_lowercase().as_str() {
        "" => usual && answer.ends_with('\n'),
        word => matches!(word, "y" | "yes"),
    }
}

fn count(n: i64, one: &str) -> String {
    format!("{n} {one}{}", if n == 1 { "" } else { "s" })
}

fn megabytes(value: &Value) -> u64 {
    value.as_u64().unwrap_or_default() / 1_000_000
}

fn short(id: &Value) -> &str {
    id.as_str().and_then(|id| id.get(..8)).unwrap_or_default()
}

fn encode(text: &str) -> String {
    text.bytes()
        .map(|b| if b.is_ascii_alphanumeric() { (b as char).to_string() } else { format!("%{b:02X}") })
        .collect()
}

#[cfg(test)]
mod tests {
    #[test]
    fn enter_alone_gives_the_answer_in_capitals_and_silence_is_no() {
        for (answer, usual, is_yes) in [
            ("\n", true, true),
            ("\n", false, false),
            ("", true, false),
            (" Yes\r\n", false, true),
            ("n\n", true, false),
            ("what?\n", true, false),
        ] {
            assert_eq!(super::is_yes(answer, usual), is_yes, "{answer:?} {usual}");
        }
    }
}
