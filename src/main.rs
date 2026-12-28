mod share_command;

use anyhow::{Context, Result, bail};
use clap::{Parser, Subcommand};
use nightbook::{agents::AGENTS, browser, client::Client, home::Home, share::Trouble};
use serde_json::{Map, Value, json};
use std::io::{IsTerminal, Write};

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
    if let Err(error) = run(Line::parse().command) {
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
        Command::Setup { yes } => setup(&client, yes),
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
                let mut facts = vec![day, text(&hit["project"])];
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
        Command::Import { file } => {
            let text = std::fs::read_to_string(&file)?;
            let mut count = 0;
            for (n, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
                let bring = || -> Result<()> {
                    let mut note: Map<String, Value> = serde_json::from_str(line)?;
                    // Without an agent it would count as the person's own words.
                    if note.get("agent").is_none_or(Value::is_null) {
                        note.insert("agent".into(), "import".into());
                    }
                    client.ask("POST", "/api/notes", Some(&note.into())).map(drop)
                };
                bring().with_context(|| format!("Line {} was not saved, and nothing after it", n + 1))?;
                count += 1;
            }
            println!("{count} notes came in. Approve the right ones: nightbook open");
            Ok(())
        }
        Command::Forget { id, undo } => {
            client.ask("POST", "/api/mark", Some(&json!({"id": id, "field": "hidden", "on": !undo})))?;
            println!("{}", if undo { "It is back." } else { "Forgotten. Bring it back with --undo." });
            Ok(())
        }
        Command::Erase { id } => {
            if !agree("This cannot be undone. Erase it, with the notes taken from it?")? {
                bail!("Nothing was erased.");
            }
            client.ask("POST", "/api/erase", Some(&json!({"id": id, "notes": true})))?;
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
            Ok(())
        }
        Command::Stop => stop(&client),
    }
}

fn setup(client: &Client, yes: bool) -> Result<()> {
    let program = std::env::current_exe()?;
    for agent in AGENTS.iter().filter(|agent| agent.is_installed()) {
        let is_connected = agent.is_connected();
        if is_connected || yes || agree(&format!("Connect {}?", agent.name))? {
            // An agent that is connected may still start this program from the place it was in before. And one agent's
            // broken settings must not keep the others from working.
            match agent.connect(Some(&program)) {
                Ok(()) if is_connected => println!("{} is connected.", agent.name),
                Ok(()) => println!("Connected {}. Restart it to use the memory.", agent.name),
                Err(error) => println!("{} was not connected. {error:#}", agent.name),
            }
        }
    }
    let is_terminal = std::io::stdout().is_terminal();
    let state = client.ask("GET", "/api/state", None)?;
    if is_terminal
        && !yes
        && state["settings"]["floating"] == false
        && agree("Show what agents remember in a small window for a few seconds?")?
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
    let count = |name: &str| state["counts"][name].as_i64().unwrap_or_default();
    println!("{} sessions in {} projects, {} notes.", count("sessions"), count("projects"), count("notes"));
    if count("review") > 0 {
        println!("{} notes wait for you: nightbook open", count("review"));
    }
    for agent in state["agents"].as_array().into_iter().flatten().filter(|agent| agent["installed"] == true) {
        let connected = if agent["connected"] == true { "connected" } else { "not connected: nightbook setup" };
        println!("{}: {connected}, {} sessions read", agent["name"].as_str().unwrap_or_default(), agent["sessions"]);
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

fn agree(question: &str) -> Result<bool> {
    print!("{question} [y/N] ");
    std::io::stdout().flush()?;
    let mut answer = String::new();
    std::io::stdin().read_line(&mut answer)?;
    Ok(matches!(answer.trim().to_lowercase().as_str(), "y" | "yes"))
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
