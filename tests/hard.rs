//! The worst that can happen, done for real. It takes minutes, so it runs only when asked for:
//! `cargo test --release --test hard -- --ignored --nocapture`. With `VIXI_MEMORY_MODELS=folder`, a folder that holds
//! the search models, the process is also killed while it embeds. `ROUNDS=50` makes it shorter.

#![cfg(unix)]

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    process::{Command, Output, Stdio},
    thread::JoinHandle,
    time::{Duration, Instant},
};

/// New messages in each round.
const MESSAGES: usize = 300;
const READ: &str = "SELECT count(*) FROM item WHERE session IS NOT NULL";

/// The home folder of the person, beside the one of the program.
fn person(home: &Path) -> PathBuf {
    home.with_file_name("person")
}

fn program(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vixi-memory"));
    command.env("VIXI_MEMORY_HOME", home).env("HOME", person(home)).current_dir(home);
    command.env("VIXI_MEMORY_NO_BROWSER", "1");
    command
}

fn run(home: &Path, words: &[&str]) -> Output {
    program(home).args(words).output().unwrap()
}

fn process(home: &Path) -> Option<u32> {
    let address: Value = serde_json::from_slice(&std::fs::read(home.join("process.json")).ok()?).ok()?;
    address["process"].as_u64().map(|process| process as u32)
}

fn kill(process: u32) {
    // Nothing to kill when it has already ended.
    let _ = Command::new("kill").args(["-9", &process.to_string()]).stderr(Stdio::null()).status();
}

fn settings(home: &Path, models: bool) {
    std::fs::create_dir_all(home).unwrap();
    std::fs::write(home.join("settings.json"), json!({"models": models}).to_string()).unwrap();
}

/// A Claude session with this many messages, which grows as a real one does.
fn say(home: &Path, from: usize, to: usize) {
    let folder = person(home).join(".claude/projects/-work-app");
    std::fs::create_dir_all(&folder).unwrap();
    let session = "11111111-1111-4111-8111-111111111111";
    let path = folder.join(format!("{session}.jsonl"));
    let mut log = std::fs::File::options().append(true).create(true).open(path).unwrap();
    for n in from..to {
        let line = json!({"type": "user", "uuid": format!("u{n}"), "sessionId": session, "cwd": "/work/app", "isSidechain": false,
            "timestamp": "2026-03-01T10:00:01.000Z", "origin": {"kind": "human"}, "promptSource": "typed",
            "message": {"role": "user", "content": format!("Message {n}. {}", "The lighthouse keeper counts ships. ".repeat(15))}});
        writeln!(log, "{line}").unwrap();
    }
}

fn number(db: &rusqlite::Connection, sql: &str) -> i64 {
    db.query_row(sql, [], |row| row.get(0)).unwrap()
}

/// What must be true of the file however the process ended.
fn check(home: &Path) -> rusqlite::Connection {
    let db = rusqlite::Connection::open(home.join("memory.db")).unwrap();
    let whole: String = db.query_row("PRAGMA integrity_check", [], |row| row.get(0)).unwrap();
    assert_eq!(whole, "ok");
    db.execute("INSERT INTO words(words) VALUES('integrity-check')", []).unwrap();
    let bad = "SELECT count(*) FROM passage WHERE vector IS NOT NULL AND length(vector)<>384";
    assert_eq!(number(&db, bad), 0);
    let unindexed =
        "SELECT count(*) FROM item WHERE n NOT IN (SELECT item FROM passage) OR n NOT IN (SELECT rowid FROM words)";
    assert_eq!(number(&db, unindexed), 0);
    db
}

