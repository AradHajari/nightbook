mod checkpoints_command;
mod share_command;

use anyhow::{Result, bail, ensure};
use clap::{Parser, Subcommand};
use serde_json::{Map, Value, json};
use std::{
    io::{IsTerminal, Write},
    path::Path,
};
use vixi_memory::{
    agents::{self, AGENTS, Agent},
    app::Settings,
    browser,
    client::Client,
    former,
    home::{self, Home},
    recall,
    share::Trouble,
    store::Saved,
    text::one_line,
    topics,
};

/// Open-source memory, shared across your AI providers and devices.
#[derive(Parser)]
#[command(version, arg_required_else_help = true)]
struct Line {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Connect your AI apps and open the window
    Setup {
        /// Connect every AI app found, without asking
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
    /// Save a memory
    Remember {
        text: Vec<String>,
        /// Only for the project in this folder
        #[arg(long)]
        here: bool,
    },
    /// Say what a memory is called and where it is on the map. Without an id: list those that are not sorted
    Place {
        id: Option<String>,
        /// Section/Topic, or Section/Topic/Subtopic
        #[arg(requires = "id")]
        place: Option<String>,
        title: Option<String>,
        /// Do that for each line of a file, as `vixi-memory place` lists them: id | place | title. A | in a name is
        /// written \|. Those that have a place by now stay there
        #[arg(long, conflicts_with = "id")]
        file: Option<std::path::PathBuf>,
    },
    /// Bring memories from elsewhere: a file with one JSON object a line, {"text", "title", "place", "about", "project",
    /// "agent", "made"}. All but "text" are optional; "place" is a list such as ["Projects", "Harbor"], and "made" a time
    /// in milliseconds
    Import { file: std::path::PathBuf },
    /// Hide a memory, or a message or chat of the past chats. `--undo` brings it back
    Forget {
        id: String,
        #[arg(long)]
        undo: bool,
    },
    /// Erase a memory, message or chat for good, on all your computers
    Erase { id: String },
    /// Share this memory with another computer of yours, or add a way to share through
    Share {
        #[command(flatten)]
        way: share_command::Way,
    },
    /// On the other computer: join with the code that `vixi-memory share` shows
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
    /// List the maps that were kept before each larger change. With an id: go back to that one
    Checkpoints { id: Option<String> },
    /// What is remembered, what is connected and what needs you
    Status,
    /// Make a new file from what can still be read in a damaged one
    Repair,
    /// Take Vixi Memory out of the settings of your AI apps and stop it. Your memory stays
    Uninstall,
    /// Stop the background process
    Stop,
    /// For AI apps: the tools, over standard input and output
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
    // `vixi-memory status | head` ends without a word when `head` has enough.
    #[cfg(unix)]
    if matches!(command, Command::Recall { .. } | Command::Place { .. } | Command::Checkpoints { .. } | Command::Status)
    {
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
        Command::Daemon => vixi_memory::server::run(home),
        Command::Float => vixi_memory::float::run(home),
        Command::Mcp => vixi_memory::client::pipe(home),
        Command::Setup { yes } => setup(&client, &home, yes),
        Command::Open { print } => open(&client, print),
        Command::Recall { question } => {
            let path = format!("/api/search?near=true&q={}", encode(&question.join(" ")));
            let answer = client.ask("GET", &path, None)?;
            let [hits, near] = ["hits", "near"].map(|name| answer[name].as_array().cloned().unwrap_or_default());
            if hits.is_empty() && near.is_empty() {
                println!("Nothing about this in the memory.");
            } else if answer["weak"] == true {
                println!("Weak matches: they may not answer this.\n");
            }
            let text = |value: &Value| value.as_str().unwrap_or_default().to_string();
            let named = |note: &Value| format!("{} · {}", place_of(note).join(" › "), text(&note["title"]));
            for hit in &hits {
                let day = vixi_memory::recall::day(hit["at"].as_i64().unwrap_or_default());
                let note = &hit["note"];
                let mut facts = vec![day, note["agent"].as_str().unwrap_or("you").to_string()];
                if note["confirmed"] == false && note["accepted"] == false {
                    facts.push("unconfirmed".into());
                }
                if note["conflictsWith"].as_array().is_some_and(|others| !others.is_empty()) {
                    facts.push("another memory says something else".into());
                }
                println!("{} {}\n{}\n({})\n", short(&hit["id"]), named(note), text(&hit["text"]), facts.join(", "));
            }
            if !near.is_empty() {
                if hits.is_empty() {
                    println!("No memory is directly about this.\n");
                }
                println!("Others that your AI apps get too:");
            }
            for hit in near {
                println!("{} {}: {}", short(&hit["id"]), named(&hit["note"]), one_line(&text(&hit["text"])));
            }
            Ok(())
        }
        Command::Remember { text, here } => {
            let project = if here { Some(vixi_memory::project::name(&std::env::current_dir()?)) } else { None };
            let note = client.ask("POST", "/api/notes", Some(&json!({"text": text.join(" "), "project": project})))?;
            println!("Saved as {}.", short(&note["id"]));
            Ok(())
        }
        Command::Place { id: Some(id), place, title, .. } => {
            let Some(place) = place else { bail!("Say where it belongs: vixi-memory place {id} \"Section/Topic\"") };
            sort(&client, vec![sorted(&id, &place, title.unwrap_or_default())?], false)
        }
        Command::Place { file: Some(file), .. } => {
            let text = std::fs::read_to_string(file)?;
            let mut all = vec![];
            for (n, line) in text.lines().enumerate().filter(|(_, line)| !line.trim().is_empty()) {
                let one = read_line(line);
                all.push(
                    one.map_err(|error| error.context(format!("Line {} has a mistake, and nothing was moved", n + 1)))?,
                );
            }
            // The list can be old, and somebody else may have put one in its place since.
            sort(&client, all, true)
        }
        Command::Place { .. } => {
            let map = client.ask("GET", "/api/map", None)?;
            let notes = map["notes"].as_array().into_iter().flatten();
            notes.filter(|note| note["placed"] == false).for_each(|note| println!("{}", write_line(note)));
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
            let [chats, forgotten] = ["sessions", "forgotten"].map(|what| toll[what].as_i64().unwrap_or_default());
            if chats > 0 {
                let some = if forgotten > 0 { format!(" ({forgotten} forgotten)") } else { String::new() };
                println!("This erases {}{some}.\n", count(chats, "chat"));
            }
            let goes = of("goes");
            if !goes.is_empty() {
                println!("This erases {}:", memories(goes.len() as i64));
                goes.iter().for_each(|note| println!("- {note}"));
                println!();
            }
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
                println!("These older memories count again:");
                again.iter().for_each(|note| println!("- {note}"));
                println!();
            }
            let also = match notes.len() {
                0 => "",
                1 => ", with the memory that came from it",
                _ => ", with the memories that came from it",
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
        Command::Checkpoints { id } => checkpoints_command::checkpoints(&client, id.as_deref()),
        Command::Status => status(&client),
        Command::Uninstall => {
            let mut left = vec![];
            for agent in AGENTS.iter().filter(|agent| agent.is_connected()) {
                match agent.connect(None) {
                    Ok(()) => println!("Removed from {}.", agent.name),
                    Err(error) => left.push(format!("{} still starts Vixi Memory. {error:#}", agent.name)),
                }
            }
            stop(&client)?;
            vixi_memory::login::set(false)?;
            let program = vixi_memory::home::program()?;
            // What an update from version 0.2 left for chats that were open.
            if home::chosen().is_none() {
                former::forget(&home::user_home()?)?;
            }
            let link = program.with_file_name("nightbook");
            if link.is_symlink() && link.canonicalize().is_ok_and(|to| program.canonicalize().is_ok_and(|it| it == to))
            {
                std::fs::remove_file(link)?;
            }
            println!("Your memory is still in {}. Delete that folder to erase it.", home.folder().display());
            let more = if cfg!(windows) { ", with four .dll files beside it" } else { "" };
            println!("The program is {}{more}. Delete it too if you want.", program.display());
            if let Some(folder) = former::program_folder() {
                println!("It is also in {} under its former name. Delete that folder too.", folder.display());
            }
            ensure!(left.is_empty(), "\n{}\nTake it out of these settings yourself.", left.join("\n"));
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
        vixi_memory::server::repair(home)?
    };
    let Some(Saved { sessions, messages, notes, incomplete, without_logs }) = saved else {
        println!("Nothing is damaged.");
        return Ok(());
    };
    let (messages, sessions) = (count(messages as i64, "message"), count(sessions as i64, "past chat"));
    println!("Saved {messages} from {sessions}, and {}.", memories(notes as i64));
    if incomplete && without_logs {
        println!("The rest comes back if it is on another computer you share with.");
        println!("It is not read from the logs of your AI apps again, because something you erased could come back.");
    } else if incomplete {
        println!(
            "The rest comes back if it is still in the logs of your AI apps or on another computer you share with."
        );
    }
    println!("The damaged file is still in {}. Its name begins with memory.db-damaged.", home.folder().display());
    Ok(())
}

fn place_of(note: &Value) -> Vec<&str> {
    note["place"].as_array().into_iter().flatten().filter_map(Value::as_str).collect()
}

/// A memory with the place and title that it is shown with, as [`read_line`] reads it, and its sentence after that.
fn write_line(note: &Value) -> String {
    let [title, words] = ["title", "text"].map(|name| one_line(note[name].as_str().unwrap_or_default()));
    let place: Vec<String> = place_of(note).iter().map(|name| escaped(name, &['\\', '|', '/', '›'])).collect();
    format!("{} | {} | {} | {words}", short(&note["id"]), place.join("/"), escaped(&title, &['\\', '|']))
}

fn read_line(line: &str) -> Result<Value> {
    let mut parts = pieces(line, &['|']);
    let [id, place, title] = [(); 3].map(|()| parts.next().unwrap_or_default());
    sorted(id.trim(), place, unescaped(title))
}

/// One memory with its place and title, as the background process takes it.
fn sorted(id: &str, place: &str, title: String) -> Result<Value> {
    let names: Vec<String> = pieces(place, &['/', '›']).map(unescaped).collect();
    let place = topics::checked(&names)?;
    // A line that broke off must not take a memory out of its place.
    if place.is_empty() && !topics::is_same(&names.concat(), topics::UNSORTED) {
        bail!("It has no place. Write {} if it belongs nowhere", topics::UNSORTED);
    }
    Ok(json!({"id": id, "place": place, "title": Some(title).filter(|title| !title.is_empty())}))
}

/// With a `\` before each of these signs, so that no piece ends there.
fn escaped(text: &str, signs: &[char]) -> String {
    text.chars().flat_map(|c| signs.contains(&c).then_some('\\').into_iter().chain([c])).collect()
}

/// What stands between these signs, still [`escaped`].
fn pieces<'a>(text: &'a str, signs: &'a [char]) -> impl Iterator<Item = &'a str> {
    let mut is_escaped = false;
    text.split(move |c| {
        let was_escaped = is_escaped;
        is_escaped = c == '\\' && !was_escaped;
        signs.contains(&c) && !was_escaped
    })
}

fn unescaped(piece: &str) -> String {
    let mut chars = piece.trim().chars().peekable();
    let mut out = String::new();
    while let Some(c) = chars.next() {
        // Any other `\` is one, as in a path of Windows.
        let sign = chars.next_if(|next| c == '\\' && ['\\', '|', '/', '›'].contains(next));
        out.push(sign.unwrap_or(c));
    }
    out
}

/// Puts memories where they belong, or only those that are `unplaced`. A list can come from an agent, so this approves
/// nothing.
fn sort(client: &Client, notes: Vec<Value>, unplaced: bool) -> Result<()> {
    let body = json!({"notes": notes, "agent": "vixi-memory", "unplaced": unplaced});
    let answer = client.ask("POST", "/api/places", Some(&body))?;
    let [moved, left] = ["moved", "left"].map(|name| answer[name].as_i64().unwrap_or_default());
    println!("{} {} place now.", memories(moved), if moved == 1 { "has its" } else { "have their" });
    match left {
        0 => {}
        1 => println!("1 was placed already, and stays as it is."),
        _ => println!("{left} were placed already, and stay as they are."),
    }
    say_long(answer["long"].as_i64().unwrap_or_default());
    Ok(())
}

/// What an AI hears too when it puts one there.
fn say_long(long: i64) {
    let (is, its) = if long == 1 { ("is", "its") } else { ("are", "their") };
    if long > 0 {
        println!("In Me › Must know {} {is} long, and only {its} beginning comes with every answer.", memories(long));
        println!("Say it in one short sentence: vixi-memory open");
    }
}

/// Brings notes in, one JSON object a line. What is here already does not come twice, so a file can be imported again.
fn import(client: &Client, file: &Path) -> Result<()> {
    let text = std::fs::read_to_string(file)?;
    let (mut new, mut known, mut erased, mut long) = (0, 0, 0, 0);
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
            _ => {
                new += 1;
                let place: Vec<String> = place_of(&note).into_iter().map(String::from).collect();
                long += i64::from(recall::is_cut(&place, note["text"].as_str().unwrap_or_default()));
            }
        }
    }
    println!("{} came in.", memories(new));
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
    say_long(long);
    if new > 0 {
        println!("Approve what is right: vixi-memory open");
    }
    Ok(())
}

/// Whether the chats of an agent are read. Without the process this goes into its settings, so that it does not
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
    let program = vixi_memory::home::program()?;
    let can_ask = !yes && std::io::stdin().is_terminal();
    let agents: Vec<_> = AGENTS.iter().filter(|agent| agent.is_installed()).collect();
    if agents.is_empty() {
        println!("Vixi Memory found none of the AI apps it works with on this computer: {}.", agents::known());
        println!("Run this again when you have one: vixi-memory setup");
    }
    if can_ask && agents.iter().any(|agent| !agent.is_connected() && agent.is_readable()) {
        println!("An AI app that you connect can use the memory. Its past chats are read into it and stay here.");
    }
    let (is_update, mut is_new) = (agents.iter().any(|agent| agent.is_connected()), false);
    let mut renamed = vec![];
    for agent in agents {
        let (is_connected, had_former_name) = (agent.is_connected(), agent.has_former_name());
        let note = agent.note.map(|note| format!(" {note}")).unwrap_or_default();
        if !is_connected && !yes && !can_ask {
            println!("{} is not connected. To connect every AI app: vixi-memory setup --yes", agent.name);
        } else if is_connected || yes || agree(&format!("Connect {}?{note}", agent.name), true)? {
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
            let read = agree(&format!("Read the past chats of {} all the same?", agent.name), false)?;
            read_agent(client, home, agent, read)?;
        }
        if had_former_name && !agent.has_former_name() {
            renamed.push(agent.name);
        }
    }
    if !renamed.is_empty() {
        println!("Nightbook is now Vixi Memory. Restart these apps: {}.", renamed.join(", "));
        if home::chosen().is_none() && former::is_moved(&home::user_home()?) {
            println!("Your memory is now in ~/.vixi/memory.");
        }
    }
    let is_terminal = std::io::stdout().is_terminal();
    let state = client.ask("GET", "/api/state", None)?;
    // Who updates has decided it already, and the settings have this too.
    if can_ask
        && is_terminal
        && is_new
        && !is_update
        && state["settings"]["floating"] == false
        && agree("Show what your AI remembers in a small window for a few seconds?", false)?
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
    let (chats, projects) = (count(of("sessions"), "past chat"), count(of("projects"), "project"));
    println!("{chats} in {projects}, {}.", memories(of("memories")));
    match of("review") {
        0 => {}
        1 => println!("1 memory waits for you: vixi-memory open"),
        review => println!("{review} memories wait for you: vixi-memory open"),
    }
    if of("unsorted") > 0 {
        println!("{} not sorted: ask any of your AI apps to sort your unsorted memories", memories(of("unsorted")));
    }
    for agent in state["agents"].as_array().into_iter().flatten().filter(|agent| agent["installed"] == true) {
        let connected = match (agent["connected"] == true, agent["off"] == true) {
            (true, false) => "connected",
            (true, true) => "connected, but switched off in its own settings",
            _ => "not connected: vixi-memory setup",
        };
        let name = agent["name"].as_str().unwrap_or_default();
        let chats = count(agent["sessions"].as_i64().unwrap_or_default(), "chat");
        let read = match agent["read"].as_bool() {
            Some(true) => format!(", {chats} read"),
            Some(false) => format!(", {chats} read, new ones are not"),
            None => String::new(),
        };
        // One that is switched off has that as its note.
        let note = agent["note"].as_str().filter(|_| agent["off"] == false);
        println!("{name}: {connected}{read}{}", note.map(|note| format!(". {note}")).unwrap_or_default());
    }
    let models = &state["models"];
    match models["state"].as_str().unwrap_or_default() {
        "ready" if models["waiting"] == 0 => println!("Search understands meaning."),
        "ready" => {
            println!("Search is learning {}.", count(models["waiting"].as_i64().unwrap_or_default(), "more passage"))
        }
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

fn memories(n: i64) -> String {
    if n == 1 { "1 memory".into() } else { format!("{n} memories") }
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
    use super::*;
    use proptest::prelude::*;

    proptest! {
        #[test]
        fn what_is_listed_is_read_as_it_is(
            names in prop::collection::vec("[a-z|\\\\ .›/-]{0,5}[a-z|\\\\]", 1..4),
            title in "[a-z|\\\\ .›/-]{0,9}[a-z|\\\\]",
            text in "[a-z|\\\\ ]{0,9}",
        ) {
            let names: Vec<String> = names.iter().map(|name| one_line(name)).collect();
            let line = write_line(&json!({"id": "k3ts8x2m", "place": names, "title": title, "text": text}));
            match read_line(&line) {
                Ok(read) => prop_assert_eq!(read, json!({"id": "k3ts8x2m", "place": names, "title": one_line(&title)})),
                // Agents and people write a place with them, so a name cannot have them.
                Err(_) => prop_assert!(names.iter().any(|name| name.contains(['/', '›'])), "{}", line),
            }
        }
    }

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
