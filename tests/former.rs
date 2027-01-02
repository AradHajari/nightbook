//! The move from version 0.2, when this program was called Nightbook: with real processes, and a home folder of its own
//! for each test. `FORMER_PROGRAM=file`, a copy of the real version 0.2.1, makes it the one that is moved from. Without
//! it, today's program plays that part.

#![cfg(unix)]

use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Write},
    os::unix::fs::{PermissionsExt, symlink},
    path::{Path, PathBuf},
    process::{Child, ChildStdin, ChildStdout, Command, Output, Stdio},
    time::{Duration, Instant},
};

const PROGRAM: &str = env!("CARGO_BIN_EXE_vixi-memory");

fn real_former() -> Option<PathBuf> {
    std::env::var_os("FORMER_PROGRAM").map(PathBuf::from)
}

/// Somebody's home folder. What runs in it ends with it, also when the test fails.
struct Person(tempfile::TempDir);

impl Drop for Person {
    fn drop(&mut self) {
        self.run(&["stop"]);
    }
}

impl Person {
    fn new() -> Person {
        Person(tempfile::tempdir().unwrap())
    }

    /// With a memory of version 0.2, whose process runs.
    fn with_former() -> Person {
        let person = Person::new();
        fs::create_dir(person.old()).unwrap();
        fs::write(person.old().join("settings.json"), r#"{"models": false}"#).unwrap();
        let saved = person.former().args(["remember", "Has a cat."]).output().unwrap();
        assert!(saved.status.success(), "{saved:?}");
        person.grows_old();
        person
    }

    /// Today's program says that it is the old one, if it plays that part.
    fn grows_old(&self) {
        if real_former().is_none() {
            let file = self.old().join("process.json");
            let text = fs::read_to_string(&file).unwrap();
            fs::write(file, text.replace(env!("CARGO_PKG_VERSION"), "0.2.1")).unwrap();
        }
    }

    fn path(&self, name: &str) -> PathBuf {
        self.0.path().join(name)
    }

    fn old(&self) -> PathBuf {
        self.path(".nightbook")
    }

    fn new_place(&self) -> PathBuf {
        self.path(".vixi/memory")
    }

    /// Nothing of the person who runs this test is touched, and no browser opens.
    fn start(&self, program: impl AsRef<std::ffi::OsStr>) -> Command {
        let mut command = Command::new(program);
        command.env_clear().env("HOME", self.0.path()).env("PATH", "/usr/bin:/bin").current_dir(self.0.path());
        command.env("VIXI_MEMORY_NO_BROWSER", "1").env("NIGHTBOOK_NO_BROWSER", "1");
        command.env("VIXI_MEMORY_APPS", self.path("Applications"));
        command
    }

    fn program(&self) -> Command {
        self.start(PROGRAM)
    }

    fn former(&self) -> Command {
        if let Some(program) = real_former() {
            return self.start(program);
        }
        let mut command = self.program();
        command.env("VIXI_MEMORY_HOME", self.old());
        command
    }

    fn run(&self, words: &[&str]) -> Output {
        self.program().args(words).output().unwrap()
    }

    fn says(&self, words: &[&str]) -> String {
        let run = self.run(words);
        assert!(run.status.success(), "{words:?}: {run:?}");
        String::from_utf8(run.stdout).unwrap()
    }

    fn refuses(&self, words: &[&str]) -> String {
        let run = self.run(words);
        assert!(!run.status.success(), "{words:?}: {run:?}");
        String::from_utf8(run.stderr).unwrap()
    }

    fn process(&self) -> Value {
        serde_json::from_slice(&fs::read(self.old().join("process.json")).unwrap()).unwrap()
    }

    /// The memory is in the new folder, whole and alone, and the old name leads there.
    fn is_moved(&self, memories: &str) {
        let status = self.says(&["status"]);
        assert!(status.contains(memories), "{status}");
        assert!(self.new_place().join("memory.db").exists() && !self.new_place().is_symlink());
        assert_eq!(fs::read_link(self.old()).unwrap(), self.new_place());
        assert_eq!(fs::read_dir(self.path(".vixi")).unwrap().count(), 1, "nothing is left over");
        assert_eq!(fs::read_to_string(self.new_place().join("settings.json")).unwrap(), r#"{"models": false}"#);
    }

    /// The memory is whole where it was.
    fn is_not_moved(&self, memories: &str) {
        let status = self.says(&["status"]);
        assert!(status.contains(memories), "{status}");
        assert!(self.old().join("memory.db").exists() && !self.old().is_symlink());
        assert!(!self.new_place().join("memory.db").exists());
    }
}

/// A program that is spoken to line by line: the pipe of a chat, or a command that asks questions.
struct Talk {
    child: Child,
    input: ChildStdin,
    output: BufReader<ChildStdout>,
}

impl Drop for Talk {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Talk {
    fn start(mut command: Command, words: &[&str]) -> Talk {
        let mut child = command.args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Talk { child, input, output }
    }

    fn say(&mut self, line: &str) {
        writeln!(self.input, "{line}").unwrap();
    }

    fn hear(&mut self) -> String {
        let mut line = String::new();
        assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "it ended");
        line.trim().into()
    }

    fn hear_about(&mut self, words: &str) -> String {
        std::iter::from_fn(|| Some(self.hear())).find(|line| line.contains(words)).unwrap()
    }

    fn tool(&mut self, name: &str, arguments: Value) -> String {
        let params = json!({"name": name, "arguments": arguments});
        self.say(&json!({"jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": params}).to_string());
        self.hear()
    }
}

#[test]
fn the_memory_moves_and_chats_that_are_open_go_on() {
    let person = Person::with_former();
    let mut chat = Talk::start(person.former(), &["mcp"]);
    assert!(chat.tool("recall", json!({"query": "cat"})).contains("Has a cat."));
    person.grows_old();

    person.is_moved("1 memory");
    let process = person.process();
    assert_eq!(process["version"], env!("CARGO_PKG_VERSION"), "the old one ended");
    let saved = chat.tool("remember", json!({"text": "Has a dog.", "title": "Has a dog", "place": "Me"}));
    assert!(saved.contains("Saved as"), "{saved}");
    assert!(person.says(&["recall", "dog"]).contains("Has a dog."));
    // One that only begins now with the old program is in the same memory too.
    let mut late = Talk::start(person.former(), &["mcp"]);
    assert!(late.tool("recall", json!({"query": "dog"})).contains("Has a dog."));
    person.is_moved("2 memories");
    assert_eq!(person.process(), process, "nobody started another one");
}

#[test]
fn many_that_start_at_once_make_one_memory() {
    let person = Person::with_former();
    // Today's program would start its own process in the old folder, which the old one does not.
    let chat = real_former().map(|_| Talk::start(person.former(), &["mcp"]));
    let all: Vec<_> = (0..8)
        .map(|n| {
            let mut command = person.program();
            command.args(["remember", &format!("Number {n}.")]).stdout(Stdio::null()).stderr(Stdio::piped());
            command.spawn().unwrap()
        })
        .collect();
    let memories = if chat.is_some() { "10 memories" } else { "9 memories" };
    if let Some(mut chat) = chat {
        let saved = chat.tool("remember", json!({"text": "Has a dog.", "title": "Has a dog", "place": "Me"}));
        assert!(saved.contains("Saved as"), "{saved}");
    }
    for run in all {
        let run = run.wait_with_output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    }
    person.is_moved(memories);
}

/// An open chat starts the process again if it ended. The name of the old program is a link to the new one by then.
#[test]
fn an_open_chat_can_be_the_one_that_moves_the_memory() {
    let Some(former) = real_former() else { return eprintln!("Not tested: this needs FORMER_PROGRAM.") };
    let person = Person::with_former();
    let program = person.path("nightbook");
    fs::copy(former, &program).unwrap();
    let mut chat = Talk::start(person.start(&program), &["mcp"]);
    assert!(chat.tool("recall", json!({"query": "cat"})).contains("Has a cat."));
    person.former().arg("stop").output().unwrap();
    fs::remove_file(&program).unwrap();
    symlink(PROGRAM, &program).unwrap();
    assert!(chat.tool("recall", json!({"query": "cat"})).contains("Has a cat."));
    assert_eq!(person.process()["version"], env!("CARGO_PKG_VERSION"));
    person.is_moved("1 memory");
}

/// `mv` of a whole folder is one step, and so is the move. Whatever a start does before or after it can be cut off.
#[test]
fn a_start_that_is_killed_anywhere_leaves_the_memory_whole() {
    let first = Person::with_former();
    first.former().arg("stop").output().unwrap();
    // It has ended when its lock is free. What it wrote last is still in `memory.db-wal` then.
    fs::File::open(first.old().join("lock")).unwrap().lock().unwrap();
    // They end together: a process that a killed start began can be late, and would begin after the end of this one.
    let mut all = vec![];
    for round in 0..40 {
        let person = Person::new();
        fs::create_dir(person.old()).unwrap();
        for entry in fs::read_dir(first.old()).unwrap() {
            let entry = entry.unwrap();
            if entry.file_type().unwrap().is_file() && entry.file_name() != "process.json" {
                fs::copy(entry.path(), person.old().join(entry.file_name())).unwrap();
            }
        }
        let mut start = person.program().arg("status").stdout(Stdio::null()).stderr(Stdio::null()).spawn().unwrap();
        std::thread::sleep(Duration::from_millis(round));
        start.kill().unwrap();
        start.wait().unwrap();
        person.is_moved("1 memory");
        all.push(person);
    }
    // The only moment in which something is there that does not belong there.
    first.former().arg("stop").output().unwrap();
    fs::create_dir(first.path(".vixi")).unwrap();
    symlink(first.new_place(), first.new_place()).unwrap();
    first.is_moved("1 memory");
}

#[test]
fn an_old_process_that_does_not_end_is_named_and_nothing_is_changed() {
    let person = Person::with_former();
    let process = person.process()["process"].to_string();
    /// A process that hangs, until the end of this.
    struct Held<'a>(&'a str);
    impl Held<'_> {
        fn send(&self, signal: &str) {
            assert!(Command::new("kill").args([signal, self.0]).status().unwrap().success());
        }
    }
    impl Drop for Held<'_> {
        fn drop(&mut self) {
            self.send("-CONT");
        }
    }
    let held = Held(&process);
    held.send("-STOP");
    let text = person.refuses(&["status"]);
    let old = person.old();
    let expected = format!("(process {process}) does not end, so your memory is still in {}.", old.display());
    assert!(text.contains(&expected) && text.contains("Nothing was changed."), "{text}");
    assert!(old.join("memory.db").exists() && !old.is_symlink() && !person.path(".vixi").exists());
    drop(held);
    person.is_moved("1 memory");
}

