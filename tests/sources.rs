//! Every rule about who wrote a message, on small made-up logs in `tests/fixtures`.

use serde_json::{Value, json};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tempfile::{TempDir, tempdir};
use vixi_memory::reader::{Progress, Reader};
use vixi_memory::record::Who::{self, *};
use vixi_memory::sources::{About, Antigravity, Claude, Codex, Gemini, OpenCode, Pi, Source, Turn};
use vixi_memory::store::{Page, Store};

const DONE: &str = "UPDATE session_message SET time_updated = 400, data = json_set(data, '$.time.completed', 400,
                    '$.content[0].text', 'Half an answer no more') WHERE id = 'msg_f'";

fn fixture(name: &str) -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures").join(name)
}

/// Reads a place from a cursor to its end.
fn read_from(source: &dyn Source, place: &Path, cursor: &str) -> (Vec<About>, Vec<Turn>, String) {
    let (mut sessions, mut turns, mut cursor) = (Vec::new(), Vec::new(), cursor.to_string());
    loop {
        let batch = source.read(place, &cursor).unwrap();
        sessions.extend(batch.sessions);
        turns.extend(batch.turns);
        cursor = batch.cursor;
        if !batch.more {
            return (sessions, turns, cursor);
        }
    }
}

fn read(source: &dyn Source, place: &Path) -> (Vec<About>, Vec<Turn>) {
    let (sessions, turns, _) = read_from(source, place, "");
    (sessions, turns)
}

fn place(source: &dyn Source, part: &str) -> PathBuf {
    source.places().into_iter().find(|path| path.to_string_lossy().contains(part)).unwrap()
}

fn said(turns: &[Turn]) -> Vec<(Who, &str)> {
    turns.iter().map(|turn| (turn.who, turn.text.as_str())).collect()
}

fn ids(turns: &[Turn]) -> Vec<(&str, &str)> {
    turns.iter().map(|turn| (turn.session.as_str(), turn.id.as_str())).collect()
}

fn database(path: &Path, sql: &str) {
    let sql = fs::read_to_string(fixture(sql)).unwrap();
    rusqlite::Connection::open(path).unwrap().execute_batch(&sql).unwrap();
}

fn copy(from: &Path, to: &Path) {
    fs::create_dir_all(to).unwrap();
    for entry in fs::read_dir(from).unwrap().flatten() {
        let to = to.join(entry.file_name());
        if entry.path().is_dir() { copy(&entry.path(), &to) } else { fs::copy(entry.path(), to).map(drop).unwrap() }
    }
}

/// A log at `path` below `home`, with one record per line.
fn log(home: &Path, path: &str, records: &[Value]) -> PathBuf {
    let path = home.join(path);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, records.iter().map(|record| format!("{record}\n")).collect::<String>()).unwrap();
    path
}

/// What the person typed in a Claude session, one message a second.
fn claude_prompts(folder: &str, contents: &[Value]) -> Vec<Value> {
    let record = |(i, content): (usize, &Value)| {
        json!({"type": "user", "uuid": format!("u{i}"), "timestamp": format!("2026-03-01T10:00:{i:02}Z"),
               "cwd": folder, "message": {"role": "user", "content": content}})
    };
    contents.iter().enumerate().map(record).collect()
}

fn add(path: &Path, text: &str) {
    fs::File::options().append(true).open(path).unwrap().write_all(text.as_bytes()).unwrap();
}

/// Everything in the memory after reading, by session.
fn remembered(reader: &mut Reader, store: &Mutex<Store>) -> Vec<(String, Vec<String>)> {
    reader.read(store, &Progress::default()).unwrap();
    let store = store.lock().unwrap();
    let (sessions, _) = store.sessions(&Page { limit: 100, ..Page::default() }, false).unwrap();
    let texts =
        |id| store.messages(id, None, false, 100, true).unwrap().into_iter().map(|message| message.text).collect();
    sessions.iter().map(|view| (view.session.project.clone(), texts(&view.session.id))).collect()
}

fn claude(home: PathBuf) -> Claude {
    Claude { home, t3: vec![] }
}

fn codex(home: PathBuf) -> Codex {
    Codex { home, t3: vec![] }
}

fn antigravity(home: &Path) -> Antigravity {
    Antigravity { homes: vec![home.to_path_buf()], t3: vec![] }
}