/// Saves notes as fast as the program takes them until `killer` has done its work. Gives those it said were saved, and the one it was
/// at, which may be there or not.
fn save_until_killed(home: &Path, round: usize, killer: &JoinHandle<()>) -> (Vec<String>, Option<String>) {
    let mut agent = program(home).arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
    let mut input = agent.stdin.take().unwrap();
    let mut output = BufReader::new(agent.stdout.take().unwrap());
    let mut saved = vec![];
    let unsure = loop {
        let text = format!("Note {} of round {round}.", saved.len());
        let arguments = json!({"text": text, "about": [], "scope": "everywhere"});
        let params = json!({"name": "remember", "arguments": arguments});
        writeln!(input, "{}", json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params})).unwrap();
        let mut answer = String::new();
        output.read_line(&mut answer).unwrap();
        if !answer.contains("Saved as") {
            break Some(text);
        }
        saved.push(text);
        if killer.is_finished() {
            break None;
        }
    };
    drop(input);
    agent.wait().unwrap();
    (saved, unsure)
}

#[test]
#[ignore]
fn nothing_that_was_saved_is_lost_when_it_is_killed() {
    let rounds: usize = std::env::var("ROUNDS").map_or(200, |rounds| rounds.parse().unwrap());
    let folder = tempfile::tempdir().unwrap();
    let home = &folder.path().join("home");
    let models = std::env::var_os("VIXI_MEMORY_MODELS");
    settings(home, models.is_some());
    if let Some(models) = &models {
        std::os::unix::fs::symlink(models, home.join("models")).unwrap();
    }
    let (mut saved, mut unsure) = (vec![], vec![]);
    let (mut messages, mut vectors, mut unread, mut embedding) = (0, 0, 0, 0);
    for round in 0..rounds {
        say(home, round * MESSAGES, (round + 1) * MESSAGES);
        let killer = std::thread::spawn({
            let home = home.to_path_buf();
            // Every second time it is still reading. With models it has to load them before it can embed.
            let most = [[60, 400], [300, 12000]][models.is_some() as usize][round % 2];
            let wait = Duration::from_millis(rand::random_range(0..most));
            move || {
                let start = Instant::now();
                while process(&home).is_none() {
                    assert!(start.elapsed() < Duration::from_secs(30), "it did not start");
                    std::thread::sleep(Duration::from_millis(1));
                }
                std::thread::sleep(wait);
                kill(process(&home).unwrap());
            }
        });
        let (notes, last) = save_until_killed(home, round, &killer);
        killer.join().unwrap();
        // Another one has started if the pipe asked again.
        kill(process(home).unwrap());
        std::fs::remove_file(home.join("process.json")).unwrap();
        saved.extend(notes);
        unsure.extend(last);

        let db = check(home);
        let now = (number(&db, READ), number(&db, "SELECT count(*) FROM passage WHERE vector IS NOT NULL"));
        unread += (now.0 < ((round + 1) * MESSAGES) as i64) as usize;
        embedding += (now.1 > vectors) as usize;
        assert!(now.0 >= messages && now.1 >= vectors, "round {round} lost something");
        (messages, vectors) = now;
    }
    // What was left unread is read, once.
    let start = Instant::now();
    while messages < (rounds * MESSAGES) as i64 {
        assert!(start.elapsed() < Duration::from_secs(60), "messages are missing");
        run(home, &["status"]);
        std::thread::sleep(Duration::from_millis(200));
        messages = number(&rusqlite::Connection::open(home.join("memory.db")).unwrap(), READ);
    }
    run(home, &["stop"]);
    let db = check(home);
    let count = |text: &String| -> i64 {
        db.query_row("SELECT count(*) FROM item WHERE text=?", [text], |row| row.get(0)).unwrap()
    };
    saved.iter().for_each(|text| assert_eq!(count(text), 1, "{text}"));
    let half: i64 = unsure.iter().map(count).sum();
    assert_eq!(number(&db, READ), (rounds * MESSAGES) as i64, "read once");
    println!(
        "killed {rounds} times. {} notes were saved and all are there; of {} that got no answer, {half} are. \
         {messages} messages, each there once; {unread} times it was killed before it had read the newest. \
         {vectors} vectors, all whole, made in {embedding} rounds",
        saved.len(),
        unsure.len()
    );
}