#[test]
fn where_it_cannot_move_it_stays_and_is_used_there() {
    // Something else has the name of the new folder, or of the one above it.
    for (name, text) in [(".vixi", "a file"), (".vixi/memory/thesis.txt", "of another program")] {
        let person = Person::with_former();
        let file = person.path(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(&file, text).unwrap();
        person.is_not_moved("1 memory");
        let process = person.process();
        assert_eq!(process["version"], env!("CARGO_PKG_VERSION"));
        person.says(&["remember", "Has a dog."]);
        person.is_not_moved("2 memories");
        assert_eq!(person.process(), process, "it does not begin anew each time");
        assert_eq!(fs::read_to_string(&file).unwrap(), text);
    }

    // Nothing can be written there, as on a full disk. Later it can.
    let person = Person::with_former();
    let above = person.path(".vixi");
    fs::create_dir(&above).unwrap();
    fs::set_permissions(&above, fs::Permissions::from_mode(0o500)).unwrap();
    person.is_not_moved("1 memory");
    fs::set_permissions(&above, fs::Permissions::from_mode(0o700)).unwrap();
    person.is_not_moved("1 memory");
    person.says(&["stop"]);
    person.is_moved("1 memory");
}

/// On macOS, `tests/hard.rs` makes a disk for this.
#[cfg(target_os = "linux")]
#[test]
fn nothing_is_copied_to_another_disk() {
    use std::os::unix::fs::MetadataExt;
    let (person, disk) = (Person::with_former(), tempfile::tempdir_in("/dev/shm").unwrap());
    assert_ne!(person.old().metadata().unwrap().dev(), disk.path().metadata().unwrap().dev());
    symlink(disk.path(), person.path(".vixi")).unwrap();
    person.is_not_moved("1 memory");
    assert_eq!(fs::read_dir(disk.path()).unwrap().count(), 0, "nothing is left over");
}

#[test]
fn a_memory_that_the_person_keeps_elsewhere_stays_there() {
    let person = Person::with_former();
    let elsewhere = person.path("disk");
    person.former().arg("stop").output().unwrap();
    fs::rename(person.old(), &elsewhere).unwrap();
    symlink(&elsewhere, person.old()).unwrap();
    assert!(person.says(&["status"]).contains("1 memory"));
    assert_eq!(fs::read_link(person.old()).unwrap(), elsewhere);
    assert_eq!(fs::read_link(person.new_place()).unwrap(), elsewhere.canonicalize().unwrap());
    person.says(&["stop"]);

    // The disk is not connected, before the move and after it. No new memory begins beside it.
    fs::rename(&elsewhere, person.path("away")).unwrap();
    for gone in [person.new_place(), person.old()] {
        let text = person.refuses(&["status"]);
        assert!(text.contains("which is not there.\nConnect the disk with your memory."), "{text}");
        if gone == person.new_place() {
            fs::remove_file(gone).unwrap();
        }
    }
    fs::rename(person.path("away"), &elsewhere).unwrap();
    assert!(person.says(&["status"]).contains("1 memory"));
}

#[test]
fn a_folder_that_was_chosen_is_used_and_nothing_moves() {
    let person = Person::with_former();
    let chosen = ["one", "two"].map(|name| person.path(name));
    for folder in &chosen {
        fs::create_dir(folder).unwrap();
        fs::write(folder.join("settings.json"), r#"{"models": false}"#).unwrap();
    }
    let with = |variables: &[(&str, &PathBuf)], words: &[&str]| {
        let run = person.program().envs(variables.iter().copied()).args(words).output().unwrap();
        assert!(run.status.success(), "{run:?}");
        String::from_utf8(run.stdout).unwrap()
    };
    let (former, now) = (("NIGHTBOOK_HOME", &chosen[0]), ("VIXI_MEMORY_HOME", &chosen[1]));
    with(&[former], &["remember", "Under the former name."]);
    assert!(with(&[former], &["status"]).contains("1 memory"));
    assert!(with(&[former, now], &["status"]).contains("0 memories"), "the new name wins");
    with(&[former], &["stop"]);
    with(&[now], &["stop"]);
    assert!(!person.old().is_symlink() && !person.path(".vixi").exists());
    person.is_moved("1 memory");
}

/// Somebody keeps the settings or the memory itself somewhere else. From another folder the links would lead elsewhere.
#[test]
fn what_the_folder_links_to_is_still_found() {
    let chat = r#"{"type":"user","uuid":"u1","timestamp":"2026-03-01T10:00:00.000Z","cwd":"/work/aster","sessionId":"11111111-1111-4111-8111-111111111111","entrypoint":"cli","origin":{"kind":"human"},"message":{"role":"user","content":"The blue heron lives here."}}"#;
    let person = Person::with_former();
    person.former().arg("stop").output().unwrap();
    fs::File::open(person.old().join("lock")).unwrap().lock().unwrap();
    fs::write(person.path("choices.json"), r#"{"models": false, "unread": ["claude"]}"#).unwrap();
    fs::remove_file(person.old().join("settings.json")).unwrap();
    symlink("../choices.json", person.old().join("settings.json")).unwrap();
    let chats = person.path(".claude/projects/-work-aster");
    fs::create_dir_all(&chats).unwrap();
    fs::write(chats.join("11111111-1111-4111-8111-111111111111.jsonl"), format!("{chat}\n")).unwrap();
    for _ in 0..2 {
        person.is_not_moved("0 past chats in 0 projects, 1 memory.");
        assert!(person.says(&["status"]).contains("0 chats read, new ones are not"));
        std::thread::sleep(Duration::from_millis(500));
    }

    person.says(&["stop"]);
    fs::File::open(person.old().join("lock")).unwrap().lock().unwrap();
    for folder in ["data", ".vixi/data"] {
        fs::create_dir_all(person.path(folder)).unwrap();
    }
    for file in ["memory.db", "memory.db-wal", "memory.db-shm"] {
        let (from, to) = (person.old().join(file), person.path("data").join(file));
        if from.exists() {
            fs::rename(from, to).unwrap();
        }
    }
    symlink("../data/memory.db", person.old().join("memory.db")).unwrap();
    person.is_not_moved("1 memory");
    assert_eq!(fs::read_dir(person.path(".vixi/data")).unwrap().count(), 0);

    // What is not there now may have said no to something, or is everything they have.
    for (file, its) in [("choices.json", "settings.json"), ("data", "memory.db")] {
        person.says(&["stop"]);
        fs::rename(person.path(file), person.path("away")).unwrap();
        let error = person.refuses(&["status"]);
        assert!(error.contains(its) && error.contains("which is not there."), "{error}");
        fs::rename(person.path("away"), person.path(file)).unwrap();
        person.is_not_moved("1 memory");
    }
}

/// However the folders are linked, chats that the person left out are not read.
#[test]
fn chats_that_were_left_out_stay_out() {
    let chat = r#"{"type":"user","uuid":"u1","timestamp":"2026-03-01T10:00:00.000Z","cwd":"/work/aster","sessionId":"11111111-1111-4111-8111-111111111111","entrypoint":"cli","origin":{"kind":"human"},"message":{"role":"user","content":"The blue heron lives here."}}"#;
    let no = r#"{"models": false, "unread": ["claude"]}"#;
    let person = || {
        let person = Person::with_former();
        person.former().arg("stop").output().unwrap();
        fs::File::open(person.old().join("lock")).unwrap().lock().unwrap();
        let chats = person.path(".claude/projects/-work-aster");
        fs::create_dir_all(&chats).unwrap();
        fs::write(chats.join("11111111-1111-4111-8111-111111111111.jsonl"), format!("{chat}\n")).unwrap();
        fs::create_dir(person.path(".vixi")).unwrap();
        person
    };
    let is_left_out = |person: &Person| {
        for _ in 0..2 {
            let status = person.says(&["status"]);
            assert!(status.contains("0 past chats in 0 projects, 1 memory."), "{status}");
            assert!(status.contains("0 chats read, new ones are not"), "{status}");
            std::thread::sleep(Duration::from_millis(500));
        }
    };

    // A link that goes over another one, and would find another file from the new place.
    let one = person();
    fs::write(one.path("choices.json"), no).unwrap();
    fs::write(one.path(".vixi/choices.json"), r#"{"models": false}"#).unwrap();
    fs::remove_file(one.old().join("settings.json")).unwrap();
    symlink(".", one.old().join("current")).unwrap();
    symlink("current/../choices.json", one.old().join("settings.json")).unwrap();
    is_left_out(&one);

    // The new folder has only a link to the memory, and nothing in it says no.
    let two = person();
    fs::write(two.old().join("settings.json"), no).unwrap();
    fs::create_dir(two.new_place()).unwrap();
    symlink(two.old().join("memory.db"), two.new_place().join("memory.db")).unwrap();
    for settings in [None, Some(r#"{"models": false}"#)] {
        if let Some(settings) = settings {
            fs::write(two.new_place().join("settings.json"), settings).unwrap();
        }
        let error = two.refuses(&["status"]);
        assert!(error.contains("have different settings for the same memory."), "{error}");
        assert!(error.contains("no chats were read."), "{error}");
    }
    fs::rename(two.old().join("settings.json"), two.new_place().join("settings.json")).unwrap();
    is_left_out(&two);

    // Somebody moved the memory by hand, and left what says no where it was, with a copy of it.
    let three = person();
    for name in ["settings.json", "settings.json.bak"] {
        fs::write(three.old().join(name), no).unwrap();
    }
    fs::create_dir(three.new_place()).unwrap();
    for file in ["memory.db", "memory.db-wal", "memory.db-shm"] {
        let from = three.old().join(file);
        if from.exists() {
            fs::rename(from, three.new_place().join(file)).unwrap();
        }
    }
    let error = three.refuses(&["status"]);
    assert!(
        error.contains("The settings.json of Nightbook is still in ") && error.contains("no chats were read."),
        "{error}"
    );
    fs::rename(three.old().join("settings.json"), three.new_place().join("settings.json")).unwrap();
    is_left_out(&three);
}

/// The old program can go on after `uninstall` and begin anew in the old folder.
#[test]
fn two_memories_are_never_chosen_from_in_silence() {
    let person = Person::with_former();
    person.is_moved("1 memory");
    person.says(&["uninstall"]);
    fs::create_dir(person.old()).unwrap();
    fs::write(person.old().join("settings.json"), r#"{"models": false}"#).unwrap();
    for words in ["Has a dog.", "Has a horse."] {
        assert!(person.former().args(["remember", words]).status().unwrap().success());
    }
    let files = || {
        let all = [person.old(), person.new_place()].map(|folder| {
            let names = fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().file_name());
            names.collect::<std::collections::BTreeSet<_>>()
        });
        (all, fs::read(person.new_place().join("memory.db")).unwrap())
    };
    let before = files();
    for words in [&["status"][..], &["remember", "Has a cow."]] {
        let error = person.refuses(words);
        let [old, new] = [person.old(), person.new_place()].map(|folder| folder.display().to_string());
        assert!(
            error.contains(&format!("There are two memories: {old} (with 2 memories, changed last on 20")),
            "{error}"
        );
        assert!(error.contains(&format!(" and {new} (with 1 memory, changed last on 20")), "{error}");
        assert!(error.contains("move the folder that you do not want to another place"), "{error}");
    }
    assert!(before == files(), "nothing was written");

    // Two names of one file are no choice.
    person.former().arg("stop").output().unwrap();
    fs::rename(person.old(), person.path("away")).unwrap();
    fs::create_dir(person.old()).unwrap();
    symlink(person.new_place().join("memory.db"), person.old().join("memory.db")).unwrap();
    assert!(person.says(&["status"]).contains("1 memory"));
}

#[test]
fn setup_says_once_what_is_new() {
    let person = Person::with_former();
    let config = person.path(".codex/config.toml");
    fs::create_dir(config.parent().unwrap()).unwrap();
    fs::write(&config, "[mcp_servers.nightbook]\ncommand = \"nightbook\"\nargs = [\"mcp\"]\n").unwrap();
    let moved = "Nightbook is now Vixi Memory. Restart these apps: Codex.\nYour memory is now in ~/.vixi/memory.\n";
    for new in [moved, ""] {
        assert_eq!(person.says(&["setup"]), format!("Codex is connected.\n{new}"));
    }
}

#[test]
fn what_starts_at_login_is_exchanged() {
    let person = Person::with_former();
    let place = if cfg!(target_os = "macos") {
        "Library/LaunchAgents/nightbook.plist"
    } else if Path::new("/run/systemd/system").exists() {
        ".config/systemd/user/default.target.wants/nightbook.service"
    } else {
        ".config/autostart/nightbook.desktop"
    };
    let former = person.path(place);
    fs::create_dir_all(former.parent().unwrap()).unwrap();
    fs::write(&former, "the old one").unwrap();
    let mut share = Talk::start(person.program(), &["share", "folder", person.0.path().to_str().unwrap()]);
    share.hear_about("vixi-memory join");
    let now = person.path(&place.replace("nightbook", "vixi-memory"));
    let start = Instant::now();
    while former.exists() || !fs::read_to_string(&now).is_ok_and(|text| text.contains(PROGRAM)) {
        assert!(
            start.elapsed() < Duration::from_secs(20),
            "{}",
            fs::read_dir(former.parent().unwrap()).unwrap().count()
        );
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn uninstalling_takes_both_names_out() {
    let person = Person::with_former();
    let (bin, config) = (person.path(".local/bin"), person.path(".codex/config.toml"));
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir(config.parent().unwrap()).unwrap();
    let program = bin.join("vixi-memory");
    fs::copy(PROGRAM, &program).unwrap();
    symlink("vixi-memory", bin.join("nightbook")).unwrap();
    // An entry that no `setup` has renamed yet.
    let entry =
        format!("[mcp_servers.nightbook]\ncommand = \"{}\"\nargs = [\"mcp\"]\n", bin.join("nightbook").display());
    fs::write(&config, format!("model = \"x\"\n\n{entry}")).unwrap();
    let run = person.start(&program).arg("uninstall").output().unwrap();
    let said = String::from_utf8_lossy(&run.stdout);
    assert!(run.status.success() && said.contains("Removed from Codex."), "{run:?}");
    assert!(said.contains(&format!("Your memory is still in {}.", person.new_place().display())), "{said}");
    assert_eq!(fs::read_to_string(config).unwrap().trim(), "model = \"x\"");
    assert!(!person.old().is_symlink() && !person.old().exists() && !bin.join("nightbook").is_symlink());
    assert!(program.exists() && person.new_place().join("memory.db").exists());
}

#[test]
fn installing_puts_a_link_where_the_old_program_was() {
    use sha2::{Digest, Sha256};
    let target = match (std::env::consts::OS, std::env::consts::ARCH) {
        ("macos", _) => "aarch64-apple-darwin".to_string(),
        (_, machine) => format!("{machine}-unknown-linux-gnu"),
    };
    let release = tempfile::tempdir().unwrap();
    let file = format!("vixi-memory-{target}.tar.gz");
    let folder = Path::new(PROGRAM).parent().unwrap();
    let mut pack = Command::new("tar");
    pack.arg("-czf").arg(release.path().join(&file)).arg("-C").arg(folder).arg("vixi-memory");
    assert!(pack.status().unwrap().success());
    let sum = Sha256::digest(fs::read(release.path().join(&file)).unwrap());
    let sum: String = sum.iter().map(|byte| format!("{byte:02x}")).collect();
    fs::write(release.path().join("SHA256SUMS"), format!("{sum}  {file}\n")).unwrap();

    let script = |path: &Path, says: &str| {
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        fs::write(path, format!("#!/bin/sh\necho '{says}'\n")).unwrap();
        fs::set_permissions(path, fs::Permissions::from_mode(0o755)).unwrap();
    };
    let install = |person: &Person, shell: &str, path: &str| {
        let mut install = person.start("sh");
        install
            .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/install.sh"))
            .env("PATH", path)
            .env("SHELL", format!("/bin/{shell}"));
        install.env("VIXI_MEMORY_RELEASES", format!("file://{}", release.path().display()));
        let run = install.output().unwrap();
        assert!(run.status.success(), "{run:?}");
        String::from_utf8(run.stdout).unwrap()
    };
    for (former, is_ours) in [("nightbook 0.2.1", true), ("Another program.", false)] {
        let person = Person::new();
        let (bin, other) = (person.path(".local/bin"), person.path("other"));
        script(&bin.join("nightbook"), former);
        let path = |first: &Path| format!("{}:{}:/usr/bin:/bin", first.display(), bin.display());
        // The second time it is an update.
        for _ in 0..2 {
            let said = install(&person, "zsh", &path(&bin));
            assert!(said.starts_with(&format!("Installed vixi-memory {} in ~/.local/bin.", env!("CARGO_PKG_VERSION"))));
            assert!(!said.contains("PATH") && said.contains("Next: ~/.local/bin/vixi-memory setup"), "{said}");
            assert_eq!(fs::read_link(bin.join("nightbook")).is_ok_and(|to| to == Path::new("vixi-memory")), is_ours);
            let run = person.start(bin.join("nightbook")).arg("--version").output().unwrap();
            assert_eq!(run.stdout.starts_with(b"vixi-memory "), is_ours);
        }
        assert_eq!(fs::read_dir(&bin).unwrap().count(), 2, "nothing is left over");

        script(&other.join("vixi-memory"), "");
        let said = install(&person, "zsh", &path(&other));
        let first = other.join("vixi-memory");
        assert!(
            said.contains(&format!("Another program called vixi-memory comes first in your PATH: {}", first.display()))
        );
        assert!(said.contains("type ~/.local/bin/vixi-memory instead."), "{said}");
    }

    // Where the terminal would not find it, one line to paste makes it so, and the person decides.
    let person = Person::new();
    let bash = if cfg!(target_os = "macos") { ".bash_profile" } else { ".bashrc" };
    for (shell, file) in [("zsh", ".zshrc"), ("bash", bash), ("fish", ""), ("tcsh", "")] {
        let said = install(&person, shell, "/usr/bin:/bin");
        assert!(said.contains("open a new terminal"), "{said}");
        let line = said.lines().find_map(|line| line.strip_prefix("  "));
        if file.is_empty() {
            assert_eq!(line, (shell == "fish").then_some(r#"fish_add_path "$HOME/.local/bin""#));
            continue;
        }
        assert!(!person.path(file).exists());
        assert!(person.start("sh").args(["-c", line.unwrap()]).status().unwrap().success());
        let find = format!(". ~/{file} && vixi-memory --version");
        assert!(person.start("sh").args(["-c", &find]).status().unwrap().success(), "{said}");
    }
}

/// The two computers of somebody who updates one after the other.
#[test]
fn sharing_goes_on_between_the_two_versions() {
    if real_former().is_none() {
        return eprintln!("Not tested: this needs FORMER_PROGRAM.");
    }
    let (one, two, place) = (Person::with_former(), Person::new(), tempfile::tempdir().unwrap());
    fs::create_dir_all(two.new_place()).unwrap();
    fs::write(two.new_place().join("settings.json"), r#"{"models": false}"#).unwrap();
    let place = place.path().to_str().unwrap();
    let mut share = Talk::start(one.former(), &["share", "folder", place]);
    let code = share.hear_about("nightbook join").split(' ').next_back().unwrap().to_string();
    let mut join = Talk::start(two.program(), &["join", &code]);
    join.hear_about("The shared folder");
    join.say(place);
    for side in [&mut share, &mut join] {
        side.hear_about("Waiting");
        side.say("y");
    }
    join.hear_about("now share one memory");
    share.hear_about("24 words");
    share.say("y");

    let arrives = |person: &Person, former: bool, text: &str| {
        let start = Instant::now();
        loop {
            let mut ask = if former { person.former() } else { person.program() };
            let said = String::from_utf8(ask.args(["recall", text]).output().unwrap().stdout).unwrap();
            if said.contains(text) {
                return;
            }
            assert!(start.elapsed() < Duration::from_secs(120), "{text:?} did not arrive: {said}");
            std::thread::sleep(Duration::from_millis(300));
        }
    };
    arrives(&two, false, "Has a cat.");
    two.says(&["remember", "Has a dog."]);
    arrives(&one, true, "Has a dog.");

    // The first one is updated too.
    one.is_moved("2 memories");
    two.says(&["remember", "Has a horse."]);
    arrives(&one, false, "Has a horse.");
    one.says(&["remember", "Has a parrot."]);
    arrives(&two, false, "Has a parrot.");
    assert_eq!(fs::read_dir(place).unwrap().count(), 1, "still one place");
}