#[test]
fn claude_tells_what_a_person_typed_from_everything_else() {
    let claude = claude(fixture("claude"));
    assert_eq!(claude.places().len(), 4, "subagents are not places");
    let (sessions, turns) = read(&claude, &place(&claude, "11111111"));
    let expected = [
        (Person, "Use tabs in this project"),
        (Agent, "Tabs it is."),
        (Person, "SQLite\none file is enough"),
        (Person, "only the parser"),
        (Person, "cargo test"),
        (Person, r#"<pasted_content id="1">error: oops</pasted_content> fix this"#),
        (Person, "What is in this picture?"),
        (Person, "also update the docs"),
        (Person, "and the tests"),
        (Program, "Please review"),
        (Agent, "Naïve café ✓ done."),
    ];
    assert_eq!(said(&turns), expected);
    let about = &sessions[0];
    assert_eq!(about.title.as_deref(), Some("Tabs"));
    assert_eq!(about.folder.as_deref(), Some(Path::new("/work/app")));
    assert_eq!(about.started, Some(1_772_359_201_000));

    let (_, turns) = read(&claude, &place(&claude, "33333333"));
    assert_eq!(said(&turns), [(Program, "Name this branch")]);
}

#[test]
fn a_claude_fork_gives_copies_the_identity_of_the_original() {
    let claude = claude(fixture("claude"));
    let (_, original) = read(&claude, &place(&claude, "11111111"));
    let (sessions, fork) = read(&claude, &place(&claude, "22222222"));
    let copies: Vec<_> = original[..2].iter().map(|turn| Turn { copied: true, ..turn.clone() }).collect();
    assert_eq!(fork[..2], copies);
    assert_eq!((fork[2].session.as_str(), fork[2].text.as_str()), (sessions[1].session.as_str(), "Now try spaces"));
    let known: Vec<_> = sessions.iter().map(|about| (&about.session[..4], about.copied)).collect();
    assert_eq!(known, [("1111", true), ("2222", false)]);
    assert_eq!(sessions[0].folder.as_deref(), Some(Path::new("/work/app")), "in case its own log is gone");
}

#[test]
fn an_original_wins_over_its_copy_in_a_fork_in_any_order() {
    let home = tempdir().unwrap();
    let (mine, other) = (home.path().join("mine"), home.path().join("other"));
    for folder in [&mine, &other] {
        fs::create_dir_all(folder.join(".git")).unwrap();
        let name = folder.file_name().unwrap().display();
        fs::write(folder.join(".git/config"), format!("[remote \"origin\"]\nurl = https://h.org/me/{name}\n")).unwrap();
    }
    let write = |name: &str, folder: &Path, text: &str, original: bool| {
        let mut records = claude_prompts(folder.to_str().unwrap(), &[json!(text)]);
        if !original {
            records[0]["forkedFrom"] = json!({"sessionId": "one", "messageUuid": "u0"});
        }
        log(home.path(), &format!("projects/{name}.jsonl"), &records)
    };
    let sources = || -> Vec<Box<dyn Source>> { vec![Box::new(claude(home.path().into()))] };
    for original_is_newer in [true, false] {
        let store = Mutex::new(Store::in_memory().unwrap());
        let fork = write("a/two", &other, "Paint it red", false);
        let original = write("b/one", &mine, "Paint it blue", true);
        let old = if original_is_newer { &fork } else { &original };
        let hour_ago = std::time::SystemTime::now() - std::time::Duration::from_secs(3600);
        fs::File::options().write(true).open(old).unwrap().set_modified(hour_ago).unwrap();
        let mut reader = Reader::new(sources());
        let expected = [("h.org/me/mine".to_string(), vec!["Paint it blue".to_string()])];
        assert_eq!(remembered(&mut reader, &store), expected);
        store.lock().unwrap().read_again().unwrap();
        reader.start_over();
        assert_eq!(remembered(&mut reader, &store), expected, "also when everything is read again");
    }
}

#[test]
fn a_session_keeps_its_project_when_its_folder_is_gone() {
    let home = tempdir().unwrap();
    let shop = home.path().join("worktrees/shop/fix");
    fs::create_dir_all(shop.join(".git")).unwrap();
    fs::write(shop.join(".git/config"), "[remote \"origin\"]\nurl = https://h.org/me/shop\n").unwrap();
    let place = log(home.path(), "projects/a/one.jsonl", &claude_prompts(shop.to_str().unwrap(), &[json!("One")]));
    let store = Mutex::new(Store::in_memory().unwrap());
    let reader = || Reader::new(vec![Box::new(claude(home.path().into()))]);
    assert_eq!(remembered(&mut reader(), &store)[0].0, "h.org/me/shop");

    fs::remove_dir_all(&shop).unwrap();
    add(&place, &format!("{}\n", claude_prompts(shop.to_str().unwrap(), &[json!("One"), json!("Two")])[1]));
    assert_eq!(remembered(&mut reader(), &store), [("h.org/me/shop".into(), vec!["One".into(), "Two".into()])]);
}

#[test]
fn claude_leaves_out_what_programs_put_around_a_prompt() {
    let home = tempdir().unwrap();
    let text = |text: &str| json!({"type": "text", "text": text});
    let reminder = "<system-reminder>be good: <command-args>no</command-args></system-reminder>";
    let prompts = [
        json!([text(reminder), text("Move the login")]),
        json!(format!("Fix the lamp\n{reminder}")),
        json!(format!("\n{reminder}")),
        json!("<ide_opened_file>The user opened a.rs</ide_opened_file>"),
        json!("<teammate-message from=\"x\">hello</teammate-message>"),
        json!([{"type": "tool_result", "tool_use_id": "t", "content": "no"}, text("Not that folder")]),
        json!("What does <system-reminder> mean?"),
    ];
    let place = log(home.path(), "projects/a/one.jsonl", &claude_prompts("/work/app", &prompts));
    let expected = ["Move the login", "Fix the lamp", "Not that folder", "What does <system-reminder> mean?"];
    assert_eq!(said(&read(&claude(home.path().into()), &place).1), expected.map(|text| (Person, text)));
}

#[test]
fn a_title_the_person_gave_stays() {
    let home = tempdir().unwrap();
    let claude = claude(home.path().into());
    let mut records = claude_prompts("/work/app", &[json!("Hello")]);
    records.push(json!({"type": "custom-title", "customTitle": "Mine"}));
    let place = log(home.path(), "projects/a/one.jsonl", &records);
    let (sessions, _, cursor) = read_from(&claude, &place, "");
    assert_eq!(sessions[0].title.as_deref(), Some("Mine"));

    add(&place, "{\"type\":\"ai-title\",\"aiTitle\":\"A guess\"}\n");
    let (sessions, _, cursor) = read_from(&claude, &place, &cursor);
    assert!(sessions.is_empty(), "{sessions:?}");

    // Another log in its place, in which nobody gave a title.
    records[1] = json!({"type": "ai-title", "aiTitle": "A guess about something else"});
    log(home.path(), "projects/a/one.jsonl", &records);
    assert_eq!(read_from(&claude, &place, &cursor).0[0].title.as_deref(), Some("A guess about something else"));
}

#[test]
fn t3_knows_who_sent_a_prompt_and_the_title_and_folder() {
    let folder = tempdir().unwrap();
    let t3 = folder.path().join("statev2.sqlite");
    database(&t3, "t3.sql");
    let claude = Claude { home: fixture("claude"), t3: vec![t3] };
    let (sessions, turns) = read(&claude, &place(&claude, "44444444"));
    let expected = [
        (Person, "Rename the module"),
        (Program, "Check the module"),
        (Person, "ok"),
        (Program, "Text T3 made up"),
        (Program, "A task has finished"),
    ];
    assert_eq!(said(&turns), expected);
    assert_eq!(sessions[0].title.as_deref(), Some("Modules"));
    assert_eq!(sessions[0].folder.as_deref(), Some(Path::new("/work/app")), "the worktree is gone");
}

#[test]
fn a_prompt_t3_lists_is_the_whole_text_and_never_a_part_of_it() {
    let folder = tempdir().unwrap();
    let t3 = folder.path().join("statev2.sqlite");
    database(&t3, "t3.sql");
    let wrapped = "<t3_code_instructions>\nmode: ok\n</t3_code_instructions>\n\n<user_request>\nCheck the module\n\
                   </user_request><runtime_info>\n\nok</runtime_info>";
    let prompts = [
        "Close the book",
        wrapped,
        "[T3 Code: the agent in T3 thread \"x\" sent this message, not the user.]\n\nok",
        "Said before it moved",
        "Read what was \"Said before it moved\" again",
        "From nobody",
    ];
    let records = claude_prompts("/work/app", &prompts.map(|text| json!(text)));
    let place = log(folder.path(), "projects/a/44444444-4444-4444-8444-444444444444.jsonl", &records);
    let claude = Claude { home: folder.path().into(), t3: vec![t3] };
    let expected = [
        (Program, "Close the book"),
        (Program, "Check the module"),
        (Program, "ok"),
        (Person, "Said before it moved"),
        (Program, "Read what was \"Said before it moved\" again"),
        (Program, "From nobody"),
    ];
    assert_eq!(said(&read(&claude, &place).1), expected);
}

#[test]
fn a_prompt_waits_until_t3_can_be_asked_who_sent_it() {
    let folder = tempdir().unwrap();
    let t3 = folder.path().join("statev2.sqlite");
    database(&t3, "t3.sql");
    let claude = Claude { home: fixture("claude"), t3: vec![t3.clone()] };
    let place = place(&claude, "44444444");
    let writer = rusqlite::Connection::open(&t3).unwrap();
    writer.execute_batch("BEGIN EXCLUSIVE").unwrap();
    assert!(claude.read(&place, "").is_err());
    writer.execute_batch("COMMIT").unwrap();
    assert_eq!(claude.read(&place, "").unwrap().turns.len(), 5);
}

#[test]
fn a_database_is_read_only_when_it_is_whole_and_nothing_is_left_beside_it() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("opencode.db");
    database(&path, "opencode/v2.sql");
    let opencode = OpenCode { database: path.clone(), t3: vec![] };
    let files = || {
        let names = fs::read_dir(folder.path()).unwrap().map(|entry| entry.unwrap().file_name().into_string().unwrap());
        names.filter(|name| name != "opencode.db").collect::<Vec<_>>()
    };

    // A change that is still open and has already reached the file, because it did not fit in memory.
    let writer = rusqlite::Connection::open(&path).unwrap();
    let change = "PRAGMA cache_size = 1; PRAGMA cache_spill = 1; BEGIN;
                  UPDATE session_message SET data = json_set(data, '$.text', printf('%.9000c', 'x'));";
    writer.execute_batch(change).unwrap();
    assert!(opencode.read(&path, "").is_err());
    writer.execute_batch("ROLLBACK").unwrap();
    let (_, whole) = read(&opencode, &path);
    assert!(whole.iter().any(|turn| turn.text == "Fix the slug"));
    assert_eq!(files(), [""; 0]);

    writer.pragma_update(None, "journal_mode", "WAL").unwrap();
    writer.execute(DONE, []).unwrap();
    assert_eq!(read(&opencode, &path).1.len(), whole.len() + 1, "while its program runs");
    let wal = fs::read(folder.path().join("opencode.db-wal")).unwrap();
    drop(writer);
    assert_eq!(files(), [""; 0]);
    assert_eq!(read(&opencode, &path).1.len(), whole.len() + 1, "after its program ended");
    assert_eq!(files(), [""; 0]);

    fs::write(folder.path().join("opencode.db-wal"), wal).unwrap();
    assert!(opencode.read(&path, "").is_err(), "its program stopped in the middle");
    assert_eq!(files(), ["opencode.db-wal"]);
}