#[test]
#[ignore]
fn two_that_start_at_the_same_moment_become_one() {
    let mut slowest = Duration::ZERO;
    for round in 0..50 {
        let folder = tempfile::tempdir().unwrap();
        let home = &folder.path().join("home");
        settings(home, false);
        let start = Instant::now();
        let both = ["one", "two"].map(|text| {
            program(home).args(["remember", text]).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn().unwrap()
        });
        for run in both {
            let run = run.wait_with_output().unwrap();
            assert!(run.status.success(), "round {round}: {}", String::from_utf8_lossy(&run.stderr));
        }
        slowest = slowest.max(start.elapsed());
        let status = run(home, &["status"]);
        assert!(String::from_utf8_lossy(&status.stdout).contains("2 memories"), "round {round}: {status:?}");
        let log = std::fs::read_to_string(home.join("log.txt")).unwrap();
        assert_eq!(log, "", "losing the race is no error");
        run(home, &["stop"]);
    }
    println!("50 times two at once: always one process, both memories saved, at most {slowest:?}");
}

/// A small disk of its own, taken away at the end.
#[cfg(target_os = "macos")]
struct Disk {
    folder: tempfile::TempDir,
}

#[cfg(target_os = "macos")]
impl Disk {
    fn new() -> Disk {
        let folder = tempfile::tempdir().unwrap();
        std::fs::create_dir(folder.path().join("disk")).unwrap();
        let disk = Disk { folder };
        disk.hdiutil(&["create", "-size", "24m", "-fs", "HFS+", "-volname", "vixi-memory-test", "image.dmg"]);
        disk.hdiutil(&["attach", "-nobrowse", "-mountpoint", "disk", "image.dmg"]);
        disk
    }

    fn hdiutil(&self, words: &[&str]) {
        let done = Command::new("hdiutil").args(words).current_dir(self.folder.path()).output().unwrap();
        assert!(done.status.success(), "{}", String::from_utf8_lossy(&done.stderr));
    }

    fn path(&self) -> PathBuf {
        self.folder.path().join("disk")
    }
}

#[cfg(target_os = "macos")]
impl Drop for Disk {
    fn drop(&mut self) {
        let _ = Command::new("hdiutil").args(["detach", "-force"]).arg(self.path()).output();
    }
}

#[test]
#[ignore]
#[cfg(target_os = "macos")]
fn a_full_disk_is_said_and_nothing_is_lost() {
    let disk = Disk::new();
    let home = disk.path().join("home");
    settings(&home, false);
    let save = |text: &str| {
        let run = run(&home, &["remember", text]);
        (run.status.success(), String::from_utf8_lossy(&run.stderr).into_owned())
    };
    assert_eq!(save("Before."), (true, String::new()));

    // Everything that is free, down to the last block.
    let mut filler = std::fs::File::create(disk.path().join("filler")).unwrap();
    let mut size = 1 << 20;
    while size > 0 {
        if filler.write_all(&vec![7; size]).is_err() {
            size /= 2;
        }
    }
    let (mut saved, mut refused) = (vec!["Before.".to_string()], 0);
    for n in 0..40 {
        // The file may still have some room inside.
        let text = format!("Note {n}: {}", "wide ".repeat(150));
        let (is_saved, said) = save(&text);
        if is_saved {
            saved.push(text.trim().into());
        } else {
            assert!(said.contains("The disk is full"), "{said}");
            refused += 1;
        }
    }
    assert!(refused > 0, "the disk was not full");
    let status = run(&home, &["status"]);
    assert!(status.status.success(), "reading goes on: {}", String::from_utf8_lossy(&status.stderr));

    drop(filler);
    std::fs::remove_file(disk.path().join("filler")).unwrap();
    assert_eq!(save("After."), (true, String::new()));
    saved.push("After.".into());
    run(&home, &["stop"]);
    let db = check(&home);
    for text in &saved {
        let there: i64 = db.query_row("SELECT count(*) FROM item WHERE text=?", [text], |row| row.get(0)).unwrap();
        assert_eq!(there, 1, "{text}");
    }
    assert_eq!(number(&db, "SELECT count(*) FROM item"), saved.len() as i64);
    println!("a full disk: {refused} notes refused with a plain sentence, {} saved and all there", saved.len());
}