#[test]
fn codex_tells_what_a_person_typed_from_everything_else() {
    let codex = codex(fixture("codex"));
    let (sessions, turns) = read(&codex, &place(&codex, "55555555"));
    let expected = [(Person, "Look at this"), (Agent, "Looking."), (Agent, "It is a cat."), (Program, "Review it")];
    assert_eq!(said(&turns), expected);
    assert_eq!(sessions[0].title.as_deref(), Some("A cat"));
    assert_eq!(sessions[0].folder.as_deref(), Some(Path::new("/work/app")));

    let of = |part| read(&codex, &place(&codex, part)).1;
    assert_eq!(said(&of("66666666")), [(Person, "An old question"), (Agent, "An old answer")]);
    assert_eq!(said(&of("-fork.")), [(Person, "Only in the fork")]);
    assert_eq!(said(&of("-sub.")), [(Program, "Search the docs"), (Agent, "Found it")]);
    assert_eq!(said(&of("-exec.")), [(Program, "Run by a script")]);
}

#[test]
fn a_codex_message_without_an_id_is_known_by_what_it_says() {
    let home = tempdir().unwrap();
    copy(&fixture("codex"), home.path());
    let codex = codex(home.path().to_path_buf());
    let place = place(&codex, "66666666");
    let old = read(&codex, &place).1;
    let text = fs::read_to_string(&place).unwrap();
    fs::write(&place, format!("{{}}\n{}", text.replace("An old answer", "A new answer"))).unwrap();
    let new = read(&codex, &place).1;
    assert_eq!(new[0].id, old[0].id, "it moved");
    assert_ne!(new[1].id, old[1].id, "another message in its place");
}

#[test]
fn codex_knows_programs_and_copies_without_labels() {
    let home = tempdir().unwrap();
    let codex = codex(home.path().to_path_buf());
    let session = |name: &str, more: Value, prompts: &[(&str, &str)]| {
        let mut meta = json!({"type": "session_meta", "timestamp": "2026-03-01T10:00:00Z",
                              "payload": {"id": name, "timestamp": "2026-03-01T10:00:00Z", "cwd": "/work/app"}});
        meta["payload"].as_object_mut().unwrap().extend(more.as_object().unwrap().clone());
        let prompt = |(time, text): &(&str, &str)| {
            json!({"type": "response_item", "timestamp": format!("2026-03-01T{time}Z"),
                   "payload": {"type": "message", "role": "user", "content": [{"type": "input_text", "text": text}]}})
        };
        let records: Vec<_> = std::iter::once(meta).chain(prompts.iter().map(prompt)).collect();
        let place = log(home.path(), &format!("archived_sessions/rollout-{name}.jsonl"), &records);
        said(&read(&codex, &place).1).into_iter().map(|(who, text)| (who, text.to_string())).collect::<Vec<_>>()
    };
    let hello = [("10:00:01", "Hello")];
    assert_eq!(session("a", json!({"source": {"subagent": "review"}}), &hello), [(Program, "Hello".into())]);
    assert_eq!(session("b", json!({"source": "mcp"}), &hello), [(Program, "Hello".into())]);
    let fork = [("09:00:00", "Said in the parent"), ("10:00:01", "Said here")];
    assert_eq!(session("c", json!({"forked_from_id": "a"}), &fork), [(Person, "Said here".into())]);
    let added = [
        ("10:00:01", "<permissions instructions>all</permissions instructions>"),
        ("10:00:02", "<turn_aborted>\nstopped\n</turn_aborted>"),
        ("10:00:03", "<skills_instructions>x</skills_instructions>\nPaint it"),
    ];
    assert_eq!(session("d", json!({"source": "cli"}), &added), [(Person, "Paint it".into())]);
}

#[test]
fn a_codex_session_is_the_same_live_archived_and_compressed() {
    let home = tempdir().unwrap();
    let codex = codex(home.path().to_path_buf());
    let old = "rollout-2026-03-01T10-00-01-66666666-6666-4666-8666-666666666666.jsonl";
    let log = fs::read(fixture("codex/sessions/2026/03/01").join(old)).unwrap();
    let archive = home.path().join("archived_sessions");
    fs::create_dir(&archive).unwrap();
    let plain = archive.join(old);
    fs::write(&plain, &log).unwrap();
    let packed = archive.join(format!("{old}.zst"));
    fs::write(&packed, zstd::encode_all(&log[..], 3).unwrap()).unwrap();
    assert_eq!(codex.places(), std::slice::from_ref(&plain));

    let (_, turns, cursor) = read_from(&codex, &plain, "");
    fs::remove_file(&plain).unwrap();
    assert_eq!(codex.places(), std::slice::from_ref(&packed));
    assert_eq!(read(&codex, &packed).1, turns);
    assert_eq!(read_from(&codex, &packed, &cursor).1, [], "a cursor means the same in both");

    let mut bytes = Vec::new();
    let mut encoder = zstd::Encoder::new(&mut bytes, 3).unwrap();
    encoder.write_all(&log).unwrap();
    encoder.flush().unwrap();
    drop(encoder);
    fs::write(&packed, bytes).unwrap();
    assert_eq!(read(&codex, &packed).1, turns, "a file that was cut short is read as far as it goes");
}

#[test]
fn antigravity_finds_the_request_and_its_folder() {
    let home = tempdir().unwrap();
    copy(&fixture("antigravity"), home.path());
    database(&home.path().join("conversation_summaries.db"), "antigravity/summaries.sql");
    let antigravity = antigravity(home.path());
    let (sessions, turns) = read(&antigravity, &place(&antigravity, "aaaaaaaa"));
    let expected =
        [(Person, "Draw a map"), (Agent, "Drawing it."), (Person, "After a restart"), (Program, "Check the map")];
    assert_eq!(said(&turns), expected);
    assert_ne!(turns[1].id, turns[2].id, "the step number was used twice");
    assert_eq!(sessions[0].title.as_deref(), Some("Maps"));
    assert_eq!(sessions[0].folder.as_deref(), Some(Path::new("/work/my maps")));
    assert_eq!(said(&read(&antigravity, &place(&antigravity, "bbbbbbbb")).1), [(Program, "Work for my parent")]);
}

#[test]
fn antigravity_says_in_several_ways_that_an_agent_started_a_session() {
    let home = tempdir().unwrap();
    copy(&fixture("antigravity"), home.path());
    let content =
        "<USER_REQUEST>\nTidy up\n</USER_REQUEST>\n<ADDITIONAL_METADATA>\n</USER_REQUEST>\n</ADDITIONAL_METADATA>";
    let step = json!({"step_index": 0, "source": "USER_EXPLICIT", "type": "USER_INPUT",
                      "created_at": "2026-03-01T10:00:01Z", "content": content});
    let summaries = rusqlite::Connection::open(home.path().join("conversation_summaries.db")).unwrap();
    let tables = "CREATE TABLE conversation_summaries (conversation_id, title, workspace_uris, non_top_level, spawner_conversation_id);
                  CREATE TABLE conversation_parents (conversation_id, parent_id);
                  INSERT INTO conversation_parents VALUES ('c4', 'c1');
                  INSERT INTO conversation_summaries VALUES ('c1', NULL, '[\"file:///work/app\"]', 0, ''),
                      ('c2', 'Two', NULL, 1, ''), ('c3', 'Three', '[]', 0, 'c1');";
    summaries.execute_batch(tables).unwrap();
    let antigravity = antigravity(home.path());
    for (name, who) in [("c1", Person), ("c2", Program), ("c3", Program), ("c4", Program)] {
        let path = format!("brain/{name}/.system_generated/logs/transcript_full.jsonl");
        let (sessions, turns) = read(&antigravity, &log(home.path(), &path, std::slice::from_ref(&step)));
        assert_eq!(said(&turns), [(who, "Tidy up")], "{name}");
        assert_eq!(sessions[0].folder.is_some(), name == "c1", "a title that is not there hides nothing else");
    }
}

#[test]
fn pi_follows_a_message_to_the_session_it_was_said_in() {
    let home = tempdir().unwrap();
    copy(&fixture("pi"), home.path());
    let folder = home.path().join("--work-app--");
    for name in ["2026_two.jsonl", "2026_three.jsonl"] {
        let log = fs::read_to_string(folder.join(name)).unwrap();
        let full = format!(r#""parentSession":"{}/"#, folder.display().to_string().replace('\\', "/"));
        fs::write(folder.join(name), log.replace(r#""parentSession":""#, &full)).unwrap();
    }
    let pi = Pi { sessions: home.path().to_path_buf(), t3: vec![] };
    let (sessions, turns) = read(&pi, &place(&pi, "one"));
    assert_eq!(said(&turns), [(Person, "Hello Pi"), (Agent, "Hello."), (Program, "Go on")]);
    assert_eq!(sessions[0].title.as_deref(), Some("Greeting"));

    let expected = [("one", "e2"), ("one", "e3"), ("two", "g1"), ("three", "h1")];
    assert_eq!(ids(&read(&pi, &place(&pi, "three")).1), expected);
    fs::remove_file(folder.join("2026_one.jsonl")).unwrap();
    let (sessions, turns) = read(&pi, &place(&pi, "three"));
    assert_eq!(ids(&turns), expected, "also when the first session was deleted");
    let known: Vec<_> = sessions.iter().map(|about| about.session.as_str()).collect();
    assert_eq!(known, ["one", "two", "three"]);
}

#[test]
fn pi_reads_only_its_own_files_and_never_in_a_circle() {
    let home = tempdir().unwrap();
    let sessions = home.path().join("sessions");
    let session = |path: &str, id: &str, parent: &Path| {
        let header = json!({"type": "session", "id": id, "timestamp": "2026-03-01T10:00:05Z", "parentSession": parent});
        let message = json!({"type": "message", "id": "e1", "timestamp": "2026-03-01T10:00:01Z",
                             "message": {"role": "user", "content": "Hello"}});
        log(home.path(), path, &[header, message])
    };
    let outside = session("elsewhere/2026_file.jsonl", "secret", Path::new(""));
    let one = session("sessions/a/2026_one.jsonl", "one", &outside);
    let pi = Pi { sessions: sessions.clone(), t3: vec![] };
    assert_eq!(ids(&read(&pi, &one).1), [("file", "e1")], "only its name is used");

    let two = session("sessions/a/2026_two.jsonl", "two", &sessions.join("a/2026_three.jsonl"));
    session("sessions/a/2026_three.jsonl", "three", &two);
    assert_eq!(ids(&read(&pi, &two).1), [("three", "e1")]);
}

#[test]
fn pi_keeps_a_title_when_a_later_entry_has_none() {
    let home = tempdir().unwrap();
    let place = log(
        home.path(),
        "a/2026_one.jsonl",
        &[
            json!({"type": "session", "id": "one", "timestamp": "2026-03-01T10:00:00Z"}),
            json!({"type": "session_info", "name": "Lamps"}),
            json!({"type": "session_info"}),
        ],
    );
    let pi = Pi { sessions: home.path().into(), t3: vec![] };
    assert_eq!(read(&pi, &place).0[0].title.as_deref(), Some("Lamps"));
}

#[test]
fn gemini_leaves_out_what_the_program_added() {
    let gemini = Gemini { home: fixture("gemini") };
    let places = gemini.places();
    assert_eq!(places.len(), 1, "subagents are not places");
    let (sessions, turns) = read(&gemini, &places[0]);
    let expected = [(Person, "Explain @a.rs"), (Agent, "It parses."), (Person, "From an older version")];
    assert_eq!(said(&turns), expected);
    assert_eq!(sessions[0].title.as_deref(), Some("Parsing"));
    assert_eq!(sessions[0].folder.as_deref(), Some(Path::new("/work/app")));
}

#[test]
fn gemini_tells_paths_from_commands_and_prompts_from_context() {
    let home = tempdir().unwrap();
    let prompt = |id: &str, parts: &[&str]| {
        let parts: Vec<_> = parts.iter().map(|text| json!({"text": text})).collect();
        json!({"id": id, "timestamp": "2026-03-01T10:00:01Z", "type": "user", "content": parts})
    };
    let place = log(
        home.path(),
        "tmp/app/chats/session-1.jsonl",
        &[
            json!({"sessionId": "g", "summary": "First", "directories": ["/work/app"], "startTime": "2026-03-01T10:00:00Z"}),
            prompt("a", &["/etc/hosts has a line too many"]),
            prompt("b", &["/chat save x"]),
            prompt("c", &["<session_context>x</session_context>", "Tidy the router"]),
            prompt("d", &["Run it", "<hook_context>x</hook_context>"]),
        ],
    );
    fs::write(home.path().join("tmp/app/.project_root"), "\n").unwrap();
    let gemini = Gemini { home: home.path().into() };
    let (sessions, turns, cursor) = read_from(&gemini, &place, "");
    let expected = ["/etc/hosts has a line too many", "Tidy the router", "Run it"];
    assert_eq!(said(&turns), expected.map(|text| (Person, text)));
    assert_eq!(sessions[0].folder.as_deref(), Some(Path::new("/work/app")));
    assert_eq!(sessions[0].title.as_deref(), Some("First"));

    add(&place, &format!("{}\n", prompt("e", &["More"])));
    assert_eq!(read_from(&gemini, &place, &cursor).0[0].title, None, "the first title may be out of date");
}

#[test]
fn opencode_2_waits_for_an_answer_and_follows_forks() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("opencode.db");
    database(&path, "opencode/v2.sql");
    let opencode = OpenCode { database: path.clone(), t3: vec![] };
    let (sessions, mut turns, cursor) = read_from(&opencode, &path, "");
    turns.sort_by(|a, b| (&a.session, a.seq, a.copied).cmp(&(&b.session, b.seq, b.copied)));
    turns.dedup_by(|copy, original| (&copy.session, &copy.id) == (&original.session, &original.id));
    let expected = [
        (Person, "Fix the slug"),
        (Agent, "Fixed."),
        (Agent, "Part one,\npart two"),
        (Person, "Only in the fork"),
        (Program, "Work for my parent"),
    ];
    assert_eq!(said(&turns), expected, "copies in forks are the same message as the original");
    assert_eq!(sessions.len(), 4);

    rusqlite::Connection::open(&path).unwrap().execute(DONE, []).unwrap();
    let (_, turns, _) = read_from(&opencode, &path, &cursor);
    // What is recent is always read again, so there is more than the answer.
    assert!(said(&turns).contains(&(Agent, "Half an answer no more")));
}

#[test]
fn opencode_finds_what_is_late_and_what_was_put_back() {
    const HOUR: i64 = 60 * 60 * 1000;
    let folder = tempdir().unwrap();
    let path = folder.path().join("opencode.db");
    let opencode = OpenCode { database: path.clone(), t3: vec![] };
    let new = |cursor: &str| {
        let (_, turns, cursor) = read_from(&opencode, &path, cursor);
        (turns.into_iter().map(|turn| turn.text).collect::<Vec<_>>(), cursor)
    };
    let change = |sql: &str| rusqlite::Connection::open(&path).unwrap().execute_batch(sql).unwrap();
    let message = |id: &str, time: i64, data: &str| {
        format!("INSERT INTO message VALUES ('{id}', 's1', {time}, {time}, '{data}');")
    };
    database(&path, "opencode/v1.sql");
    change(&message("m5", HOUR, r#"{"role": "user"}"#));
    let (texts, cursor) = new("");
    assert_eq!(texts, ["Fix the slug", "Fixed.", "Work for my parent"]);
    assert_eq!(new(&cursor).0, [""; 0], "nothing changed");

    change(r#"INSERT INTO part VALUES ('p9', 'm5', 's1', '{"type": "text", "text": "Written after its message"}')"#);
    assert_eq!(new(&cursor).0, ["Written after its message"]);
    change("UPDATE message SET time_updated = 150, data = json_set(data, '$.time.completed', 3) WHERE id = 'm3'");
    assert!(new(&cursor).0.contains(&"Half an ans".to_string()), "finished long before the newest");

    fs::remove_file(&path).unwrap();
    database(&path, "opencode/v2.sql");
    let (texts, _) = new(&cursor);
    assert!(texts.contains(&"Part one,\npart two".to_string()), "another database in its place: {texts:?}");
}

#[test]
fn opencode_reads_parts_beside_empty_content_and_survives_a_fork_of_itself() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("opencode.db");
    database(&path, "opencode/v2.sql");
    let change = r#"UPDATE session_message SET data = json_set(data, '$.content', json('[]')) WHERE id = 'msg_e';
                    UPDATE session_v2 SET fork_session_id = 's2' WHERE id = 's2'"#;
    rusqlite::Connection::open(&path).unwrap().execute_batch(change).unwrap();
    let (_, turns) = read(&OpenCode { database: path.clone(), t3: vec![] }, &path);
    assert!(said(&turns).contains(&(Agent, "Part one,\npart two")));
    assert!(ids(&turns).contains(&("s2", "msg_x_1")));
}

#[test]
fn white_space_in_a_log_makes_no_difference() {
    let home = tempdir().unwrap();
    let sources: [Box<dyn Source>; 2] =
        [Box::new(claude(home.path().join("claude"))), Box::new(codex(home.path().join("codex")))];
    for (source, name) in sources.iter().zip(["claude", "codex"]) {
        copy(&fixture(name), &home.path().join(name));
        for place in source.places() {
            let turns = read(&**source, &place).1;
            let spaced = fs::read_to_string(&place).unwrap().replace("\":", "\" : ").replace("\n{", "\n { ");
            fs::write(&place, spaced).unwrap();
            let same: Vec<_> = read(&**source, &place).1.into_iter().map(|turn| (turn.id, turn.text)).collect();
            assert_eq!(same, turns.into_iter().map(|turn| (turn.id, turn.text)).collect::<Vec<_>>());
        }
    }
}

#[test]
fn opencode_1_is_read_too() {
    let folder = tempdir().unwrap();
    let path = folder.path().join("opencode.db");
    database(&path, "opencode/v1.sql");
    let (sessions, turns) = read(&OpenCode { database: path.clone(), t3: vec![] }, &path);
    assert_eq!(said(&turns), [(Person, "Fix the slug"), (Agent, "Fixed."), (Program, "Work for my parent")]);
    assert_eq!(sessions[0].title.as_deref(), Some("Slugs"));
}

/// Cuts each log at many places, in the middle of lines and letters, and reads it before and after it is complete.
#[test]
fn reading_in_two_steps_gives_the_same_as_reading_once() {
    let folder = tempdir().unwrap();
    let home = |name: &str| -> PathBuf {
        copy(&fixture(name), &folder.path().join(name));
        folder.path().join(name)
    };
    let sources: [Box<dyn Source>; 5] = [
        Box::new(claude(home("claude"))),
        Box::new(codex(home("codex"))),
        Box::new(antigravity(&home("antigravity"))),
        Box::new(Pi { sessions: home("pi"), t3: vec![] }),
        Box::new(Gemini { home: home("gemini") }),
    ];
    for source in sources {
        for place in source.places() {
            let log = fs::read(&place).unwrap();
            let (sessions, turns) = read(&*source, &place);
            for cut in (0..log.len()).step_by(61) {
                fs::write(&place, &log[..cut]).unwrap();
                let (_, mut first, cursor) = read_from(&*source, &place, "");
                fs::write(&place, &log).unwrap();
                let (last, second, end) = read_from(&*source, &place, &cursor);
                first.extend(second);
                assert_eq!(first, turns, "{} cut at {cut}", place.display());
                if let (Some(about), Some(once)) = (last.last(), sessions.last()) {
                    assert_eq!((&about.folder, about.started), (&once.folder, once.started));
                }
                assert_eq!(read_from(&*source, &place, &end).1, []);
            }
        }
    }
}

#[test]
fn a_log_that_shrank_or_was_replaced_is_read_from_the_start() {
    let home = tempdir().unwrap();
    copy(&fixture("claude"), home.path());
    let claude = claude(home.path().to_path_buf());
    let place = place(&claude, "11111111");
    let log = fs::read_to_string(&place).unwrap();
    let (_, turns, cursor) = read_from(&claude, &place, "");

    let half = log.lines().take(5).map(|line| format!("{line}\n")).collect::<String>();
    fs::write(&place, half).unwrap();
    assert_eq!(read_from(&claude, &place, &cursor).1, turns[..2]);

    fs::write(&place, log.replace("Use tabs in this project", "Use tabs in every single project")).unwrap();
    let (_, again, _) = read_from(&claude, &place, &cursor);
    assert_eq!((again.len(), again[0].text.as_str()), (turns.len(), "Use tabs in every single project"));

    fs::write(&place, log.replace("Use tabs", "Use dots") + "{}\n").unwrap();
    let (_, again, _) = read_from(&claude, &place, &cursor);
    assert_eq!((again.len(), again[0].text.as_str()), (turns.len(), "Use dots in this project"), "of the same length");
}

#[test]
fn a_cursor_holds_nothing_that_was_said() {
    let home = tempdir().unwrap();
    let place = log(home.path(), "projects/a/one.jsonl", &claude_prompts("/work/app", &[json!("saffron")]));
    let (_, turns, cursor) = read_from(&claude(home.path().into()), &place, "");
    let hex: String = "saffron".bytes().map(|byte| format!("{byte:02x}")).collect();
    assert_eq!(turns.len(), 1);
    assert!(!cursor.contains("saffron") && !cursor.contains(&hex), "{cursor}");
}

#[test]
fn a_long_log_comes_in_batches() {
    let home = tempdir().unwrap();
    let folder: TempDir = tempfile::tempdir_in(home.path()).unwrap();
    let place = folder.path().join("2026_long.jsonl");
    let mut log = String::from(r#"{"type":"session","id":"long","timestamp":"2026-03-01T10:00:00Z"}"#) + "\n";
    let text = "word ".repeat(200_000);
    for i in 0..12 {
        log += &format!(
            r#"{{"type":"message","id":"{i}","timestamp":"2026-03-01T10:00:{i:02}Z","message":{{"role":"user","content":"{text}"}}}}"#
        );
        log += "\n";
    }
    fs::write(&place, log).unwrap();
    let pi = Pi { sessions: home.path().to_path_buf(), t3: vec![] };
    let first = pi.read(&place, "").unwrap();
    assert!(first.more && first.turns.len() < 12);
    assert_eq!(read(&pi, &place).1.len(), 12);
}
