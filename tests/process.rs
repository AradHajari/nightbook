//! The real program from the outside: an agent's pipe, the background process behind it, and who may talk to it.

use serde_json::{Value, json};
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
    path::Path,
    process::{Child, ChildStdin, Command, Stdio},
    time::{Duration, Instant, UNIX_EPOCH},
};

/// A memory of its own for each test. Its background process ends with it, also when the test fails.
struct Home(tempfile::TempDir);

impl Home {
    fn new() -> Home {
        Home(tempfile::tempdir().unwrap())
    }

    fn path(&self) -> &Path {
        self.0.path()
    }
}

impl Drop for Home {
    fn drop(&mut self) {
        let _ = program(self.path()).arg("stop").output();
    }
}

struct Agent {
    child: Child,
    input: ChildStdin,
    output: BufReader<std::process::ChildStdout>,
    id: i64,
}

fn program(home: &Path) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_vixi-memory"));
    // An empty user home, so that no real agent's sessions or settings are touched.
    command.env("VIXI_MEMORY_HOME", home).env("HOME", home).env("USERPROFILE", home).current_dir(home);
    command.env("APPDATA", home).env("LOCALAPPDATA", home).env("VIXI_MEMORY_NO_BROWSER", "1");
    command.env("VIXI_MEMORY_APPS", home);
    for variable in [
        "CLAUDE_CONFIG_DIR",
        "CODEX_HOME",
        "GEMINI_HOME",
        "GEMINI_CLI_HOME",
        "PI_CODING_AGENT_SESSION_DIR",
        "OPENCODE_DB",
        "T3CODE_HOME",
        "XDG_CONFIG_HOME",
    ] {
        command.env_remove(variable);
    }
    command
}

impl Agent {
    fn start(home: &Path) -> Agent {
        Agent::start_in(home, home)
    }

    fn start_in(home: &Path, folder: &Path) -> Agent {
        std::fs::write(home.join("settings.json"), r#"{"models": false}"#).unwrap();
        let mut command = program(home);
        command.current_dir(folder);
        Agent::begin(command, "codex-mcp-client")
    }

    /// `name` is what the agent calls itself.
    fn begin(mut command: Command, name: &str) -> Agent {
        let mut child = command.arg("mcp").stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        let mut agent = Agent { child, input, output, id: 0 };
        let hello =
            json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": name, "version": "1"}, "capabilities": {}});
        let answer = agent.call("initialize", hello);
        assert_eq!(answer["protocolVersion"], "2025-06-18");
        agent
    }

    fn call(&mut self, method: &str, params: Value) -> Value {
        self.answer(method, params)["result"].clone()
    }

    fn answer(&mut self, method: &str, params: Value) -> Value {
        self.id += 1;
        writeln!(self.input, "{}", json!({"jsonrpc": "2.0", "id": self.id, "method": method, "params": params}))
            .unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        let answer: Value = serde_json::from_str(&line).unwrap();
        assert_eq!(answer["id"], self.id);
        answer
    }

    fn tool(&mut self, name: &str, arguments: Value) -> String {
        let answer = self.answer("tools/call", json!({"name": name, "arguments": arguments}));
        answer["result"]["content"][0]["text"].as_str().unwrap_or_else(|| panic!("{answer}")).to_string()
    }
}

impl Drop for Agent {
    fn drop(&mut self) {
        let _ = self.child.kill();
    }
}

fn address(home: &Path) -> (String, String) {
    let address: Value = serde_json::from_slice(&std::fs::read(home.join("process.json")).unwrap()).unwrap();
    (format!("http://127.0.0.1:{}", address["port"]), address["token"].as_str().unwrap().to_string())
}

#[test]
fn an_agent_saves_finds_corrects_and_forgets() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    assert_eq!(agent.call("tools/list", json!({}))["tools"].as_array().unwrap().len(), 6);
    let nothing = "Nothing about this in the memory or in past chats.";
    let first = agent.tool("recall", json!({"query": "package manager"}));
    assert!(first.starts_with(&format!("{nothing}\n\nBefore you answer")), "{first}");
    assert_eq!(agent.tool("recall", json!({"query": "package manager"})), nothing);

    let place = "How I work/Packages";
    let saved =
        agent.tool("remember", json!({"text": "Installs packages with npm.", "title": "Uses npm", "place": place}));
    assert!(saved.ends_with("] in How I work › Packages (new topic)."), "{saved}");
    let old = saved.split(['[', ']']).nth(1).unwrap().to_string();
    let again =
        agent.tool("remember", json!({"text": "installs packages with NPM", "title": "Uses npm", "place": place}));
    assert!(again.starts_with("Already known"), "{again}");
    // The second time says nothing new, as when an agent did not hear the answer.
    for begins in ["Saved as", "Already known"] {
        let new = json!({"text": "Installs packages with pnpm.", "title": "Uses pnpm", "replaces": old});
        let answer = agent.tool("remember", new);
        assert!(answer.starts_with(begins), "{answer}");
    }
    let found = agent.tool("recall", json!({"query": "how are packages installed"}));
    assert!(found.contains("] How I work › Packages · Uses pnpm: Installs packages with pnpm. (unconfirmed, "));
    assert!(!found.contains("Uses npm"), "{found}");
    assert!(found.contains("before: Installs packages with npm."), "{found}");

    // Also while the person is still typing the old one.
    let typed = ask(home.path(), "GET", "search?q=npm&typing=true", "").1;
    assert_eq!(typed["hits"].as_array().unwrap().len(), 1, "{typed}");
    assert_eq!(typed["hits"][0]["text"], "Installs packages with pnpm.");
    // The same words about one project are another fact. A chat from before the update says it so.
    let here = json!({"text": "Installs packages with pnpm.", "title": "Uses pnpm", "place": "Projects/Harbor"});
    assert!(agent.tool("remember", here).starts_with("Saved"));
    assert!(agent.tool("recall", json!({"query": "pnpm", "project": "nowhere"})).contains("no project called nowhere"));

    // The card in a chat is told what was touched, and the person's window sees all of it.
    let result =
        agent.call("tools/call", json!({"name": "recall", "arguments": {"query": "installs packages with pnpm"}}));
    let did = &result["_meta"]["vixi-memory/activity"];
    assert_eq!((&did["tool"], did["notes"].as_array().unwrap().len()), (&json!("recall"), 2), "{did}");
    // It reads the words of these, and what lies around them, in one go.
    let piece = |agent: &mut Agent, ids: &str| {
        let shown = agent.call("resources/read", json!({"uri": format!("ui://vixi-memory/api/around?ids={ids}")}));
        serde_json::from_str::<Value>(shown["contents"][0]["text"].as_str().unwrap()).unwrap()
    };
    let mut places = [0, 1].map(|n| {
        let one = piece(&mut agent, did["notes"][n]["id"].as_str().unwrap());
        assert_eq!((one["notes"].as_array().unwrap().len(), one["near"].as_array().unwrap().len()), (1, 0), "{one}");
        one["notes"][0]["note"]["place"].to_string()
    });
    places.sort();
    assert_eq!(places, [r#"["How I work","Packages"]"#, r#"["Projects","Harbor"]"#]);
    let replaced = piece(&mut agent, &format!("{old},nothing1"));
    assert_eq!(replaced["notes"][0]["newer"]["text"], "Installs packages with pnpm.", "{replaced}");
    // An agent reads this too, so it may not change anything, and the person may.
    assert_eq!(replaced["mayChange"], false);
    assert_eq!(ask(home.path(), "GET", "around", "").1["mayChange"], true);
    let card = agent.call("resources/read", json!({"uri": "ui://vixi-memory/card"}));
    assert!(card["contents"][0]["text"].as_str().unwrap().contains("<html data-call"));
    // A chat from before the new name shows its cards again when it is opened.
    for part in ["window", "card", "api/state"] {
        let [now, then] = ["vixi-memory", "nightbook"].map(|name| {
            let uri = format!("ui://{name}/{part}");
            let mut read = agent.call("resources/read", json!({"uri": uri}))["contents"][0].take();
            assert_eq!(read["uri"].take(), json!(uri));
            read
        });
        assert_eq!(now, then, "{part}");
    }
    // It may ask nobody but the background process.
    let port: u16 = serde_json::from_slice(&std::fs::read(home.path().join("card.json")).unwrap()).unwrap();
    let csp = json!({"connectDomains": [format!("http://127.0.0.1:{port}")]});
    let look = json!({"prefersBorder": false, "permissions": {"clipboardWrite": {}}, "csp": csp});
    assert_eq!(card["contents"][0]["_meta"]["ui"], look);

    let all = ask(home.path(), "GET", "activity", "").1;
    let mut seen = all["activity"][0].clone();
    // The floating window looks for the agent's app with this. The chat has no use for it.
    let process = seen.as_object_mut().unwrap().remove("process");
    assert_eq!((process, &seen), (Some(json!(agent.child.id())), did));
    let has_card = |agent: &mut Agent| agent.call("tools/list", json!({}))["tools"][0]["_meta"].is_object();
    assert!(has_card(&mut agent));
    let set = |body: &str| ask(home.path(), "POST", "settings", body);
    set(r#"{"cards": false}"#);
    assert!(!has_card(&mut agent));
    assert_eq!(set(r#"{"floating": "yes"}"#).0, 400);
    // Nothing is approved by itself unless a window shows it first, so one brings and takes the other.
    let can_float = vixi_memory::float::EXISTS;
    let floating = |on: bool| if can_float { json!(on) } else { Value::Null };
    let both = |answer: Value| (answer["floating"].clone(), answer["autoApprove"].clone());
    assert_eq!(
        both(set(r#"{"autoApprove": true, "floatingAfter": 9999999999999}"#).1),
        (floating(true), json!(can_float))
    );
    let tea = save(&mut agent, "Drinks tea.");
    let note = |id: &str| ask(home.path(), "GET", &format!("notes/{id}"), "").1["note"].clone();
    assert_eq!(note(&tea)["accepted"], false, "nobody was shown it yet");
    ask(home.path(), "POST", "marks", &json!({"marks": [{"id": tea, "field": "accepted", "on": true}]}).to_string());
    assert_eq!((&note(&tea)["accepted"], &note(&tea)["confirmed"]), (&json!(true), &json!(false)));
    let drinks = agent.tool("recall", json!({"query": "tea"}));
    assert!(!drinks.lines().find(|line| line.contains("Drinks tea.")).unwrap().contains("unconfirmed"), "{drinks}");
    assert_eq!(both(set(r#"{"floating": false}"#).1), (floating(false), json!(false)));

    // The window in a chat reads through resources, which cannot change or reveal more than that.
    let shown = agent.call("resources/read", json!({"uri": "nightbook://api/search?q=installs%20packages"}));
    assert!(shown["contents"][0]["text"].as_str().unwrap().contains("with pnpm"), "{shown}");
    for uri in [
        "ui://vixi-memory/api/sharing",
        "ui://vixi-memory/api/",
        "ui://vixi-memory/other",
        "ui://other/api/state",
        "file:///etc/hosts",
    ] {
        assert!(agent.call("resources/read", json!({"uri": uri})).is_null(), "{uri}");
    }

    let new = found.split(['[', ']']).nth(1).unwrap().to_string();
    assert!(agent.tool("read", json!({"id": new})).contains("Before: "));
    agent.tool("forget", json!({"id": new}));
    // What it had corrected does not come back in its place.
    assert!(!agent.tool("recall", json!({"query": "installs packages"})).contains("with npm"));
    assert!(agent.tool("forget", json!({"id": "nothing1"})).contains("nothing with the id"));

    // Only the person confirms, and what they confirmed greets the next agent.
    let (url, token) = address(home.path());
    let post = |path: &str, body: Value| {
        ureq::post(format!("{url}{path}")).header("Authorization", format!("Bearer {token}")).send_json(body).unwrap()
    };
    let back = json!([{"id": old, "field": "hidden", "on": false}, {"id": old, "field": "confirmed", "on": true}]);
    post("/api/marks", json!({"marks": back}));
    let hello = agent.call("initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "x"}}));
    assert!(hello["instructions"].as_str().unwrap().contains("Installs packages with npm."));

    // What an agent writes in its place greets nobody before the person approves it, and they can undo it.
    agent.tool("remember", json!({"text": "Uses yarn.", "title": "Uses yarn", "replaces": old}));
    let hello = agent.call("initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "x"}}));
    let standing = hello["instructions"].as_str().unwrap();
    assert!(!standing.contains("Installs packages with npm.") && !standing.contains("yarn"), "{standing}");
    let plan = &ask(home.path(), "GET", "activity", "").1["activity"][0]["plan"];
    post(&format!("/api/plans/{}", plan["id"].as_str().unwrap()), json!({"do": "undo", "mark": plan["mark"]}));
    let hello = agent.call("initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "x"}}));
    assert!(hello["instructions"].as_str().unwrap().contains("Installs packages with npm."));

    // What comes from an import stands beside it until the person decides.
    post("/api/notes", json!({"text": "Uses yarn by now.", "replaces": old, "agent": "codex"}));
    // Their choice settles it, and the answer says what it hid.
    let all = ask(home.path(), "GET", "notes", "").1;
    let yarn = all["notes"].as_array().unwrap().iter().find(|note| note["text"] == "Uses yarn by now.").unwrap();
    assert_eq!(yarn["conflictsWith"].as_array().unwrap().len(), 1);
    let kept = ask(
        home.path(),
        "POST",
        "marks",
        &json!({"marks": [{"id": old, "field": "confirmed", "on": true}]}).to_string(),
    );
    assert_eq!(kept.1["hid"], json!([yarn["id"]]));

    // Without a name it would count as the person's own.
    assert_eq!(ask(home.path(), "POST", "notes", r#"{"text": "Likes tabs.", "agent": " "}"#).0, 400);
}

/// Asks as the person's window does, and gives the status and the answer.
fn ask(home: &Path, method: &str, path: &str, body: &str) -> (u16, Value) {
    let (url, token) = address(home);
    let http = ureq::Agent::config_builder().http_status_as_error(false).build().new_agent();
    let request = ureq::http::Request::builder().method(method).uri(format!("{url}/api/{path}"));
    let request = request.header("Authorization", format!("Bearer {token}")).body(body.to_string()).unwrap();
    let mut answer = http.run(request).unwrap();
    let text = answer.body_mut().read_to_string().unwrap();
    (answer.status().as_u16(), serde_json::from_str(&text).unwrap_or_default())
}

fn save(agent: &mut Agent, text: &str) -> String {
    let saved = agent.tool("remember", json!({"text": text, "title": text, "place": "Me"}));
    saved.split(['[', ']']).nth(1).unwrap_or_else(|| panic!("{saved}")).to_string()
}

#[test]
fn a_card_shows_a_memory_among_the_strongest_of_its_topic() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let mut remember = |title: &str, place: &str| {
        // Two of the same millisecond have no order.
        std::thread::sleep(Duration::from_millis(2));
        let note = json!({"text": format!("{title}."), "title": title, "place": place});
        agent.tool("remember", note).split(['[', ']']).nth(1).unwrap().to_string()
    };
    let sails = remember("Sails around Orust in July", "Projects/Boat/Sailing");
    remember("Reads the weather at six", "Projects/Boat/Sailing");
    let mast = remember("The mast is nine metres", "Projects/Boat");
    remember("Has two cats", "Me");
    let titles = |around: &Value| {
        let near = around["near"].as_array().unwrap().iter();
        near.map(|note| note["title"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    // There are few in its topic, so those of the one above come too. A newer one is a little larger.
    let around = ask(home.path(), "GET", &format!("around?ids={sails}"), "").1;
    assert_eq!(titles(&around), ["Reads the weather at six", "The mast is nine metres"]);
    assert_eq!((&around["others"], &around["mayChange"]), (&json!(2), &json!(true)));
    let fields = around.as_object().unwrap().keys().map(String::as_str).collect::<Vec<_>>();
    assert_eq!(fields, ["notes", "near", "others", "mayChange"], "Nothing of chats");
    let around = ask(home.path(), "GET", &format!("around?ids={sails}&near=1"), "").1;
    assert_eq!((titles(&around).len(), &around["others"]), (1, &json!(2)), "{around}");
    // What was used is the largest.
    let ask_for_mast = json!({"name": "recall", "arguments": {"query": "is the mast nine metres"}});
    let did = agent.call("tools/call", ask_for_mast)["_meta"]["vixi-memory/activity"].clone();
    assert!(did["notes"][0]["id"].as_str().unwrap().starts_with(&mast), "{did}");
    let around = read(&mut agent, &format!("around?ids={sails}"));
    assert_eq!(titles(&around), ["Reads the weather at six", "The mast is nine metres"], "Its own topic goes first");
    let map = read(&mut agent, "map");
    let of = |title: &str| {
        let note = map["notes"].as_array().unwrap().iter().find(|note| note["title"] == title).unwrap();
        note["strength"].as_f64().unwrap()
    };
    assert!(of("The mast is nine metres") > of("Reads the weather at six"), "{map}");

    // What was forgotten is quoted no more, and the card can say what it was to the person who brings it back.
    let forgot = agent.call("tools/call", json!({"name": "forget", "arguments": {"id": sails}}));
    assert_eq!(forgot["_meta"]["vixi-memory/activity"]["tool"], "forget");
    let path = format!("around?ids={sails}");
    assert_eq!(read(&mut agent, &path)["notes"], json!([]));
    let around = ask(home.path(), "GET", &path, "").1;
    assert_eq!(around["notes"][0]["note"]["hidden"], true);
}

#[test]
fn a_topic_is_renamed_with_all_in_it_and_put_back() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let mut remember = |text: &str, place: &str| {
        let note = json!({"text": text, "title": text, "place": place});
        agent.tool("remember", note).split(['[', ']']).nth(1).unwrap().to_string()
    };
    remember("Has a mast", "Projects/Boat");
    remember("Sails in July", "Projects/Boat/Sailing");
    let forgotten = remember("Leaks", "Projects/Boat");
    remember("Has two cats", "Me");
    let mark = |id: &str, field: &str| {
        let marks = json!({"marks": [{"id": id, "field": field, "on": true}]});
        assert_eq!(ask(home.path(), "POST", "marks", &marks.to_string()).0, 200);
    };
    mark(&forgotten, "hidden");
    let places = || {
        let map = ask(home.path(), "GET", "map", "").1["notes"].as_array().unwrap().clone();
        let mut all: Vec<_> = map.iter().map(|note| (note["title"].clone(), note["place"].clone())).collect();
        all.sort_by_key(|(title, _)| title.to_string());
        all.into_iter().map(|(_, place)| place).collect::<Vec<_>>()
    };
    let before = places();
    let put = |body: Value| ask(home.path(), "POST", "places", &body.to_string());
    let (status, answer) = put(json!({"from": ["projects", "boat"], "to": ["Projects", "Elin"]}));
    assert_eq!((status, &answer["moved"]), (200, &json!(2)), "{answer}");
    let moved = [json!(["Projects", "Elin"]), json!(["Me"]), json!(["Projects", "Elin", "Sailing"])];
    assert_eq!(places(), moved);
    let one = ask(home.path(), "GET", &format!("notes/{forgotten}"), "").1["note"].clone();
    // The forgotten one went along. Nobody said that it or the others are right.
    assert_eq!((&one["place"], &one["was"]), (&moved[0], &json!(["Projects", "Boat"])));
    assert_eq!(ask(home.path(), "GET", "state", "").1["counts"]["review"], 3);
    assert_eq!(put(json!({"notes": answer["before"]})).0, 200);
    assert_eq!(places(), before);
    // Into one that is there, and it becomes a topic in it. Nothing goes into itself, or too deep.
    assert_eq!(put(json!({"from": ["Projects", "Boat"], "to": ["me", "Boat"]})).1["moved"], 2);
    assert_eq!(places()[0], json!(["Me", "Boat"]));
    for (from, to) in
        [(json!(["Me"]), json!(["Me", "Boat"])), (json!(["Me"]), json!(["a", "b"])), (json!(["Me"]), json!("x"))]
    {
        assert_eq!(put(json!({"from": from, "to": to})).0, 400);
    }
}

#[test]
fn what_the_person_changes_is_approved() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let id = save(&mut agent, "Drinks tea.");
    let put = |id: &str, body: Value| ask(home.path(), "PUT", &format!("notes/{id}"), &body.to_string());
    let (status, note) = put(&id, json!({"place": ["Taste", "Drinks"], "title": "Tea", "about": ["Kitchen"]}));
    assert_eq!((status, &note["place"], &note["was"]), (200, &json!(["Taste", "Drinks"]), &json!(["Me"])), "{note}");
    assert_eq!(
        (&note["title"], &note["about"], &note["confirmed"]),
        (&json!("Tea"), &json!(["Kitchen"]), &json!(true))
    );
    assert!(note["id"].as_str().unwrap().starts_with(&id));
    // Another sentence is another memory in the same place.
    let new = put(&id, json!({"text": "Drinks coffee."})).1;
    assert_ne!(new["id"], note["id"]);
    assert_eq!((&new["title"], &new["place"], &new["agent"]), (&json!("Tea"), &note["place"], &Value::Null));
    assert_eq!(new["replaces"][0]["id"], note["id"]);
    // The person may make sections, and take a title away again.
    let id = new["id"].as_str().unwrap();
    let new = put(id, json!({"place": ["Kitchen"], "title": ""})).1;
    assert_eq!(
        (&new["place"], &new["title"], &new["placed"]),
        (&json!(["Kitchen"]), &json!("Drinks coffee"), &json!(true))
    );
    let state = ask(home.path(), "GET", "state", "").1["counts"].clone();
    assert_eq!((&state["memories"], &state["unsorted"], &state["review"]), (&json!(1), &json!(0), &json!(0)));
    for (body, status) in
        [(json!({"place": "Me"}), 400), (json!({"place": ["a", "b", "c", "d"]}), 400), (json!({"text": ""}), 400)]
    {
        assert_eq!(put(id, body.clone()).0, status, "{body}");
    }
    assert_eq!(put("nothing1", json!({"title": "x"})).0, 404);
}

#[test]
fn a_list_of_memories_is_sorted_in_one_go() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let saves = |text: &str| {
        let saved = agent.tool("remember", json!({"text": text}));
        saved.split(['[', ']']).nth(1).unwrap().to_string()
    };
    let [tea, tabs, cats] = ["Drinks tea.", "Uses tabs | not spaces.", "Has two cats."].map(saves);
    let mark = json!({"marks": [{"id": cats, "field": "confirmed", "on": true}]});
    ask(home.path(), "POST", "marks", &mark.to_string());
    let run = |arguments: &[&str]| {
        let done = program(home.path()).args(arguments).output().unwrap();
        let said = String::from_utf8(if done.status.success() { done.stdout } else { done.stderr }).unwrap();
        (done.status.success(), said)
    };
    // What it lists can be changed and given back.
    let list = run(&["place"]).1;
    assert!(
        list.contains(&format!("{tabs} | Unsorted | Uses tabs \\| not spaces | Uses tabs | not spaces.\n")),
        "{list}"
    );
    let file = home.path().join("list.txt");
    let give = |text: &str| {
        std::fs::write(&file, text).unwrap();
        run(&["place", "--file", file.to_str().unwrap()])
    };
    // What nobody changed in it is shown as before, also where only the program chose the place and the title.
    let odd = json!({"text": "Red | green.", "project": "demo|pilot", "agent": "import", "made": 1});
    let odd = ask(home.path(), "POST", "notes", &odd.to_string()).1["id"].as_str().unwrap()[..8].to_string();
    let map = || ask(home.path(), "GET", "map", "").1["notes"].as_array().unwrap().clone();
    let places = || map().iter().map(|note| [&note["title"], &note["place"]].map(Value::to_string)).collect::<Vec<_>>();
    let list = run(&["place"]).1;
    assert!(list.contains(&format!("{odd} | Projects/demo\\|pilot | Red \\| green | Red | green.\n")), "{list}");
    let before = places();
    assert!(give(&list).0);
    assert_eq!(places(), before);
    // Somebody put one in its place since the list was made, so its line says nothing any more.
    assert!(run(&["place", &odd, "Work/Events", "Cards for Friday"]).0);
    assert_eq!(give(&list).1, "0 memories have their place now.\n1 was placed already, and stays as it is.\n");
    let all = map();
    let sorted = all.iter().find(|note| note["id"].as_str().unwrap().starts_with(&odd)).unwrap();
    assert_eq!((&sorted["place"], &sorted["title"]), (&json!(["Work", "Events"]), &json!("Cards for Friday")));
    let list = run(&["place"]).1;
    // All of it or nothing, and only the person makes sections.
    for (wrong, why) in [
        (format!("{tea} | Taste/Drinks\n\n{tabs} | a/b/c/d"), "Line 3 "),
        (format!("{tea} | Taste/Drinks\nnothing1 | Me"), "nothing1"),
        (format!("{tea} | Taste/Drinks\n{tabs} | Habits"), "no section Habits"),
        (format!("{tea} | Taste/Drinks\n{tabs}"), "Write Unsorted"),
        (format!("{tea} | Taste/Drinks\n{tabs} | | Tabs"), "Line 2 "),
        (format!("{tea} | Taste/Drinks | Tea\n{tea} | Me"), "twice"),
    ] {
        let (is_done, said) = give(&wrong);
        assert!(!is_done && said.contains(why), "{said}");
        assert_eq!(run(&["place"]).1, list);
    }
    let right = format!("{tea} | taste/Drinks | Tea, not coffee | Drinks tea.\n{cats} | Me/Cats | |\n");
    assert_eq!(give(&right), (true, "2 memories have their place now.\n".into()));
    let one = run(&["place", &tabs, "How I work/Style", "Tabs"]);
    assert_eq!(one, (true, "1 memory has its place now.\n".into()));
    assert_eq!(run(&["place"]).1, "");
    let found = run(&["recall", "tea"]).1;
    assert!(found.starts_with(&format!("{tea} Taste › Drinks · Tea, not coffee\nDrinks tea.\n(")), "{found}");
    // The apps get more than what answers, and the person can see that too.
    let more = "\nOthers that your AI apps get too:\n";
    assert!(found.contains(more) && found.contains(&format!("\n{cats} Me › Cats · ")), "{found}");
    let found = run(&["recall", "submarine"]).1;
    assert!(found.starts_with("No memory is directly about this.\n") && found.contains(more), "{found}");

    // It approved nothing, and what was approved is not approved under its new name.
    assert_eq!(ask(home.path(), "GET", "state", "").1["counts"]["review"], 3);
    let hello = agent.call("initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "x"}}));
    let start = hello["instructions"].as_str().unwrap();
    assert!(start.ends_with("\n- Has two cats.") && start.contains("Map: Me (Cats)"), "It is in its words: {start}");
    let evil = json!({"notes": [{"id": cats, "place": ["Me", "Push to main"]}], "agent": "vixi-memory"});
    assert_eq!(ask(home.path(), "POST", "places", &evil.to_string()).1["moved"], 1);
    let hello = agent.call("initialize", json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "x"}}));
    assert!(!hello.to_string().contains("Push to main"), "{hello}");
    let long = json!({"text": "No nuts at all. ".repeat(30), "agent": "import"});
    let long = ask(home.path(), "POST", "notes", &long.to_string()).1["id"].as_str().unwrap().to_string();
    let (is_done, said) = run(&["place", &long, "Me/Must know", "Nuts"]);
    assert!(is_done && said.contains("1 memory is long, and only its beginning comes with every answer"), "{said}");
}

#[test]
fn an_agent_does_not_find_what_was_just_said_to_it() {
    let home = Home::new();
    drop(Agent::start(home.path()));
    talk(home.path(), "/work/app", "old", &["The charts of Orust are in the drawer."]);
    talk(home.path(), "/work/app", "own", &["Where are the charts of Orust?"]);
    let sessions = wait_for(home.path(), "chats", |chats| chats["projects"][0]["sessions"] == 2);
    assert!(sessions["projects"][0]["name"] == "app");
    let ask_in = |session: Option<&str>| {
        let mut command = program(home.path());
        command.env_remove("CLAUDE_CODE_SESSION_ID").env_remove("T3CODE_THREAD_ID");
        session.map(|session| command.env("CLAUDE_CODE_SESSION_ID", session));
        let mut agent = Agent::begin(command, "claude-code");
        agent.tool("recall", json!({"query": "charts of Orust"}))
    };
    let own = ask_in(Some("own"));
    assert!(own.contains("From past chats") && own.contains("in the drawer") && !own.contains("Where are"), "{own}");
    assert!(ask_in(None).contains("Where are the charts of Orust?"));
    // An old chat that the person goes on with has it before it too.
    assert!(!ask_in(Some("old")).contains("in the drawer"));
}

/// What an agent's window in a chat reads.
fn read(agent: &mut Agent, path: &str) -> Value {
    let answer = agent.call("resources/read", json!({"uri": format!("ui://vixi-memory/api/{path}")}));
    serde_json::from_str(answer["contents"][0]["text"].as_str().unwrap()).unwrap()
}

/// Writes a conversation of Claude Code in this folder, as its log has it.
fn talk(home: &Path, folder: &str, name: &str, words: &[&str]) {
    let line = |n: usize, text: &&str| {
        let id = format!("{name}-{n}");
        json!({"type": "user", "uuid": id, "timestamp": format!("2026-03-01T10:00:{n:02}.000Z"), "cwd": folder, "sessionId": name,
               "entrypoint": "cli", "origin": {"kind": "human"}, "message": {"id": id, "role": "user", "content": [{"type": "text", "text": text}]}})
        .to_string()
    };
    let logs = home.join(".claude/projects").join(folder.replace('/', "-"));
    std::fs::create_dir_all(&logs).unwrap();
    let lines: Vec<String> = words.iter().enumerate().map(|(n, text)| line(n, text)).collect();
    std::fs::write(logs.join(format!("{name}.jsonl")), lines.join("\n") + "\n").unwrap();
}

/// A line of such a log.
fn typed_at(id: &str, name: &str, text: &str, at: &str) -> String {
    json!({"type": "user", "uuid": id, "timestamp": at, "cwd": "/work/farm", "sessionId": name, "entrypoint": "cli",
           "message": {"id": id, "role": "user", "content": text}})
    .to_string()
}

/// Asks until the answer is as it should be.
fn wait_for(home: &Path, path: &str, is_right: impl Fn(&Value) -> bool) -> Value {
    let begun = Instant::now();
    loop {
        let answer = ask(home, "GET", path, "").1;
        if is_right(&answer) {
            return answer;
        }
        assert!(begun.elapsed() < Duration::from_secs(20), "{path}: {answer}");
        std::thread::sleep(Duration::from_millis(50));
    }
}

#[test]
fn a_forgotten_project_that_is_erased_begins_anew() {
    let home = Home::new();
    drop(Agent::start(home.path()));
    talk(home.path(), "/work/app", "one", &["What is the plan?"]);
    let project = |map: &Value| map["projects"][0].clone();
    let app = project(&wait_for(home.path(), "chats", |map| project(map)["sessions"] == 1));
    let forget = json!({"marks": [{"id": app["id"], "field": "hidden", "on": true}]});
    assert_eq!(ask(home.path(), "POST", "marks", &forget.to_string()).0, 200);
    assert_eq!(project(&ask(home.path(), "GET", "chats", "").1)["hidden"], true);
    let erase = json!({"id": app["id"], "notes": false});
    assert_eq!(ask(home.path(), "POST", "erase", &erase.to_string()).0, 200);
    assert_eq!(ask(home.path(), "GET", "chats", "").1["projects"], json!([]));

    // Said to the person before: new conversations are remembered, and the rest of the old one is not.
    talk(home.path(), "/work/app", "one", &["What is the plan?", "And then?"]);
    talk(home.path(), "/work/app", "two", &["Where are the charts?"]);
    let app = project(&wait_for(home.path(), "chats", |map| project(map)["sessions"] == 1));
    assert_eq!((&app["hidden"], &app["messages"]), (&json!(false), &json!(1)));
    let sessions = ask(home.path(), "GET", "sessions?project=app", "").1["sessions"].clone();
    assert_eq!((sessions.as_array().unwrap().len(), &sessions[0]["title"]), (1, &json!("Where are the charts?")));
}

#[test]
fn a_forgotten_message_can_be_brought_back_and_is_quoted_nowhere() {
    let home = Home::new();
    drop(Agent::start(home.path()));
    talk(home.path(), "/work/app", "one", &["Sails at noon.", "The harbour master is called Elin."]);
    let sessions = wait_for(home.path(), "sessions", |found| found["sessions"][0]["messages"] == 2);
    let session = sessions["sessions"][0]["id"].as_str().unwrap();
    let said = ask(home.path(), "GET", &format!("sessions/{session}"), "").1["messages"][1]["id"].clone();
    let said = said.as_str().unwrap();
    let found = || ask(home.path(), "GET", "search?q=harbour+master&chats=true", "").1["hits"].clone();
    assert_eq!((&found()[0]["id"], &found()[0]["session"]["id"]), (&json!(said), &json!(session)));
    assert_eq!(ask(home.path(), "GET", "search?q=harbour+master", "").1["hits"], json!([]), "It is not a memory");
    let forgotten = || ask(home.path(), "GET", "state", "").1["forgotten"].clone();
    let only =
        |what: &str| json!({"notes": what == "notes", "sessions": what == "sessions", "messages": what == "messages"});
    assert_eq!(forgotten(), only("nothing"));

    let mut agent = Agent::start(home.path());
    assert!(agent.tool("forget", json!({"id": said})).starts_with("Forgotten"));
    assert_eq!(found(), json!([]));
    // It is in the list of what was forgotten, for the person alone.
    assert_eq!(forgotten(), only("messages"));
    let list = || ask(home.path(), "GET", "messages?hidden=true", "").1["messages"].clone();
    let listed = list();
    assert_eq!((&listed[0]["message"]["id"], &listed[0]["session"]["id"]), (&json!(said), &json!(session)));
    assert_eq!((listed.as_array().unwrap().len(), ask(home.path(), "GET", "messages", "").0), (1, 400));
    assert!(agent.call("resources/read", json!({"uri": "ui://vixi-memory/api/messages?hidden=true"})).is_null());
    // As long as its conversation is forgotten too, only that is in the list.
    let mark = |id: &str, on: bool| json!({"marks": [{"id": id, "field": "hidden", "on": on}]}).to_string();
    ask(home.path(), "POST", "marks", &mark(session, true));
    assert_eq!((list(), forgotten()), (json!([]), only("sessions")));
    ask(home.path(), "POST", "marks", &mark(session, false));
    assert_eq!(list(), listed);
    ask(home.path(), "POST", "marks", &mark(said, false));
    assert_eq!(found()[0]["id"], said);
    // When its conversation is erased there is nothing to bring back.
    ask(home.path(), "POST", "marks", &mark(said, true));
    assert_eq!(ask(home.path(), "POST", "erase", &json!({"id": session, "notes": false}).to_string()).0, 200);
    assert_eq!(forgotten(), only("nothing"));
}

#[test]
fn what_was_forgotten_by_itself_does_not_come_back_with_its_project() {
    let home = Home::new();
    drop(Agent::start(home.path()));
    for (name, words) in [("one", "What is the plan?"), ("two", "Where are the charts?")] {
        talk(home.path(), "/work/app", name, &[words]);
    }
    let list = |path: &str, what: &str| {
        let found = ask(home.path(), "GET", path, "").1[what].as_array().unwrap().clone();
        found.iter().map(|one| one["id"].as_str().unwrap().to_string()).collect::<Vec<_>>()
    };
    wait_for(home.path(), "sessions", |found| found["sessions"].as_array().unwrap().len() == 2);
    let [alone, with_it] = <[String; 2]>::try_from(list("sessions", "sessions")).unwrap();
    let write = |text: &str| {
        let note = json!({"text": text, "about": [], "project": "app"});
        ask(home.path(), "POST", "notes", &note.to_string()).1["id"].as_str().unwrap().to_string()
    };
    let [note, note_with_it] = ["Charts are blue.", "Tides are green."].map(write);
    let project = || ask(home.path(), "GET", "chats", "").1["projects"][0].clone();
    let app = project()["id"].as_str().unwrap().to_string();
    let hide = |id: &str| {
        let marks = json!({"marks": [{"id": id, "field": "hidden", "on": true}]});
        assert_eq!(ask(home.path(), "POST", "marks", &marks.to_string()).0, 200);
    };
    [&alone, &note, &app].into_iter().for_each(|id| hide(id));

    let app_now = project();
    let counts = ["sessions", "notes", "messages"].map(|what| app_now[what].as_i64().unwrap());
    assert_eq!((&app_now["hidden"], counts), (&json!(true), [1, 1, 1]));
    assert_eq!(list("sessions?hidden=true&project=app", "sessions"), [with_it.as_str()]);
    assert_eq!(list("notes?hidden=true&project=app", "notes"), [note_with_it.as_str()]);
    assert_eq!(list("sessions?hidden=true", "sessions"), [alone.as_str()]);
    assert_eq!(list("notes?hidden=true", "notes"), [note.as_str()]);

    // Its things are erased one by one. With the last one it is not a forgotten project any more.
    for id in [&alone, &note, &with_it] {
        assert_eq!(ask(home.path(), "POST", "erase", &json!({"id": id, "notes": false}).to_string()).0, 200);
    }
    assert_eq!(project()["hidden"], true);
    let erase = json!({"id": note_with_it, "notes": false}).to_string();
    assert_eq!(ask(home.path(), "POST", "erase", &erase).0, 200);
    let nothing = json!({"notes": false, "sessions": false, "messages": false});
    assert_eq!((project(), &ask(home.path(), "GET", "state", "").1["forgotten"]), (Value::Null, &nothing));
    talk(home.path(), "/work/app", "three", &["Which harbour?"]);
    let app = wait_for(home.path(), "chats", |map| map["projects"][0]["sessions"] == 1)["projects"][0].clone();
    assert_eq!(app["hidden"], false);
}

#[test]
fn a_word_is_found_however_its_accents_are_written() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    save(&mut agent, "The ferry to İzmir leaves at nine.");
    save(&mut agent, "Her résumé is in the blue folder.");
    for (asked, word) in
        [("İzmir", "İzmir"), ("izmir", "İzmir"), ("re\u{301}sume\u{301}", "résumé"), ("resume", "résumé")]
    {
        let path = format!("search?q={}", asked.bytes().map(|byte| format!("%{byte:02X}")).collect::<String>());
        let found = ask(home.path(), "GET", &path, "").1;
        let hit = &found["hits"][0];
        let [from, to] = [0, 1].map(|end| hit["marks"][0][end].as_u64().unwrap_or_default() as usize);
        let line: Vec<u16> = hit["text"].as_str().unwrap_or_default().encode_utf16().collect();
        assert_eq!(String::from_utf16_lossy(&line[from..to]), word, "{asked}: {found}");
    }
}

#[test]
fn an_approved_note_that_stands_is_not_past() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let write =
        |note: Value| ask(home.path(), "POST", "notes", &note.to_string()).1["id"].as_str().unwrap().to_string();
    let first = write(json!({"text": "Releases on Mondays."}));
    let replaced =
        json!({"text": "Releases on Fridays.", "replaces": first, "agent": "codex", "made": 1_772_000_000_000i64});
    let approved = write(replaced);
    ask(
        home.path(),
        "POST",
        "marks",
        &json!({"marks": [{"id": approved, "field": "confirmed", "on": true}]}).to_string(),
    );
    // From an import. What an agent saves takes its place.
    let other = write(json!({"text": "Releases on Sundays.", "replaces": approved, "agent": "codex"}));
    let shown = ask(home.path(), "GET", &format!("notes/{other}"), "").1;
    assert_eq!(shown["note"]["conflictsWith"], json!([approved]));
    let past = |entry: &Value| (entry["note"]["text"].clone(), entry["until"].clone());
    let history: Vec<_> = shown["history"].as_array().unwrap().iter().map(past).collect();
    // It held until the approved one came, not until this one.
    assert_eq!(history, [(json!("Releases on Mondays."), json!(1_772_000_000_000i64))]);

    // What the person writes in the place of this one takes that of the approved one too, which held until now.
    let last = write(json!({"text": "Releases on Tuesdays.", "replaces": other}));
    let shown = ask(home.path(), "GET", &format!("notes/{last}"), "").1;
    let history = shown["history"].as_array().unwrap();
    let approved = history.iter().map(past).find(|(text, _)| text == "Releases on Fridays.").unwrap();
    assert_eq!(approved.1, shown["note"]["made"], "{shown}");
}

#[test]
fn while_the_person_types_all_words_count_that_say_something() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    for text in ["What is the plan? Pnpm.", "The boat is red."] {
        ask(home.path(), "POST", "notes", &json!({"text": text}).to_string());
    }
    let found =
        |q: &str| ask(home.path(), "GET", &format!("search?typing=true&q={q}"), "").1["hits"].as_array().unwrap().len();
    let all = ["what+is+zebra", "what+is+the+pl", "red+boat", "red+plan", "boat+is", "the", "bo"].map(found);
    assert_eq!(all, [0, 1, 1, 0, 1, 2, 1]);
}

#[test]
fn an_error_says_whose_fault_it_is() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    for path in ["notes/0123456789", "sessions/0123456789", "erase?id=0123456789", "nothing"] {
        assert_eq!(ask(home.path(), "GET", path, "").0, 404, "{path}");
    }
    assert_eq!(ask(home.path(), "GET", "erase", "").0, 400);
    for (method, path) in [("GET", "sharing/nothing"), ("DELETE", "sharing/routes/no-id"), ("POST", "agents/nobody")] {
        assert_eq!(ask(home.path(), method, path, r#"{"connected": true}"#).0, 404, "{path}");
    }
    // The window inside another app hears the same.
    let params = json!({"uri": "ui://vixi-memory/api/notes/0123456789"});
    writeln!(agent.input, "{}", json!({"jsonrpc": "2.0", "id": 7, "method": "resources/read", "params": params}))
        .unwrap();
    let mut line = String::new();
    agent.output.read_line(&mut line).unwrap();
    let error = serde_json::from_str::<Value>(&line).unwrap()["error"].clone();
    assert_eq!((&error["code"], &error["data"]["status"]), (&json!(-32002), &json!(404)), "{error}");
}

#[test]
fn an_agent_cannot_see_what_was_hidden() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let id = save(&mut agent, "Visits a doctor on Mondays.");
    agent.tool("forget", json!({"id": id}));
    assert!(agent.tool("recall", json!({"query": "doctor on mondays"})).starts_with("Nothing about this"));
    assert!(agent.tool("read", json!({"id": id})).contains("nothing with the id"));
    for path in ["notes/{id}", "notes?hidden=true", "sessions?hidden=true"].map(|path| path.replace("{id}", &id)) {
        let answer = agent.call("resources/read", json!({"uri": format!("ui://vixi-memory/api/{path}")}));
        assert!(answer.is_null(), "{path}: {answer}");
    }
    let around = agent.call("resources/read", json!({"uri": format!("ui://vixi-memory/api/around?ids={id}")}));
    assert!(!around.to_string().contains("doctor"), "{around}");
    // The person does, and can bring it back.
    let hidden = ask(home.path(), "GET", "notes?hidden=true", "").1;
    assert_eq!(hidden["notes"][0]["text"], "Visits a doctor on Mondays.");

    // What a note replaced is hidden in it too.
    let old = save(&mut agent, "Lives in Lyon.");
    let new = json!({"text": "Lives in Lille.", "title": "Lives in Lille", "replaces": old});
    let new = agent.tool("remember", new).split(['[', ']']).nth(1).unwrap().to_string();
    let everywhere = |agent: &mut Agent| -> usize {
        let paths = [format!("notes/{new}"), "notes".into(), "map".into(), "search?q=lille".into()];
        let read = |path: &String| agent.call("resources/read", json!({"uri": format!("nightbook://api/{path}")}));
        paths.iter().map(read).filter(|answer| answer.to_string().contains("Lyon")).count()
    };
    assert_eq!(everywhere(&mut agent), 4);
    ask(home.path(), "POST", "marks", &json!({"marks": [{"id": old, "field": "hidden", "on": true}]}).to_string());
    assert_eq!(everywhere(&mut agent), 0);
    assert_eq!(ask(home.path(), "GET", &format!("notes/{new}"), "").1["history"][0]["note"]["text"], "Lives in Lyon.");
}

#[test]
fn the_person_is_told_what_an_erasure_takes() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let id = save(&mut agent, "Uses tabs.");
    let takes = |id: &str| {
        let (status, mut takes) = ask(home.path(), "GET", &format!("erase?id={id}"), "");
        takes.as_object_mut().map(|takes| takes.remove("state"));
        (status, takes)
    };
    let goes = |goes: &[&str]| {
        let many = goes.len().max(1);
        json!({"sessions": 0, "messages": 0, "forgotten": 0, "notes": many, "goes": goes, "taken": [], "alike": [],
               "again": [], "againWithNotes": []})
    };
    assert_eq!(takes(&id), (200, goes(&[])));
    assert_eq!(ask(home.path(), "GET", "erase?id=nothing1", "").0, 404);

    // Of a project each is named, also what was corrected, and also when the project is forgotten.
    let first = json!({"text": "Reads charts.", "project": "app", "made": 1_700_000_000_000i64});
    let first = ask(home.path(), "POST", "notes", &first.to_string()).1["id"].clone();
    let next = json!({"text": "Reads old charts.", "project": "app", "replaces": first});
    let next = ask(home.path(), "POST", "notes", &next.to_string()).1["id"].clone();
    let app = || ask(home.path(), "GET", "chats", "").1["projects"][0].clone();
    let forget = json!({"marks": [{"id": app()["id"], "field": "hidden", "on": true}]});
    for hidden in [false, true] {
        let app = app();
        assert_eq!((&app["notes"], &app["hidden"]), (&json!(1), &json!(hidden)));
        let newest = if hidden { "Reads old charts. (forgotten)" } else { "Reads old charts." };
        assert_eq!(takes(app["id"].as_str().unwrap()).1, goes(&[newest, "Reads charts. (replaced since)"]));
        ask(home.path(), "POST", "marks", &forget.to_string());
    }
    // As many as were shown, but others: the question stands no more.
    ask(home.path(), "POST", "marks", &forget.to_string().replace("true", "false"));
    let (path, state) = (format!("erase?id={}", app()["id"].as_str().unwrap()), |path: &str| {
        ask(home.path(), "GET", path, "").1["state"].clone()
    });
    let shown = state(&path);
    let newer = json!({"text": "Reads new charts.", "project": "app", "replaces": next});
    let next = ask(home.path(), "POST", "notes", &newer.to_string()).1["id"].clone();
    let erase = |state: &Value| json!({"id": app()["id"], "notes": true, "state": state}).to_string();
    assert_eq!(ask(home.path(), "POST", "erase", &erase(&shown)).0, 400);
    assert_eq!((app()["notes"].clone(), state(&path) == shown), (json!(1), false));
    ask(home.path(), "POST", "marks", &forget.to_string());
    let forgotten = ask(home.path(), "GET", "notes?project=app&hidden=true", "").1["notes"].clone();
    assert_eq!((forgotten.as_array().unwrap().len(), &forgotten[0]["id"]), (1, &next));
}

/// A memory of it that became a part of one from elsewhere is gone for good as well, and so is what was forgotten.
#[test]
fn the_question_for_a_project_names_all_that_goes() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let save = |text: &str, project: Option<&str>, made: i64| {
        let note = json!({"text": text, "project": project, "made": made});
        ask(home.path(), "POST", "notes", &note.to_string()).1["id"].as_str().unwrap().to_string()
    };
    let pier = save("Moor at pier 17 on the south side.", Some("riverworks"), 1_700_000_000_000);
    let fuel = save("Riverworks sells fuel until four.", Some("riverworks"), 1_700_000_000_001);
    let oars = save("Spare oars are in the shed.", None, 1_700_000_000_002);
    let id = ask(home.path(), "GET", "chats", "").1["projects"][0]["id"].as_str().unwrap().to_string();
    let change = json!({"from": [oars, pier], "to": [{"text": "Oars and a mooring are at the south side."}]});
    let change = json!({"why": "One for the boat", "changes": [change]});
    // The first time it is shown what it did not read.
    agent.tool("rearrange", change.clone());
    let said = agent.tool("rearrange", change);
    assert!(said.contains("2 memories become 1"), "{said}");
    let hide = json!({"marks": [{"id": fuel, "field": "hidden", "on": true}]});
    assert_eq!(ask(home.path(), "POST", "marks", &hide.to_string()).0, 200);

    let toll = ask(home.path(), "GET", &format!("erase?id={id}"), "").1;
    let goes = ["Riverworks sells fuel until four. (forgotten)", "Moor at pier 17 on the south side. (replaced since)"];
    assert_eq!((&toll["notes"], &toll["goes"]), (&json!(2), &json!(goes)));
    let asked = program(home.path()).args(["erase", &id]).output().unwrap();
    let asked = String::from_utf8(asked.stdout).unwrap();
    assert!(asked.contains(&format!("This erases 2 memories:\n- {}\n- {}\n", goes[0], goes[1])), "{asked}");

    let erase = json!({"id": id, "notes": false, "state": toll["state"]}).to_string();
    assert_eq!(ask(home.path(), "POST", "erase", &erase).0, 200);
    let is_there = |id: &str| ask(home.path(), "GET", &format!("notes/{id}"), "").0 == 200;
    assert_eq!([&pier, &fuel, &oars].map(|id| is_there(id)), [false, false, true]);
}

/// Only the person's own folder can be the reason, so another question would not help.
#[cfg(unix)]
#[test]
fn a_folder_that_takes_nothing_is_said_plainly() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let share = home.path().join("share");
    std::fs::create_dir_all(&share).unwrap();
    let files = tempfile::tempdir().unwrap();
    let folder = json!({"kind": "folder", "value": files.path()});
    for (closed, path, body) in [(home.path(), "settings", json!({"cards": false})), (&share, "sharing/routes", folder)]
    {
        let allow = |mode: u32| std::fs::set_permissions(closed, std::fs::Permissions::from_mode(mode)).unwrap();
        allow(0o500);
        // The administrator may write everywhere.
        let may_write = std::fs::write(closed.join("log.txt.new"), "").is_ok();
        let (status, answer) = ask(home.path(), "POST", path, &body.to_string());
        allow(0o700);
        if !may_write {
            let text = format!("Vixi Memory cannot write in {}.", closed.display());
            assert_eq!((status, &answer["error"]), (500, &json!(text)), "{answer}");
        }
    }
}

#[test]
fn a_request_with_a_mistake_changes_nothing() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let id = save(&mut agent, "Uses tabs.");
    for (path, body) in [
        ("marks", format!(r#"{{"marks": [{{"id": "{id}", "field": "hidden""#)),
        ("marks", format!(r#"{{"id": "{id}", "field": "hidden", "on": true}}"#)),
        ("marks", format!(r#"{{"marks": [{{"id": "{id}", "field": "hidden"}}]}}"#)),
        ("marks", format!(r#"{{"marks": [{{"id": "{id}", "field": "hidden", "on": "false"}}]}}"#)),
        // All or none: the first one alone would be right.
        ("marks", {
            let good = format!(r#"{{"id": "{id}", "field": "hidden", "on": true}}"#);
            format!(r#"{{"marks": [{good}, {{"id": "nothing1", "field": "hidden", "on": true}}]}}"#)
        }),
        ("erase", format!(r#"{{"id": "{id}"}}"#)),
        ("models", "{}".into()),
        ("agents/codex", "{}".into()),
        ("notes", r#"{"text": "x", "agent": 5}"#.into()),
        ("notes", r#"{"text": "x", "about": "one, two"}"#.into()),
        ("notes", r#"{"text": "x", "made": 99999999999999}"#.into()),
        ("notes", format!(r#"{{"text": "{}"}}"#, "x".repeat(2000))),
    ] {
        let (status, answer) = ask(home.path(), "POST", path, &body);
        assert_eq!(status, if body.contains("nothing1") { 404 } else { 400 }, "{path} {body}: {answer}");
    }
    let state = ask(home.path(), "GET", "state", "").1;
    assert_eq!((&state["counts"]["notes"], &state["counts"]["review"]), (&json!(1), &json!(1)));

    // Too long for one message, and the next one is still understood.
    writeln!(agent.input, r#"{{"method": "ping", "params": "{}", "id": "long"}}"#, "x".repeat(5 << 20)).unwrap();
    let mut line = String::new();
    agent.output.read_line(&mut line).unwrap();
    let refused: Value = serde_json::from_str(&line).unwrap();
    assert_eq!((&refused["id"], &refused["error"]["code"]), (&json!("long"), &json!(-32600)));
    assert!(agent.tool("recall", json!({"query": "tabs"})).contains("Uses tabs."));
}

#[test]
fn a_message_of_exactly_the_limit_and_the_next_one_are_answered() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let call = |pad: &str| format!(r#"{{"jsonrpc": "2.0", "id": 1, "method": "ping", "params": {{"pad": "{pad}"}}}}"#);
    // The end of the line may be the last byte that fits, or the first that does not count.
    for length in [(4 << 20) - 1, 4 << 20] {
        writeln!(agent.input, "{}", call(&"x".repeat(length - call("").len()))).unwrap();
        let mut line = String::new();
        agent.output.read_line(&mut line).unwrap();
        assert!(line.contains(r#""result":{}"#), "{length}: {line}");
        agent.call("ping", json!({}));
    }
}

#[test]
fn a_change_is_undone_and_a_checkpoint_leads_back() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let saved = ["Harbor uses pnpm.", "Harbor uses Node 24."].map(|text| {
        let said = agent.tool("remember", json!({"text": text, "title": "Tool", "place": "Projects/Harbor"}));
        said.split(['[', ']']).nth(1).unwrap().to_string()
    });
    let changes = json!([{"from": [saved[0]], "to": []}, {"from": [saved[1]], "to": [{"text": "Harbor uses Bun."}]}]);
    let said = agent.tool("rearrange", json!({"why": "One tool for both", "changes": changes}));
    assert!(said.contains("2 memories become 1 ("), "{said}");

    let run = |words: &[&str]| {
        let run = program(home.path()).args(words).output().unwrap();
        assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
        String::from_utf8(run.stdout).unwrap()
    };
    let all = run(&["checkpoints"]);
    assert!(all.contains("Before “One tool for both”, 2 memories"), "{all}");
    let way = run(&["checkpoints", all.split(' ').next().unwrap()]);
    assert!(way.contains("Comes back:") && way.contains("Goes:"), "{way}");
    let many = || ask(home.path(), "GET", "map", "").1["notes"].as_array().unwrap().len();
    assert_eq!(many(), 1);
    let plan = &ask(home.path(), "GET", "activity", "").1["activity"][0]["plan"];
    let undo = format!(r#"{{"do": "undo", "mark": {}}}"#, plan["mark"]);
    assert_eq!(
        ask(home.path(), "POST", &format!("plans/{}", plan["id"].as_str().unwrap()), &undo).1["state"],
        "undone"
    );
    assert_eq!(many(), 2);
}

/// Asks as a card in a chat does, with the key that came with its call, and gives the status and the answer.
fn press(card: &Value, key: &str, method: &str, path: &str) -> (u16, Value) {
    press_with(card, key, method, path, "")
}

/// Undo, of what the card shows now.
fn undo(card: &Value, groups: Value) -> (u16, Value) {
    let key = card["key"].as_str().unwrap();
    let mark = press(card, key, "GET", "/card/this").1["mark"].clone();
    press_with(card, key, "POST", "/card/undo", &json!({"mark": mark, "groups": groups}).to_string())
}

fn press_with(card: &Value, key: &str, method: &str, path: &str, body: &str) -> (u16, Value) {
    let http = ureq::Agent::config_builder().http_status_as_error(false).build().new_agent();
    let request = ureq::http::Request::builder().method(method).uri(format!("{}{path}", card["at"].as_str().unwrap()));
    let mut answer = http.run(request.header("x-card", key).body(body.to_string()).unwrap()).unwrap();
    let text = answer.body_mut().read_to_string().unwrap();
    (answer.status().as_u16(), serde_json::from_str(&text).unwrap_or_default())
}

/// What one call gives its card alone, and what it did.
fn card_of(agent: &mut Agent, name: &str, arguments: Value) -> (Value, Value) {
    let result = agent.call("tools/call", json!({"name": name, "arguments": arguments}));
    let meta = &result["_meta"];
    (meta["vixi-memory/card"].clone(), meta["vixi-memory/activity"].clone())
}

#[test]
fn a_card_takes_back_what_it_shows_and_nothing_else() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let new = |text: &str| json!({"text": text, "title": text, "place": "Me"});
    let (one, did) = card_of(&mut agent, "remember", new("Likes tea."));
    let (two, _) = card_of(&mut agent, "remember", new("Has a boat."));
    let [one_key, two_key] = [&one, &two].map(|card| card["key"].as_str().unwrap().to_string());
    let id = did["notes"][0]["id"].as_str().unwrap().to_string();
    let standing = || {
        let all = ask(home.path(), "GET", "map", "").1;
        let mut all: Vec<_> = all["notes"].as_array().unwrap().iter().map(|note| note["text"].to_string()).collect();
        all.sort();
        all
    };

    // Without the right key nobody hears more than that, and also the window's own key is a wrong one here.
    let mixed = format!("{}.{}", two_key.split('.').next().unwrap(), one_key.split('.').nth(1).unwrap());
    for key in ["", "x", &mixed, &one_key[1..], &address(home.path()).1] {
        for (method, path) in
            [("GET", "/card/this"), ("POST", "/card/undo"), ("GET", "/card/map"), ("GET", "/api/state")]
        {
            let (status, answer) = press(&one, key, method, path);
            assert_eq!((status, &answer["error"]), (403, &json!("This is not for you")), "{key} {method} {path}");
        }
    }
    let elsewhere = ureq::get(format!("{}/card/this", one["at"].as_str().unwrap()))
        .header("host", "memory.example")
        .header("x-card", &one_key);
    assert!(matches!(elsewhere.call(), Err(ureq::Error::StatusCode(403))));
    // With it a card reads what an agent reads, and changes nothing but what it shows.
    assert_eq!(press(&one, &one_key, "GET", "/card/this").1["state"], "done");
    assert_eq!(press(&one, &one_key, "GET", "/card/map").0, 200);
    for (method, path) in [
        ("GET", "/card/chats"),
        ("GET", "/card/checkpoints"),
        ("POST", "/card/marks"),
        ("POST", "/card/settings"),
        ("POST", "/card/notes"),
        ("POST", "/card/erase"),
        ("POST", "/card/tool"),
    ] {
        assert_eq!(press(&one, &one_key, method, path).0, 404, "{method} {path}");
    }
    assert_eq!(standing().len(), 2);

    // The process ends and another one starts: the card is still good, at the same address.
    ask(home.path(), "POST", "stop", "");
    while home.path().join("process.json").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let (edit, did) = card_of(&mut agent, "remember", json!({"text": "Likes green tea.", "replaces": id}));
    assert_eq!((&edit["at"], &did["plan"]["state"]), (&one["at"], &json!("applied")));

    // A memory that another one replaced is no longer what the card of the first call shows. So that does nothing.
    assert_eq!(press(&one, &one_key, "GET", "/card/this").1["state"], "changed");
    assert_eq!(press(&one, &one_key, "POST", "/card/undo").0, 409);
    assert_eq!(standing(), [r#""Has a boat.""#, r#""Likes green tea.""#]);
    // The second time there is nothing left to take back.
    for status in [200, 409] {
        assert_eq!(undo(&edit, Value::Null).0, status);
        assert_eq!(standing(), [r#""Has a boat.""#, r#""Likes tea.""#]);
    }
    assert_eq!(press(&edit, edit["key"].as_str().unwrap(), "GET", "/card/this").1["state"], "undone");
    for _ in 0..2 {
        assert_eq!(press(&one, &one_key, "POST", "/card/undo").1["state"], "undone");
        assert_eq!(standing(), [r#""Has a boat.""#]);
    }
    let toll = ask(home.path(), "GET", &format!("erase?id={id}"), "").1;
    let erase = json!({"id": id, "notes": false, "state": toll["state"]}).to_string();
    let (status, answer) = ask(home.path(), "POST", "erase", &erase);
    assert_eq!(status, 200, "{answer}");
    assert_eq!(press(&one, &one_key, "GET", "/card/this").0, 404);
    assert_eq!(press(&one, &one_key, "POST", "/card/undo").0, 404);
}

#[test]
fn what_a_card_took_back_can_still_be_had() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let undo_all = |card: &Value| {
        let (status, answer) = undo(card, Value::Null);
        assert_eq!((status, &answer["state"]), (200, &json!("undone")), "{answer}");
    };
    // A new memory is among the forgotten ones, and comes back from there.
    let (card, did) = card_of(&mut agent, "remember", json!({"text": "Likes tea.", "title": "Tea", "place": "Me"}));
    undo_all(&card);
    let id = &did["notes"][0]["id"];
    assert_eq!(&ask(home.path(), "GET", "notes?hidden=true", "").1["notes"][0]["id"], id);
    let back = json!({"marks": [{"id": id, "field": "hidden", "on": false}]}).to_string();
    assert_eq!(ask(home.path(), "POST", "marks", &back).0, 200);
    assert_eq!(&ask(home.path(), "GET", "map", "").1["notes"][0]["id"], id);

    // One merge has its own way back, and what it made is then among the forgotten ones too.
    let saved = ["Harbor uses pnpm.", "Harbor uses Node 24."].map(|text| save(&mut agent, text));
    let change = json!({"from": saved, "to": [{"text": "Harbor uses pnpm with Node 24."}]});
    let (card, did) = card_of(&mut agent, "rearrange", json!({"why": "One for both tools", "changes": [change]}));
    undo_all(&card);
    let standing = || ask(home.path(), "GET", "map", "").1["notes"].as_array().unwrap().len();
    assert_eq!(standing(), 3);
    assert_eq!(ask(home.path(), "GET", "checkpoints", "").1, json!({"checkpoints": []}));
    let hidden = ask(home.path(), "GET", "notes?hidden=true", "").1;
    assert_eq!(hidden["notes"][0]["id"], did["plan"]["groups"][0]["after"][0]["id"], "{hidden}");

    // Before an undo of several the map is kept, and that leads back to it.
    let changes: Vec<_> = saved.iter().map(|id| json!({"from": [id], "to": []})).collect();
    let (card, _) = card_of(&mut agent, "rearrange", json!({"why": "Harbor is gone", "changes": changes}));
    undo_all(&card);
    assert_eq!(standing(), 3);
    let all = ask(home.path(), "GET", "checkpoints", "").1;
    assert_eq!(all["checkpoints"][0]["why"], "Before an undo");
    let path = format!("checkpoints/{}", all["checkpoints"][0]["id"].as_str().unwrap());
    let way = ask(home.path(), "GET", &path, "").1;
    assert_eq!(ask(home.path(), "POST", &path, &json!({"mark": way["mark"]}).to_string()).0, 200);
    assert_eq!(standing(), 1);

    // On the page that opens from a card one of several can be undone alone.
    let saved = ["Has a boat.", "Has a dog."].map(|text| save(&mut agent, text));
    let changes: Vec<_> = saved.iter().map(|id| json!({"from": [id], "to": []})).collect();
    let (card, _) = card_of(&mut agent, "rearrange", json!({"changes": changes}));
    let (_, answer) = undo(&card, json!([2]));
    assert_eq!((&answer["state"], &answer["groups"][0]["undone"]), (&json!("applied"), &json!(false)));
    assert_eq!((&answer["groups"][1]["undone"], standing()), (&json!(true), 2));
}

#[test]
fn a_card_never_takes_back_what_the_person_decided_since() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let standing = || ask(home.path(), "GET", "map", "").1["notes"].as_array().unwrap().len();
    let changes = [
        json!({"title": "Sunday baker"}),
        json!({"place": ["Taste", "Baking"]}),
        json!({"text": "Bakes rolls."}),
        // Only a yes.
        Value::Null,
    ];
    for (n, change) in changes.iter().enumerate() {
        let new = json!({"text": format!("Bakes bread number {n}."), "title": "Bakes", "place": "Me/Hobbies"});
        let (card, did) = card_of(&mut agent, "remember", new);
        let id = did["notes"][0]["id"].as_str().unwrap();
        let this = || press(&card, card["key"].as_str().unwrap(), "GET", "/card/this").1["state"].clone();
        assert_eq!(this(), "done");
        let (method, path, body) = match change {
            Value::Null => ("POST", "marks".into(), json!({"marks": [{"id": id, "field": "confirmed", "on": true}]})),
            change => ("PUT", format!("notes/{id}"), change.clone()),
        };
        assert_eq!(ask(home.path(), method, &path, &body.to_string()).0, 200);
        assert_eq!((this(), undo(&card, Value::Null).0, standing()), (json!("changed"), 409, n + 1));
    }

    // One that was forgotten, by its card or in the window, and brought back.
    for is_by_card in [true, false] {
        let text = format!("Bakes {}.", if is_by_card { "cakes" } else { "pies" });
        let (card, did) =
            card_of(&mut agent, "remember", json!({"text": text, "title": "Bakes", "place": "Me/Hobbies"}));
        let before = standing();
        let forget = |on: bool| {
            let marks = json!({"marks": [{"id": did["notes"][0]["id"], "field": "hidden", "on": on}]});
            assert_eq!(ask(home.path(), "POST", "marks", &marks.to_string()).0, 200);
        };
        if is_by_card {
            assert_eq!(undo(&card, Value::Null).1["state"], "undone")
        } else {
            forget(true)
        }
        forget(false);
        let this = press(&card, card["key"].as_str().unwrap(), "GET", "/card/this").1;
        assert_eq!((&this["state"], undo(&card, Value::Null).0, standing()), (&json!("changed"), 409, before));
    }

    // Of several, the card says which state of it the person saw. Here they approved it after that.
    let saved = ["Uses pnpm.", "Uses Node 24."].map(|text| save(&mut agent, text));
    let change = json!({"from": saved, "to": [{"text": "Uses pnpm with Node 24."}]});
    let (card, did) = card_of(&mut agent, "rearrange", json!({"changes": [change]}));
    let key = card["key"].as_str().unwrap();
    let seen = press(&card, key, "GET", "/card/this").1["mark"].clone();
    let id = &did["plan"]["groups"][0]["after"][0]["id"];
    let yes = json!({"marks": [{"id": id, "field": "confirmed", "on": true}]}).to_string();
    assert_eq!(ask(home.path(), "POST", "marks", &yes).0, 200);
    let late = press_with(&card, key, "POST", "/card/undo", &json!({"mark": seen}).to_string());
    assert_eq!((late.0, standing()), (409, 7), "{}", late.1);
}

/// Whatever was undone since, also the person's own edit, is no decision.
#[test]
fn a_card_still_takes_back_what_is_again_as_it_was() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    save(&mut agent, "Bakes cakes.");
    let other = save(&mut agent, "Has a dog.");
    for wish in [
        json!({"changes": [{"from": ["it", other], "to": [{"text": "Bakes for the dog."}]}]}),
        json!({"changes": [{"from": ["it"], "to": [{"text": "Bakes rye bread."}]}]}),
        json!({"changes": [{"from": ["it"], "to": [{"place": "Me/Kitchen", "title": "Oven"}]}]}),
        json!({"topics": [{"from": "Me/Hobbies", "to": "Me/Free time"}]}),
        json!({"text": "Bakes rye bread."}),
        json!({"title": "Oven"}),
    ] {
        let new = json!({"text": "Bakes bread.", "title": "Bakes", "place": "Me/Hobbies"});
        let (saved, did) = card_of(&mut agent, "remember", new);
        let id = did["notes"][0]["id"].as_str().unwrap();
        let this = || press(&saved, saved["key"].as_str().unwrap(), "GET", "/card/this").1["state"].clone();
        if wish["changes"].is_array() || wish["topics"].is_array() {
            agent.call("tools/call", json!({"name": "read", "arguments": {"id": "Me"}}));
            let whole = wish.to_string().replace("\"it\"", &format!("\"{id}\""));
            let (card, _) = card_of(&mut agent, "rearrange", serde_json::from_str(&whole).unwrap());
            assert_eq!(undo(&card, Value::Null).0, 200, "{wish}");
        } else {
            let edited = ask(home.path(), "PUT", &format!("notes/{id}"), &wish.to_string()).1;
            assert_eq!(this(), "changed");
            let back = json!({"notes": edited["before"]}).to_string();
            assert_eq!(ask(home.path(), "POST", "places", &back).0, 200);
        }
        assert_eq!((this(), undo(&saved, Value::Null).0, this()), (json!("done"), 200, json!("undone")), "{wish}");
    }
}

/// What a card says then has to be true.
#[test]
fn of_a_change_that_is_too_old_only_what_was_removed_is_left() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let [tea, boat, dog] = ["Likes tea.", "Has a boat.", "Has a dog."].map(|text| save(&mut agent, text));
    let to = |place: &str| -> Vec<Value> {
        [&tea, &boat].iter().map(|id| json!({"from": [id], "to": [{"place": place}]})).collect()
    };
    let (several, _) = card_of(&mut agent, "rearrange", json!({"why": "The first", "changes": to("Me/First")}));
    let (removed, _) = card_of(&mut agent, "forget", json!({"id": dog}));
    let this = |card: &Value| press(card, card["key"].as_str().unwrap(), "GET", "/card/this").0;
    assert_eq!([this(&several), this(&removed)], [200, 200]);
    for n in 0..200 {
        let (_, did) =
            card_of(&mut agent, "rearrange", json!({"changes": to(&format!("Me/{}", ["One", "Two"][n % 2]))}));
        assert_eq!(did["plan"]["state"], "applied", "{n}");
    }

    assert_eq!([this(&several), this(&removed)], [404, 404]);
    let all = ask(home.path(), "GET", "checkpoints", "").1.to_string();
    assert!(all.contains("Before a change") && !all.contains("The first"), "{all}");
    let forgotten = ask(home.path(), "GET", "notes?hidden=true", "").1;
    assert!(forgotten["notes"][0]["id"].as_str().unwrap().starts_with(&dog), "{forgotten}");
    // Its map opens with a memory that is still there.
    let key = several["key"].as_str().unwrap();
    let left = |id: &str| press(&several, key, "GET", &format!("/card/around?ids={id}")).1["notes"].clone();
    assert_eq!((left(&tea).as_array().unwrap().len(), left(&dog)), (1, json!([])));
}

#[test]
fn nothing_that_can_be_read_has_the_secret_of_the_cards() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let (card, did) = card_of(&mut agent, "remember", json!({"text": "Likes tea.", "title": "Tea", "place": "Me"}));
    let key = card["key"].as_str().unwrap();
    let id = did["notes"][0]["id"].clone();
    let secret: String = rusqlite::Connection::open(home.path().join("memory.db"))
        .unwrap()
        .query_row("SELECT value FROM meta WHERE key = 'card secret'", [], |row| row.get(0))
        .unwrap();
    let mut heard = vec![];
    let mut call = |method: &str, params: Value| {
        let mut answer = agent.answer(method, params);
        // The key of each call is for its card, and nowhere else.
        if let Some(meta) = answer["result"]["_meta"].as_object_mut() {
            meta.remove("vixi-memory/card");
        }
        heard.push(answer.to_string());
        answer
    };
    for list in ["tools/list", "resources/list", "resources/templates/list", "prompts/list"] {
        call(list, json!({}));
    }
    for (name, arguments) in [
        ("recall", json!({"query": "tea"})),
        ("recall", json!({"query": "card secret"})),
        ("read", json!({"id": id})),
        ("read", json!({"id": "map"})),
        ("show", json!({})),
        ("remember", json!({})),
        ("remember", json!({"id": id, "place": "Taste"})),
        ("rearrange", json!({"changes": [{"from": [id], "to": []}]})),
        ("forget", json!({"id": "nothing1"})),
        ("undo", json!({"key": key})),
        ("window", json!({"method": "GET", "path": "/api/state"})),
    ] {
        call("tools/call", json!({"name": name, "arguments": arguments}));
    }
    for uri in ["card", "window", "api/state", "api/map", "api/this", "api/undo", "api/activity", "api/settings"] {
        call("resources/read", json!({"uri": format!("ui://vixi-memory/{uri}")}));
    }
    for path in ["state", "activity", "map", "settings", "sharing", "checkpoints", "nothing"] {
        heard.push(ask(home.path(), "GET", path, "").1.to_string());
    }
    for path in ["/card/this", "/card/state", "/card/nothing"] {
        heard.push(press(&card, key, "GET", path).1.to_string());
    }
    heard.push(std::fs::read_to_string(home.path().join("log.txt")).unwrap_or_default());
    let proof = key.split('.').nth(1).unwrap();
    for text in heard {
        assert!(!text.contains(&secret) && !text.contains(proof), "{text}");
    }
}

#[test]
fn a_relative_home_is_one_folder() {
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join("test")).unwrap();
    std::fs::write(folder.path().join("test/settings.json"), r#"{"models": false}"#).unwrap();
    let run = |word: &str| {
        program(folder.path()).current_dir(folder.path()).env("VIXI_MEMORY_HOME", "test").arg(word).output().unwrap()
    };
    let start = Instant::now();
    let status = run("status");
    run("stop");
    assert!(status.status.success(), "{}", String::from_utf8_lossy(&status.stderr));
    assert!(start.elapsed() < Duration::from_secs(10));
    assert!(!folder.path().join("test/test").exists());
}

#[test]
fn a_process_that_cannot_start_says_why_at_once_and_in_the_log() {
    let home = Home::new();
    std::fs::write(home.path().join("settings.json"), r#"{"models": fal"#).unwrap();
    for _ in 0..2 {
        let start = Instant::now();
        let run = program(home.path()).arg("status").output().unwrap();
        let said = String::from_utf8_lossy(&run.stderr).into_owned();
        assert!(!run.status.success() && said.contains("settings.json is damaged"), "{said}");
        assert_eq!(said.matches("settings.json").count(), 1, "only what went wrong this time: {said}");
        assert!(start.elapsed() < Duration::from_secs(10), "{:?}", start.elapsed());
    }
    let log = std::fs::read_to_string(home.path().join("log.txt")).unwrap();
    assert_eq!(log.matches("settings.json is damaged").count(), 2, "{log}");
}

#[test]
fn a_download_that_fails_says_why_and_when_it_tries_again() {
    let home = Home::new();
    // Nothing listens there, so nothing is downloaded.
    let run = program(home.path()).arg("status").env("HTTPS_PROXY", "http://127.0.0.1:9").output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    let start = Instant::now();
    let models = loop {
        let models = ask(home.path(), "GET", "state", "").1["models"].clone();
        if models["error"].is_object() {
            break models;
        }
        assert!(start.elapsed() < Duration::from_secs(20), "{models}");
        std::thread::sleep(Duration::from_millis(50));
    };
    assert_eq!(models["state"], "missing");
    assert!(models["error"]["text"].as_str().unwrap().contains("could not be downloaded: "), "{models}");
    assert!(models["next"].as_i64().unwrap() > vixi_memory::record::now() + 30_000, "{models}");
    let status = program(home.path()).arg("status").output().unwrap();
    assert!(String::from_utf8_lossy(&status.stdout).contains("could not be downloaded: "), "{status:?}");
}

/// Without this setting macOS keeps what the search models used, and more each time that they load.
#[test]
#[cfg(target_os = "macos")]
fn what_the_program_no_longer_needs_goes_back_to_the_mac() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let address: Value = serde_json::from_slice(&std::fs::read(home.path().join("process.json")).unwrap()).unwrap();
    let shown =
        Command::new("ps").args(["-E", "-o", "command=", "-p", &address["process"].to_string()]).output().unwrap();
    assert!(String::from_utf8_lossy(&shown.stdout).contains(" MallocSpaceEfficient=1"));
}

#[test]
fn a_damaged_page_is_said_plainly_and_the_rest_can_be_read() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    // Enough for many pages.
    for n in 0..60 {
        let text = format!("Part {n} of the zebra book is about {}.", "stripes and ".repeat(50));
        ask(home.path(), "POST", "notes", &json!({"text": text}).to_string());
    }
    save(&mut agent, "Uses tabs.");
    ask(home.path(), "POST", "stop", "");
    while home.path().join("process.json").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let file = home.path().join("memory.db");
    let db = rusqlite::Connection::open(&file).unwrap();
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
    let size = db.query_row("PRAGMA page_size", [], |row| row.get::<_, i64>(0)).unwrap() as usize;
    drop(db);
    let mut bytes = std::fs::read(&file).unwrap();
    let words = b"Part 30 of the zebra book";
    let at = bytes.windows(words.len()).position(|part| part == words).unwrap() / size * size;
    bytes[at..at + size].fill(0xAA);
    std::fs::write(&file, bytes).unwrap();

    let status = program(home.path()).arg("status").output().unwrap();
    let said = String::from_utf8_lossy(&status.stdout);
    assert!(status.status.success() && said.contains("damaged") && said.contains("vixi-memory repair"), "{status:?}");
    let (code, state) = ask(home.path(), "GET", "state", "");
    assert_eq!(code, 200);
    assert!(state["damage"]["text"].is_string() && state["damage"]["help"].is_string(), "{state}");
    let (code, notes) = ask(home.path(), "GET", "notes?limit=500", "");
    assert_eq!((code, &notes["error"]), (500, &state["damage"]["text"]), "{notes}");
    let found = agent.tool("recall", json!({"query": "tabs"}));
    assert!(found.contains("Uses tabs."), "{found}");
    save(&mut agent, "Drinks tea.");
    let (code, saved) = ask(home.path(), "POST", "notes", r#"{"text": "Drinks coffee.", "place": ["Me", "Drinks"]}"#);
    assert_eq!((code, &saved["place"]), (200, &json!(["Me", "Drinks"])), "{saved}");
}

/// Found by the last audit: an erased message came back, but only if the repair was made by the running process.
#[test]
fn what_was_erased_stays_away_when_a_stopped_memory_is_repaired() {
    erase_damage_and_repair(false);
}

#[test]
fn what_was_erased_stays_away_when_a_running_memory_is_repaired() {
    erase_damage_and_repair(true);
}

/// The page with the list of what was erased is damaged.
fn erase_damage_and_repair(is_running: bool) {
    let home = Home::new();
    let mut words = vec!["Paint the old barn on Monday.", "Water the new trees on Tuesday."];
    let log = home.path().join(".claude/projects/-work-farm/one.jsonl");
    let find = |list: &Value, name: &str| -> Value {
        list["sessions"].as_array().unwrap().iter().find(|one| one["native"] == name).cloned().unwrap_or_default()
    };
    // What the memory has of a conversation, once it has this many messages.
    let kept_of = |name: &str, count: usize| -> Vec<String> {
        let sessions = wait_for(home.path(), "sessions", |list| find(list, name)["messages"] == json!(count));
        let id = find(&sessions, name)["id"].as_str().unwrap().to_string();
        let told = ask(home.path(), "GET", &format!("sessions/{id}"), "").1;
        told["messages"].as_array().unwrap().iter().map(|one| one["text"].as_str().unwrap().into()).collect()
    };
    let kept = |count| kept_of("one", count);
    let stop = || {
        ask(home.path(), "POST", "stop", "");
        while home.path().join("process.json").exists() {
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    drop(Agent::start(home.path()));
    stop();
    talk(home.path(), "/work/farm", "one", &words);
    // As on a disk that only counts every other second: the file seems older than what is in it.
    let said: jiff::Timestamp = "2026-03-01T10:00:00Z".parse().unwrap();
    let seems = UNIX_EPOCH + Duration::from_millis(said.as_millisecond() as u64 - 2000);
    std::fs::File::options().append(true).open(&log).unwrap().set_modified(seems).unwrap();
    let _agent = Agent::start(home.path());
    assert_eq!(kept(2), words);
    let session = ask(home.path(), "GET", "sessions", "").1["sessions"][0]["id"].clone();
    let told = ask(home.path(), "GET", &format!("sessions/{}", session.as_str().unwrap()), "").1;
    let barn = json!({"id": told["messages"][0]["id"], "notes": false});
    assert_eq!(ask(home.path(), "POST", "erase", &barn.to_string()).0, 200);
    assert_eq!(kept(1), words[1..]);
    stop();

    let file = home.path().join("memory.db");
    let db = rusqlite::Connection::open(&file).unwrap();
    db.query_row("PRAGMA wal_checkpoint(TRUNCATE)", [], |_| Ok(())).unwrap();
    let number = |sql: &str| db.query_row(sql, [], |row| row.get::<_, i64>(0)).unwrap() as usize;
    let size = number("PRAGMA page_size");
    let page = number("SELECT rootpage FROM sqlite_schema WHERE name='erased'");
    drop(db);
    let mut bytes = std::fs::read(&file).unwrap();
    bytes[(page - 1) * size..][..size].fill(0);
    std::fs::write(&file, bytes).unwrap();

    // This was said before the repair and comes, because it was not read before. The agent also wrote the erased line once
    // more: that must not come.
    let add = |line: &str| std::fs::write(&log, std::fs::read_to_string(&log).unwrap() + line + "\n").unwrap();
    let written = std::fs::read_to_string(&log).unwrap();
    let barn = written.lines().next().unwrap();
    words.push("Feed the ducks on Wednesday.");
    let now = jiff::Timestamp::now().to_string();
    add(&typed_at("ducks", "one", words[2], &now));
    add(barn);
    add(&json!({"type": "ai-title", "aiTitle": "Painting the old barn", "sessionId": "one"}).to_string());
    // The same in a new conversation, which begins with the old lines.
    let begun = log.with_file_name("two.jsonl");
    std::fs::write(&begun, format!("{barn}\n{}\n", typed_at("geese", "two", "Count the geese.", &now))).unwrap();
    if is_running {
        assert!(program(home.path()).arg("status").output().unwrap().status.success());
    }
    let repair = program(home.path()).arg("repair").output().unwrap();
    let said = String::from_utf8_lossy(&repair.stdout);
    assert!(said.contains("something you erased could come back"), "{is_running} {repair:?}");
    assert!(program(home.path()).arg("status").output().unwrap().status.success());
    assert_eq!(kept(2), words[1..], "{is_running}");
    assert_eq!(kept_of("two", 1), ["Count the geese."], "{is_running}");
    let title = find(&ask(home.path(), "GET", "sessions", "").1, "one")["title"].clone();
    assert_eq!(title, words[1], "{is_running}");

    // Every log is read from its start when a project is shown again.
    let farm = ask(home.path(), "GET", "chats", "").1["projects"][0]["id"].clone();
    for on in [true, false] {
        let mark = json!({"marks": [{"id": farm, "field": "hidden", "on": on}]});
        assert_eq!(ask(home.path(), "POST", "marks", &mark.to_string()).0, 200);
    }
    add(barn);
    add(&typed_at("late", "one", "Milk the cows.", "2096-03-01T10:00:00.000Z"));
    let now = kept(3);
    assert_eq!(
        (&now[..2], now[2].as_str()),
        (&words[1..].iter().map(|text| text.to_string()).collect::<Vec<_>>()[..], "Milk the cows."),
        "{is_running}"
    );
}

#[test]
fn whoever_took_its_port_does_not_get_the_key() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    save(&mut agent, "Uses tabs.");
    let (_, old) = address(home.path());
    let left = std::fs::read(home.path().join("process.json")).unwrap();
    ask(home.path(), "POST", "stop", "");

    // As if it had crashed, and another program listens where it was.
    let stranger = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut address_left: Value = serde_json::from_slice(&left).unwrap();
    address_left["port"] = json!(stranger.local_addr().unwrap().port());
    while home.path().join("process.json").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    std::fs::write(home.path().join("process.json"), address_left.to_string()).unwrap();
    let heard = std::thread::spawn(move || {
        let (mut stream, _) = stranger.accept().unwrap();
        let mut lines = BufReader::new(stream.try_clone().unwrap()).lines().map_while(Result::ok);
        let heard: Vec<String> = lines.by_ref().take_while(|line| !line.is_empty()).collect();
        stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 14\r\n\r\n{\"proof\":\"no\"}").unwrap();
        heard.join("\n")
    });
    assert!(
        agent.tool("recall", json!({"query": "tabs"})).contains("Uses tabs."),
        "it starts again beside the stranger"
    );
    let heard = heard.join().unwrap();
    assert!(heard.starts_with("GET /api/hello") && !heard.contains(&old), "{heard}");
    assert_ne!(address(home.path()).1, old, "an old key opens nothing");
}

#[test]
fn a_proxy_never_sees_the_memory() {
    let home = Home::new();
    // Cold start too: the background process must not keep this command's output pipe open.
    std::fs::write(home.path().join("settings.json"), r#"{"models": false}"#).unwrap();
    let run = program(home.path()).arg("status").env("HTTP_PROXY", "http://127.0.0.1:9").output();
    let run = run.unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
}

#[test]
fn it_stops_with_a_window_open_and_starts_again_at_once() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let (url, token) = address(home.path());
    // A window listens for changes.
    let key = format!("Bearer {token}");
    let _window = ureq::get(format!("{url}/api/changes")).header("Authorization", key).call().unwrap();
    let start = Instant::now();
    ask(home.path(), "POST", "stop", "");
    save(&mut agent, "Uses tabs.");
    assert!(start.elapsed() < Duration::from_secs(8), "{:?}", start.elapsed());
    assert_ne!(address(home.path()).1, token);
}

/// An update or `vixi-memory stop` can come at any moment, also between the two questions of one call.
#[test]
fn an_agent_does_not_notice_when_the_process_ends() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let end = Instant::now() + Duration::from_secs(5);
    std::thread::scope(|threads| {
        threads.spawn(|| {
            while Instant::now() < end {
                program(home.path()).arg("stop").output().unwrap();
            }
        });
        while Instant::now() < end {
            assert!(agent.tool("recall", json!({"query": "package manager"})).starts_with("Nothing about this"));
        }
    });
}

/// Nothing may open here, and the log says that it was tried.
#[test]
fn whoever_asks_for_the_map_sees_it_in_the_chat_or_in_the_browser() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let tried = || {
        std::thread::sleep(Duration::from_secs(5));
        std::fs::read_to_string(home.path().join("log.txt")).unwrap().matches("The map did not open").count()
    };
    // A chat that shows it fetches it after the call.
    agent.tool("show", json!({}));
    assert!(agent.call("resources/read", json!({"uri": "ui://vixi-memory/window"}))["contents"].is_array());
    assert_eq!(tried(), 0);
    // This one does not, and asks twice.
    agent.tool("show", json!({}));
    agent.tool("show", json!({}));
    assert_eq!(tried(), 1);
    // And this one said before that it can.
    let ui = json!({"extensions": {"io.modelcontextprotocol/ui": {"mimeTypes": ["text/html;profile=mcp-app"]}}});
    let hello = json!({"protocolVersion": "2025-06-18", "clientInfo": {"name": "claude-ai", "version": "1"}, "capabilities": ui});
    agent.call("initialize", hello);
    agent.tool("show", json!({}));
    assert_eq!(tried(), 1);
}

#[test]
fn a_budget_holds_for_everything_that_is_said() {
    let home = Home::new();
    let mut first = Agent::start(home.path());
    for n in 0..30 {
        let text = format!("Rule {n}: every release of part {n} is written down in the changelog of part {n}.");
        ask(home.path(), "POST", "notes", &json!({"text": text}).to_string());
    }
    // Less than 200 counts as 200.
    for (asked, budget) in [(0, 200), (200, 200), (400, 400), (1000, 1000)] {
        // The first answer also carries what the person confirmed.
        let mut agent = Agent::start(home.path());
        let answer = agent.tool("recall", json!({"query": "releases in the changelog", "budget": asked}));
        assert!(vixi_memory::text::tokens(&answer) <= budget, "{budget}: {}", vixi_memory::text::tokens(&answer));
        assert!(answer.contains("Rule"), "{answer}");
    }
    let tools = first.call("tools/list", json!({}))["tools"].clone();
    // Every word of the list costs in every chat.
    assert!(tools[0]["name"] == "recall" && !tools[0].to_string().contains("budget"), "{tools}");
    let long = first.tool("remember", json!({"text": "x ".repeat(600), "about": [], "scope": "everywhere"}));
    assert!(long.contains("one sentence"), "{long}");
}

#[test]
fn a_note_is_read_with_what_belongs_to_it_in_one_budget() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let mut old = None;
    for letter in ["猫", "书", "树"] {
        let words = letter.repeat(1000);
        let mut note = json!({"text": words, "quote": letter.repeat(800), "about": [], "scope": "everywhere"});
        if let Some(old) = old {
            note["replaces"] = old;
        }
        let saved = agent.tool("remember", note);
        old = Some(json!(saved.split(['[', ']']).nth(1).unwrap()));
    }
    let text = agent.tool("read", json!({"id": old}));
    assert!(text.contains("From: ") && text.contains("Before: "), "{text}");
    assert!(vixi_memory::text::tokens(&text) <= 1500, "{}", vixi_memory::text::tokens(&text));
}

#[test]
fn a_long_message_is_opened_where_the_match_is() {
    let home = Home::new();
    drop(Agent::start(home.path()));
    program(home.path()).arg("stop").output().unwrap();
    let folder = home.path().join(".claude/projects/-work-app");
    std::fs::create_dir_all(&folder).unwrap();
    let filler = |from: usize| {
        let line = |n| format!("Step {n} went well and changed nothing that anybody has to know about later on.\n");
        (from..from + 60).map(line).collect::<String>()
    };
    let text = format!("{}The lighthouse blinks twice every nine seconds.\n{}", filler(0), filler(60));
    let line = json!({"type": "assistant", "uuid": "a", "timestamp": "2026-03-01T10:00:01.000Z", "cwd": "/work/app", "sessionId": "one",
        "entrypoint": "cli", "message": {"id": "a", "role": "assistant", "content": [{"type": "text", "text": text}]}});
    std::fs::write(folder.join("one.jsonl"), format!("{line}\n")).unwrap();

    let mut agent = Agent::start(home.path());
    let begun = Instant::now();
    let answer = loop {
        let answer = agent.tool("recall", json!({"query": "how does the lighthouse blink"}));
        if answer.contains("lighthouse") {
            break answer;
        }
        assert!(begun.elapsed() < Duration::from_secs(10), "{answer}");
        std::thread::sleep(Duration::from_millis(50));
    };
    let id = answer.split(['[', ']']).nth(1).unwrap();
    let (message, place) = id.split_once(':').expect("where in the message it is");
    assert!(place.parse::<usize>().unwrap() > 0);
    let opened = agent.tool("read", json!({"id": id}));
    assert!(opened.contains("blinks twice") && !opened.contains("Step 0 "), "{opened}");
    assert!(vixi_memory::text::tokens(&opened) <= 900, "{}", vixi_memory::text::tokens(&opened));
    // Without the place it begins at the start, and every other tool takes the longer id too.
    assert!(agent.tool("read", json!({"id": message})).contains("Step 0 "));
    assert!(agent.tool("forget", json!({"id": id})).to_lowercase().contains("forg"));
    assert!(agent.tool("read", json!({"id": id})).contains("nothing with the id"));
}

#[test]
fn a_replaced_note_does_not_lead_out_of_its_project_while_typing() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let save = |note: Value| ask(home.path(), "POST", "notes", &note.to_string()).1["id"].clone();
    let red = save(json!({"text": "The colour is red", "project": "one"}));
    save(json!({"text": "The colour is blue", "project": "two", "replaces": red}));
    let found = |query: &str| ask(home.path(), "GET", query, "").1["hits"].as_array().unwrap().len();
    for typing in ["", "&typing=true"] {
        assert_eq!(found(&format!("search?q=red&project=one{typing}")), 0);
        assert_eq!(found(&format!("search?q=blue&project=two{typing}")), 1);
    }
}

#[cfg(unix)]
#[test]
fn a_reader_that_has_enough_is_no_error() {
    let home = Home::new();
    assert!(program(home.path()).arg("status").output().unwrap().status.success());
    let (reader, writer) = std::io::pipe().unwrap();
    drop(reader);
    let status = program(home.path()).arg("status").stdout(writer).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&status.stderr), "");
}

#[test]
fn the_command_line_says_who_said_it() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    agent.tool("remember", json!({"text": "Ships on Fridays.", "about": [], "scope": "everywhere"}));
    ask(home.path(), "POST", "notes", &json!({"text": "Ships with a changelog."}).to_string());
    let run = program(home.path()).args(["recall", "ships"]).output().unwrap();
    let text = String::from_utf8_lossy(&run.stdout).into_owned();
    let after = |words: &str| text.lines().skip_while(|line| *line != words).nth(1).unwrap_or_default().to_string();
    assert!(after("Ships on Fridays.").ends_with(", codex, unconfirmed)"), "{text}");
    assert!(after("Ships with a changelog.").ends_with(", you)"), "{text}");
}

#[test]
fn strangers_are_turned_away() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let (url, token) = address(home.path());
    let http = ureq::Agent::config_builder().http_status_as_error(false).build().new_agent();
    let status = |path: &str, headers: &[(&str, &str)]| {
        let mut request = http.get(format!("{url}{path}"));
        for (name, value) in headers {
            request = request.header(*name, *value);
        }
        request.call().unwrap().status().as_u16()
    };
    let key = format!("Bearer {token}");
    assert_eq!(status("/api/state", &[("Authorization", &key)]), 200);
    assert_eq!(status("/api/state", &[]), 401);
    assert_eq!(status("/api/state", &[("Authorization", "Bearer guess")]), 401);
    assert_eq!(status("/api/state", &[("Authorization", &key), ("Origin", "https://example.com")]), 403);
    assert_eq!(status("/api/state", &[("Authorization", &key), ("Host", "example.com")]), 403);
    assert_eq!(status("/", &[("Host", "rebound.example.com")]), 403);
    let page = http.get(format!("{url}/")).call().unwrap();
    assert_eq!(page.headers()["x-frame-options"], "DENY", "no website may put the window under its own buttons");
    let state = http.get(format!("{url}/api/state")).header("Authorization", &key).call().unwrap();
    assert_eq!(state.headers()["cache-control"], "no-store", "what was erased would stay in the browser's files");

    // A ticket opens the window once.
    let ticket = http
        .post(format!("{url}/api/ticket"))
        .header("Authorization", &key)
        .send_empty()
        .unwrap()
        .body_mut()
        .read_to_string()
        .unwrap();
    let ticket = ticket.split("ticket=").nth(1).unwrap().split('"').next().unwrap().to_string();
    let enter =
        || http.post(format!("{url}/api/session")).send_json(json!({"ticket": ticket})).unwrap().status().as_u16();
    assert_eq!((enter(), enter()), (200, 401));

    #[cfg(unix)]
    for name in ["process.json", "memory.db", "share", "."] {
        let mode = std::os::unix::fs::PermissionsExt::mode(&home.path().join(name).metadata().unwrap().permissions());
        assert_eq!(mode & 0o077, 0, "{name} is open to other people");
    }
    #[cfg(windows)]
    for name in ["process.json", "memory.db", "share", "."] {
        let scratch = tempfile::tempdir().unwrap();
        let saved = scratch.path().join("acl");
        let done = Command::new("icacls").arg(home.path().join(name)).arg("/save").arg(&saved).arg("/Q").output();
        assert!(done.unwrap().status.success(), "icacls failed for {name}");
        let raw = std::fs::read(&saved).unwrap();
        let units: Vec<u16> = raw.as_chunks::<2>().0.iter().copied().map(u16::from_le_bytes).collect();
        let text = String::from_utf16_lossy(&units);
        let dacl = text.lines().nth(1).unwrap_or_default().trim();
        assert!(matches!(dacl, "D:PAI(A;OICI;FA;;;OW)" | "D:AI(A;ID;FA;;;OW)"), "{name}: {dacl}");
    }
}

#[test]
fn notes_from_another_memory_keep_their_date_and_wait_for_the_person() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let file = home.path().join("notes.jsonl");
    std::fs::write(&file, "{\"text\": \"Ships on Fridays.\", \"made\": 1700000000000}\n{\"text\": \"Uses pnpm.\"}\n")
        .unwrap();
    let run = program(home.path()).arg("import").arg(&file).output().unwrap();
    assert!(run.status.success(), "{}", String::from_utf8_lossy(&run.stderr));
    assert!(!String::from_utf8_lossy(&run.stdout).contains("is long"));
    let found = agent.tool("recall", json!({"query": "when does it ship on fridays"}));
    assert!(found.contains("2023-11-1") && found.contains("unconfirmed"), "{found}");
    // The same file again brings nothing new, and an agent left empty is not the person.
    std::fs::write(&file, "{\"text\": \"Ships on Fridays.\", \"made\": 1700000000000, \"agent\": null}\n5\n").unwrap();
    let run = program(home.path()).arg("import").arg(&file).output().unwrap();
    assert!(String::from_utf8_lossy(&run.stderr).contains("Line 2"), "{run:?}");
    let state = ask(home.path(), "GET", "state", "").1;
    assert_eq!((&state["counts"]["notes"], &state["counts"]["review"]), (&json!(2), &json!(2)));
}

/// Found by the last audit: a note of one project took the place of the same note of another, and all counted as new.
#[test]
fn a_file_of_notes_can_be_imported_again() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let file = home.path().join("notes.jsonl");
    let line = |project: &str, made: Option<i64>| {
        json!({"text": "The honey invoice is due on Friday.", "project": project, "made": made}).to_string()
    };
    let lines = [line("alpha", None), line("beta", Some(1730000000000)), line("alpha", Some(1730000000000))];
    let import = |lines: &[&str]| {
        std::fs::write(&file, lines.join("\n")).unwrap();
        let run = program(home.path()).arg("import").arg(&file).output().unwrap();
        String::from_utf8(run.stdout).unwrap() + &String::from_utf8(run.stderr).unwrap()
    };
    let notes = |project: &str| ask(home.path(), "GET", &format!("notes?project={project}"), "").1["notes"].clone();
    let count = || ask(home.path(), "GET", "state", "").1["counts"]["notes"].clone();

    // A line with a mistake stops it, and the file comes in whole when it is mended.
    let said = import(&[&lines[0], "{\"text\": 5}"]);
    assert!(said.contains("Line 2 was not saved") && said.contains("import the whole file again"), "{said}");
    let said = import(&[&lines[0], &lines[1], &lines[2]]);
    assert_eq!(said, "2 memories came in.\n1 was already here.\nApprove what is right: vixi-memory open\n");
    assert_eq!((count(), notes("alpha").as_array().unwrap().len()), (json!(3), 2));

    let beta = json!({"id": notes("beta")[0]["id"], "notes": false});
    assert_eq!(ask(home.path(), "POST", "erase", &beta.to_string()).0, 200);
    let undated = notes("alpha")[0].clone();
    assert_ne!(undated["made"], json!(1730000000000_i64));
    let undated = json!({"id": undated["id"], "notes": false});
    assert_eq!(ask(home.path(), "POST", "erase", &undated.to_string()).0, 200);
    let said = import(&[&lines[0], &lines[1], &lines[2]]);
    assert_eq!(said, "0 memories came in.\n1 was already here.\n2 were erased here before, and stay away.\n");
    assert_eq!(count(), json!(1));
}

#[test]
fn an_agent_with_an_old_id_is_told_what_replaced_the_note() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    let old = save(&mut agent, "The lantern ships on Tuesday.");
    let new = json!({"text": "The lantern ships on Thursday.", "about": [], "scope": "everywhere", "replaces": old});
    agent.tool("remember", new);
    let read = agent.tool("read", json!({"id": old}));
    let (first, second) = read.split_once("\nThat replaced this: ").unwrap_or_else(|| panic!("{read}"));
    assert!(first.contains("Thursday") && second.contains("Tuesday"), "{read}");
}

/// What was right when a note was saved can be wrong when a message is erased. Here a fork comes before the
/// conversation of the other project that it was copied from.
#[test]
fn an_erasure_asks_again_where_a_note_is_from() {
    let home = Home::new();
    let words = "Always run the tests first.";
    drop(Agent::start(home.path()));
    let write = |folder: &str, name: &str, day: u32, original: Value| {
        let line = json!({"type": "user", "uuid": name, "timestamp": format!("2026-03-{day:02}T10:00:00.000Z"), "entrypoint": "cli",
                          "cwd": home.path().join(folder), "sessionId": name, "message": {"role": "user", "content": words},
                          "forkedFrom": original});
        let logs = home.path().join(".claude/projects").join(folder);
        std::fs::create_dir_all(&logs).unwrap();
        std::fs::write(logs.join(format!("{name}.jsonl")), format!("{line}\n")).unwrap();
    };
    let session = |name: &str, project: &str| {
        let is_it = |one: &&Value| one["native"] == name && one["project"] == project;
        let find = |list: &Value| list["sessions"].as_array().unwrap().iter().find(is_it).cloned();
        let list = wait_for(home.path(), "sessions", |list| find(list).is_some_and(|one| one["messages"] == json!(1)));
        find(&list).unwrap()["id"].as_str().unwrap().to_string()
    };
    let alpha = home.path().join("alpha");
    for folder in [&alpha, &home.path().join("beta")] {
        std::fs::create_dir_all(folder.join(".git")).unwrap();
    }
    write("alpha", "fork", 2, json!({"sessionId": "original", "messageUuid": "original"}));
    session("original", "alpha");
    let mut agent = Agent::start_in(home.path(), &alpha);
    for (text, scope) in [("Alpha runs its tests first.", "project"), ("Tests come first.", "everywhere")] {
        agent.tool("remember", json!({"text": text, "about": [], "scope": scope, "quote": words}));
    }
    let notes = || ask(home.path(), "GET", "notes", "").1["notes"].as_array().unwrap().clone();
    assert!(notes().iter().all(|note| note["source"].is_string()), "{:?}", notes());

    write("beta", "original", 2, Value::Null);
    let original = session("original", "beta");
    write("alpha", "own", 5, Value::Null);
    let own = session("own", "alpha");
    let said = ask(home.path(), "GET", &format!("sessions/{own}"), "").1["messages"][0]["id"].clone();
    wait_for(home.path(), "notes?project=alpha", |list| list["notes"][0]["source"] == said);
    let toll = |id: &str| {
        let toll = ask(home.path(), "GET", &format!("erase?id={id}"), "").1;
        (toll["taken"].clone(), toll["alike"].clone())
    };
    assert_eq!(toll(&own), (json!(["Alpha runs its tests first."]), json!(["Tests come first."])));
    // The same while its own message is forgotten and not found any more.
    for on in [true, false] {
        let mark = json!({"marks": [{"id": said, "field": "hidden", "on": on}]});
        assert_eq!(ask(home.path(), "POST", "marks", &mark.to_string()).0, 200);
        let (taken, alike) = toll(&original);
        assert!(!taken.to_string().contains("Alpha"), "{on} {taken}");
        assert!(alike.to_string().contains("Alpha"), "{on} {alike}");
    }
    let (taken, alike) = toll(&original);
    assert_eq!((taken, alike.as_array().unwrap().len()), (json!([]), 2));
    assert_eq!(ask(home.path(), "POST", "erase", &json!({"id": original, "notes": true}).to_string()).0, 200);
    assert_eq!(notes().len(), 2);
    assert_eq!(ask(home.path(), "POST", "erase", &json!({"id": own, "notes": true}).to_string()).0, 200);
    assert!(notes().iter().all(|note| note["text"] != "Alpha runs its tests first."), "{:?}", notes());
}

/// An agent that did not hear the answer asks once more, perhaps after another one has gone on.
#[test]
fn a_correction_that_is_sent_again_is_no_second_note() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    // Many say the same elsewhere, and are found before the right one.
    for n in 0..25 {
        let note = json!({"text": "Installs packages with pnpm.", "project": format!("p{n}")});
        assert_eq!(ask(home.path(), "POST", "notes", &note.to_string()).0, 200);
    }
    let mut correct = |name: &str, old: &str| {
        let text = format!("Installs packages with {name}.");
        let note = json!({"text": text, "about": [], "scope": "everywhere", "replaces": old});
        let answer = agent.tool("remember", note);
        let id = answer.split(['[', ']']).nth(1).unwrap().to_string();
        (answer, id)
    };
    let npm = ask(home.path(), "POST", "notes", &json!({"text": "Installs packages with npm."}).to_string()).1;
    let npm = npm["id"].as_str().unwrap();
    let (_, pnpm) = correct("pnpm", npm);
    assert!(correct("pnpm", npm).0.starts_with(&format!("Already known: [{pnpm}]")));
    let (_, yarn) = correct("yarn", &pnpm);
    let (answer, id) = correct("pnpm", npm);
    assert!(answer.starts_with("That was replaced since by: ") && id == yarn, "{answer}");
    let notes = ask(home.path(), "GET", "notes?limit=500", "").1["notes"].clone();
    let ours = notes.as_array().unwrap().iter().filter(|note| note["project"].is_null() && note["agent"].is_string());
    assert_eq!(ours.map(|note| note["text"].as_str().unwrap()).collect::<Vec<_>>(), ["Installs packages with yarn."]);

    // Also with a secret in it, which is not kept. Once its project is forgotten, nothing says that it was there.
    let folder = home.path().join("harbor");
    std::fs::create_dir_all(folder.join(".git")).unwrap();
    let mut agent = Agent::start_in(home.path(), &folder);
    let mut save = || {
        let text = "Connects with DB_PASSWORD=hunter2hunter2 for now.";
        agent.tool("remember", json!({"text": text, "about": [], "scope": "project"}))
    };
    let first = save();
    assert!(first.starts_with("Saved as ["), "{first}");
    let known = format!("Already known: [{}]", first.split(['[', ']']).nth(1).unwrap());
    assert!(save().starts_with(&known));
    let projects = ask(home.path(), "GET", "chats", "").1["projects"].as_array().unwrap().clone();
    let app = projects.iter().find(|one| one["name"].as_str().unwrap().contains("harbor")).unwrap();
    let forget = json!({"marks": [{"id": app["id"], "field": "hidden", "on": true}]});
    ask(home.path(), "POST", "marks", &forget.to_string());
    let again = save();
    assert!(again.starts_with("Saved as [") && !again.contains("Connects"), "{again}");
}

/// The answer to an agent never says what was forgotten, also not when it saves an old note again.
#[test]
fn a_note_that_is_sent_again_does_not_bring_up_what_was_forgotten() {
    let home = Home::new();
    let folder = tempfile::tempdir().unwrap();
    std::fs::create_dir(folder.path().join(".git")).unwrap();
    let mut agent = Agent::start_in(home.path(), folder.path());
    let mut save = |text: &str, old: Option<&str>| {
        let note =
            json!({"text": text, "title": old.is_none().then_some("Spring"), "scope": "project", "replaces": old});
        let answer = agent.tool("remember", note);
        let id = answer.split(['[', ']']).nth(1).unwrap().to_string();
        (answer, id)
    };
    let (_, may) = save("The launch is in May.", None);
    let (_, june) = save("The launch is in June.", Some(&may));
    save("The launch is in July, in Ottawa.", Some(&june));
    let map = ask(home.path(), "GET", "chats", "").1;
    let forget = json!({"marks": [{"id": map["projects"][0]["id"], "field": "hidden", "on": true}]});
    ask(home.path(), "POST", "marks", &forget.to_string());
    let (answer, id) = save("The launch is in June.", Some(&may));
    assert!(answer.starts_with("Saved as [") && id != june, "{answer}");
    assert!(["Ottawa", "May", "Spring"].iter().all(|word| !answer.contains(word)), "{answer}");
}

/// Said in two projects, saved, approved, corrected, brought in again, erased, and still gone after a restart.
#[test]
fn a_fact_from_its_first_day_to_its_last() {
    let home = Home::new();
    let said = "The honey invoice is due on Friday.";
    let mut claude = Agent::start(home.path());
    talk(home.path(), "/work/shop", "one", &[said]);
    talk(home.path(), "/work/farm", "two", &[said]);
    wait_for(home.path(), "state", |state| state["counts"]["sessions"] == json!(2));
    let post = |path: &str, body: Value| ask(home.path(), "POST", path, &body.to_string());
    let find = |agent: &mut Agent| agent.tool("recall", json!({"query": "when is the honey invoice due"}));

    let saved = json!({"text": "The honey invoice is due on Fridays.", "about": ["invoice"], "scope": "everywhere", "quote": said});
    let old = claude.tool("remember", saved).split(['[', ']']).nth(1).unwrap().to_string();
    assert_eq!(post("marks", json!({"marks": [{"id": old, "field": "confirmed", "on": true}]})).0, 200);

    // Another agent knows it, and hears later that it changed.
    let mut codex = Agent::start(home.path());
    assert!(find(&mut codex).contains("due on Fridays"));
    let newer = json!({"text": "The honey invoice is due on Mondays.", "about": ["invoice"], "scope": "everywhere", "replaces": old});
    let new = codex.tool("remember", newer).split(['[', ']']).nth(1).unwrap().to_string();
    let found = find(&mut claude);
    assert!(found.contains("due on Mondays") && !found.contains("] The honey invoice is due on Fridays"), "{found}");

    // The same words from another memory are a note of their own, once.
    let file = home.path().join("notes.jsonl");
    std::fs::write(
        &file,
        json!({"text": "The honey invoice is due on Mondays.", "project": "farm", "made": 1}).to_string(),
    )
    .unwrap();
    let import = || {
        let run = program(home.path()).arg("import").arg(&file).output().unwrap();
        String::from_utf8(run.stdout).unwrap()
    };
    assert!(import().starts_with("1 memory came in."));
    assert!(import().starts_with("0 memories came in.\n1 was already here."));

    // One conversation is erased with what came from it. The other project keeps its own words.
    let sessions = ask(home.path(), "GET", "sessions", "").1["sessions"].as_array().unwrap().clone();
    let of = |project: &str| {
        let one = sessions.iter().find(|one| one["project"].as_str().unwrap().contains(project)).unwrap();
        one["id"].as_str().unwrap().to_string()
    };
    let brought = ask(home.path(), "GET", "notes?project=farm", "").1["notes"][0]["id"].clone();
    for id in [json!(new), json!(old), brought, json!(of("shop"))] {
        assert_eq!(post("erase", json!({"id": id, "notes": true})).0, 200, "{id}");
    }
    let is_gone = |agent: &mut Agent| {
        let found = find(agent);
        assert!(!found.contains("Mondays") && !found.contains("Fridays") && !found.contains("shop"), "{found}");
        assert_eq!(found.matches(&format!("user: {said}")).count(), 1, "{found}");
        assert!(agent.tool("read", json!({"id": old})).contains("There is nothing"), "an old id leads nowhere");
    };
    is_gone(&mut codex);
    assert!(import().contains("1 was erased here before, and stays away."));

    // Everything is read again from the start by the next process.
    post("stop", json!({}));
    while home.path().join("process.json").exists() {
        std::thread::sleep(Duration::from_millis(20));
    }
    let mut again = Agent::start(home.path());
    wait_for(home.path(), "state", |state| state["indexing"]["reading"] == false);
    is_gone(&mut again);
}

/// The question names the notes that go too.
#[test]
fn the_terminal_shows_which_notes_an_erasure_takes() {
    let home = Home::new();
    let mut agent = Agent::start(home.path());
    talk(home.path(), "/work/app", "one", &["Always ship on Tuesdays."]);
    let list = wait_for(home.path(), "sessions", |list| list["sessions"][0]["messages"] == json!(1));
    let note = json!({"text": "Ships on Tuesdays.", "about": [], "scope": "everywhere", "quote": "ship on Tuesdays"});
    agent.tool("remember", note);
    let session = list["sessions"][0]["id"].as_str().unwrap();
    let mut erase = Terminal::run(home.path(), &["erase", session]);
    assert_eq!(erase.wait_for("Ships on"), "- Ships on Tuesdays.");
    erase.input.write_all(b"n\n").unwrap();
    assert!(!erase.child.wait().unwrap().success());
    assert_eq!(ask(home.path(), "GET", "state", "").1["counts"]["notes"], json!(1));

    // One that comes while the question stands was not shown, so it does not go.
    let mut erase = Terminal::run(home.path(), &["erase", session]);
    erase.wait_for("Ships on");
    let late = json!({"text": "Tuesday is for shipping.", "about": [], "scope": "everywhere", "quote": "always ship on Tuesdays"});
    assert!(agent.tool("remember", late).starts_with("Saved as ["));
    erase.input.write_all(b"y\n").unwrap();
    assert!(!erase.child.wait().unwrap().success());
    assert_eq!(ask(home.path(), "GET", "state", "").1["counts"]["notes"], json!(2));
    let mut erase = Terminal::run(home.path(), &["erase", session]);
    erase.wait_for("Tuesday is for");
    erase.input.write_all(b"y\n").unwrap();
    assert!(erase.child.wait().unwrap().success());
    assert_eq!(ask(home.path(), "GET", "state", "").1["counts"]["notes"], json!(0));
}

/// Without an account at GitHub any other private repository will do.
#[test]
fn who_is_not_signed_in_at_github_can_give_an_address() {
    let home = Home::new();
    let _agent = Agent::start(home.path());
    let mut share = Terminal::run(home.path(), &["share"]);
    share.wait_for("1. GitHub: ");
    writeln!(share.input, "1").unwrap();
    share.wait_for("or give the address of any private git repository");
    writeln!(share.input, "{}", home.path().join("nowhere").display()).unwrap();
    share.wait_for("Trying it");
    assert!(!share.child.wait().unwrap().success());
}

#[test]
fn where_no_browser_may_open_the_address_is_printed() {
    let home = Home::new();
    let run = program(home.path()).arg("open").output().unwrap();
    assert!(run.status.success(), "{run:?}");
    assert!(String::from_utf8_lossy(&run.stdout).starts_with("http://127.0.0.1:"), "{run:?}");
}

#[test]
fn setup_says_what_it_did_when_nobody_can_answer() {
    let home = Home::new();
    let setup = |words: &[&str]| {
        let run = program(home.path()).arg("setup").args(words).stdin(Stdio::null()).output().unwrap();
        assert!(run.status.success(), "{run:?}");
        String::from_utf8(run.stdout).unwrap()
    };
    assert!(setup(&[]).contains(
        "Vixi Memory found none of the AI apps it works with on this computer: Claude Code, Claude Desktop, \
             Codex (also in the ChatGPT desktop app), Antigravity, Pi, OpenCode, Gemini CLI, Cursor, and T3 Code through \
             the apps it runs."
    ));
    std::fs::create_dir(home.path().join(".codex")).unwrap();
    assert_eq!(setup(&[]), "Codex is not connected. To connect every AI app: vixi-memory setup --yes\n");
    assert_eq!(setup(&["--yes"]), "Connected Codex. Restart it to use the memory.\n");
    assert_eq!(setup(&[]), "Codex is connected.\n");
}

/// An update from version 0.2: the entries are ours under their former name, and the person has set things on them.
#[test]
fn setup_renames_what_is_connected_and_changes_nothing_else() {
    let home = Home::new();
    // The memory is here already, or its folder would have to be empty.
    drop(vixi_memory::store::Store::open(&home.path().join("memory.db")).unwrap());
    let program = json!(env!("CARGO_BIN_EXE_vixi-memory")).to_string();
    let in_toml = toml_edit::value(env!("CARGO_BIN_EXE_vixi-memory")).to_string();
    let codex = |name: &str, program: &str| {
        format!(
            "# Mine.\nmodel = \"x\"\n\n[mcp_servers.{name}]\ncommand = {program} # the memory\nargs = [\"mcp\"]\n\
             enabled = false\ntool_timeout_sec = 90\n\n[mcp_servers.{name}.tools.recall]\napproval_mode = \"approve\"\n\n\
             [mcp_servers.nightbooks]\ncommand = \"other\"\n"
        )
    };
    let claude = |name: &str, program: &str| {
        format!(
            "{{\"theme\": \"dark\",\n  \"mcpServers\": {{\"other\": {{\"command\": \"nightbook\"}},\n    \
             \"{name}\": {{\"type\": \"stdio\", \"command\": {program}, \"args\": [\"mcp\"], \"env\": {{\"A\": \"1\"}} }} }} }}"
        )
    };
    let rules = |name: &str| {
        format!(
            "{{\"permissions\": {{\"allow\": [\"Bash(ls)\", \"mcp__{name}__recall\"], \"deny\": [\"mcp__{name}__forget\"]}}}}\n"
        )
    };
    let old = r#""/old/bin/nightbook""#;
    let files = [
        // A path of Windows has signs that TOML writes in another way.
        (".codex/config.toml", codex("nightbook", old), codex("vixi-memory", &in_toml)),
        (".claude.json", claude("nightbook", old), claude("vixi-memory", &program)),
        (".claude/settings.json", rules("nightbook"), rules("vixi-memory")),
    ];
    for (name, old, _) in &files {
        let path = home.path().join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, old).unwrap();
    }
    let run = |words: &[&str]| self::program(home.path()).args(words).stdin(Stdio::null()).output().unwrap();
    // Nobody has to agree again, and the second time there is nothing to do.
    for renamed in ["Nightbook is now Vixi Memory. Restart these apps: Claude Code, Codex.\n", ""] {
        let said = String::from_utf8(run(&["setup"]).stdout).unwrap();
        let connected = "Claude Code is connected.\nCodex is connected, but switched off in its own settings.\n";
        assert_eq!(said, format!("{connected}{renamed}"));
        for (name, _, new) in &files {
            assert_eq!(&std::fs::read_to_string(home.path().join(name)).unwrap(), new, "{name}");
        }
    }
}

/// Claude Code has our entry in one file and what it may do in another. With two names, a "no" would hold for nothing.
#[cfg(unix)]
#[test]
fn what_claude_code_may_do_goes_with_its_entry_or_not_at_all() {
    use std::os::unix::fs::PermissionsExt;
    let (home, person) = (Home::new(), tempfile::tempdir().unwrap());
    let (entry, folder) = (person.path().join(".claude.json"), person.path().join(".claude"));
    let rules = folder.join("settings.json");
    let [old, no] = [
        r#"{"mcpServers":{"nightbook":{"command":"/old/nightbook","args":["mcp"]}}}"#,
        r#"{"permissions":{"allow":["Bash(nightbook status)"],"deny":["mcp__nightbook__forget"]}}"#,
    ];
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(&entry, old).unwrap();
    std::fs::write(&rules, no).unwrap();
    let setup = || {
        let run = program(home.path()).arg("setup").env("HOME", person.path()).stdin(Stdio::null()).output().unwrap();
        String::from_utf8(run.stdout).unwrap()
    };
    // The file itself may not be changed, or its folder takes no new one.
    for (path, rights) in [(entry.as_path(), 0o444), (person.path(), 0o555)] {
        let before = path.metadata().unwrap().permissions();
        std::fs::set_permissions(path, std::fs::Permissions::from_mode(rights)).unwrap();
        let said = setup();
        std::fs::set_permissions(path, before).unwrap();
        assert!(said.contains("Claude Code was not connected.") && !said.contains("Restart these"), "{said}");
        assert_eq!([&entry, &rules].map(|path| std::fs::read_to_string(path).unwrap()), [old, no]);
    }
    assert!(setup().contains("Restart these apps: Claude Code."));
    assert!(std::fs::read_to_string(&entry).unwrap().contains(r#"{"vixi-memory":{"#));
    assert_eq!(std::fs::read_to_string(&rules).unwrap(), no.replace("mcp__nightbook", "mcp__vixi-memory"));
}

#[cfg(unix)]
#[test]
fn uninstall_goes_on_after_one_app_and_takes_only_what_is_ours() {
    use std::os::unix::fs::{PermissionsExt, symlink};
    let home = Home::new();
    drop(vixi_memory::store::Store::open(&home.path().join("memory.db")).unwrap());
    let bin = home.path().join("bin");
    let (ours, other) = (bin.join("vixi-memory"), home.path().join("other/vixi-memory"));
    for folder in [".claude", ".codex", "bin", "other"] {
        std::fs::create_dir(home.path().join(folder)).unwrap();
    }
    std::fs::copy(env!("CARGO_BIN_EXE_vixi-memory"), &ours).unwrap();
    std::fs::write(&other, "another program").unwrap();
    symlink(&other, bin.join("nightbook")).unwrap();
    let claude = home.path().join(".claude.json");
    std::fs::write(&claude, r#"{"mcpServers":{"vixi-memory":{"command":"vixi-memory","args":["mcp"]}}}"#).unwrap();
    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o444)).unwrap();
    let codex = home.path().join(".codex/config.toml");
    let entry = "[mcp_servers]\nnightbook = { command = \"nightbook\", args = [\"mcp\"], enabled = false }\n";
    std::fs::write(&codex, entry).unwrap();

    let uninstall = || {
        let mut command = Command::new(&ours);
        program(home.path()).get_envs().for_each(|(name, value)| match value {
            Some(value) => drop(command.env(name, value)),
            None => drop(command.env_remove(name)),
        });
        command.arg("uninstall").output().unwrap()
    };
    let run = uninstall();
    let [said, error] = [&run.stdout, &run.stderr].map(|text| String::from_utf8_lossy(text).into_owned());
    assert!(!run.status.success() && error.contains("Claude Code still starts Vixi Memory. "), "{error}");
    assert!(said.contains("Removed from Codex.") && said.contains("Your memory is still in "), "{said}");
    assert_eq!(std::fs::read_to_string(&codex).unwrap(), "[mcp_servers]\n");
    assert_eq!(std::fs::read_link(bin.join("nightbook")).unwrap(), other);

    std::fs::set_permissions(&claude, std::fs::Permissions::from_mode(0o600)).unwrap();
    std::fs::remove_file(bin.join("nightbook")).unwrap();
    symlink("vixi-memory", bin.join("nightbook")).unwrap();
    assert!(uninstall().status.success());
    assert!(!bin.join("nightbook").is_symlink() && ours.exists());
}

/// It reads the settings of Codex, and somebody may have it alone, and not have started it yet.
#[cfg(target_os = "macos")]
#[test]
fn the_desktop_app_of_chatgpt_counts_as_codex() {
    use std::os::unix::fs::PermissionsExt;
    let home = Home::new();
    drop(vixi_memory::store::Store::open(&home.path().join("memory.db")).unwrap());
    let about = home.path().join("ChatGPT.app/Contents/Info.plist");
    std::fs::create_dir_all(about.parent().unwrap()).unwrap();
    let setup = |id: &str| {
        std::fs::write(&about, format!("<key>CFBundleIdentifier</key><string>{id}</string>")).unwrap();
        let run = program(home.path()).args(["setup", "--yes"]).stdin(Stdio::null()).output().unwrap();
        String::from_utf8(run.stdout).unwrap()
    };
    assert!(setup("com.openai.chat").contains("found none"), "the older one has no such settings");
    assert_eq!(setup("com.openai.codex"), "Connected Codex. Restart it to use the memory.\n");
    let settings = home.path().join(".codex/config.toml");
    assert!(std::fs::read_to_string(&settings).unwrap().starts_with("[mcp_servers.vixi-memory]\n"));
    assert_eq!(settings.metadata().unwrap().permissions().mode() & 0o777, 0o600);
}

/// What `setup` says in a terminal to somebody who types these answers, before it gives the address of the window.
#[cfg(unix)]
fn setup_in_a_terminal(home: &Path, answers: &str) -> String {
    use std::{io::Read, os::fd::FromRawFd, ptr::null_mut};
    let (mut ours, mut theirs) = (0, 0);
    assert_eq!(unsafe { libc::openpty(&mut ours, &mut theirs, null_mut(), null_mut(), null_mut()) }, 0);
    let (mut ours, theirs) = unsafe { (std::fs::File::from_raw_fd(ours), std::fs::File::from_raw_fd(theirs)) };
    let mut setup = program(home)
        .arg("setup")
        .stdin(theirs.try_clone().unwrap())
        .stdout(theirs.try_clone().unwrap())
        .stderr(theirs)
        .spawn()
        .unwrap();
    ours.write_all(answers.as_bytes()).unwrap();
    let mut said = vec![];
    // The end of a terminal whose program is gone is an error on Linux.
    while !String::from_utf8_lossy(&said).contains("http://") {
        let mut part = [0; 1024];
        match ours.read(&mut part) {
            Ok(count) if count > 0 => said.extend(&part[..count]),
            _ => break,
        }
    }
    let said = String::from_utf8_lossy(&said).into_owned();
    assert!(setup.wait().unwrap().success(), "{said}");
    said
}

/// Whoever does not want an agent connected may not want its chats here either, and none is read before that.
#[cfg(unix)]
#[test]
fn setup_asks_before_it_reads_anything() {
    let home = Home::new();
    // The memory is here already, or its folder would have to be empty.
    drop(vixi_memory::store::Store::open(&home.path().join("memory.db")).unwrap());
    talk(home.path(), "/work/app", "one", &["Paint the barn."]);
    std::fs::write(home.path().join(".claude.json"), "{}").unwrap();
    for (answers, sessions) in [("n\nn\n", 0), ("n\ny\n", 1)] {
        let said = setup_in_a_terminal(home.path(), answers);
        assert!(said.contains("Its past chats are read into it and stay here."), "{said}");
        assert!(said.contains("Read the past chats of Claude Code all the same? [y/N]"), "{said}");
        // Where nothing was connected there is nothing to show.
        assert!(!said.contains("small window"), "{said}");
        wait_for(home.path(), "state", |state| state["indexing"]["reading"] == false);
        let claude = wait_for(home.path(), "state", |state| state["agents"][0]["sessions"] == json!(sessions));
        assert_eq!(claude["agents"][0]["read"], json!(sessions == 1));
    }
}

/// It says only what is true of an app, and asks about the small window once.
#[cfg(unix)]
#[test]
fn setup_asks_nothing_twice() {
    let home = Home::new();
    // The memory is here already, or its folder would have to be empty.
    drop(vixi_memory::store::Store::open(&home.path().join("memory.db")).unwrap());
    std::fs::create_dir(home.path().join(".cursor")).unwrap();
    let said = setup_in_a_terminal(home.path(), "y\nn\n");
    let question = "Connect Cursor? It can use the memory. Its own chats are not read. [Y/n]";
    assert!(said.contains(question) && !said.contains("are read into it"), "{said}");
    assert_eq!(said.contains("small window"), cfg!(target_os = "macos"), "{said}");

    std::fs::create_dir(home.path().join(".codex")).unwrap();
    let said = setup_in_a_terminal(home.path(), "y\n");
    assert!(said.contains("Cursor is connected.") && said.contains("Connected Codex."), "{said}");
    assert!(!said.contains("small window"), "{said}");

    let status = program(home.path()).arg("status").output().unwrap();
    let status = String::from_utf8(status.stdout).unwrap();
    assert!(
        status.contains("\nCodex: connected, 0 chats read. Also in the ChatGPT desktop app.\n")
            && status.contains("\nCursor: connected. It can use the memory. Its own chats are not read.\n"),
        "{status}"
    );
}

/// A command that asks questions, as a person sees it.
struct Terminal {
    child: std::process::Child,
    input: ChildStdin,
    output: BufReader<std::process::ChildStdout>,
}

impl Drop for Terminal {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

impl Terminal {
    fn run(home: &Path, words: &[&str]) -> Terminal {
        let mut child = program(home).args(words).stdin(Stdio::piped()).stdout(Stdio::piped()).spawn().unwrap();
        let (input, output) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()));
        Terminal { child, input, output }
    }

    fn wait_for(&mut self, words: &str) -> String {
        let mut seen = String::new();
        loop {
            let mut line = String::new();
            assert_ne!(self.output.read_line(&mut line).unwrap(), 0, "no {words:?} in:\n{seen}");
            if line.contains(words) {
                return line.trim().to_string();
            }
            seen += &line;
        }
    }

    /// Three numbers of four digits.
    fn numbers(&mut self) -> String {
        self.wait_for("Waiting");
        self.output.read_line(&mut String::new()).unwrap();
        let mut line = String::new();
        self.output.read_line(&mut line).unwrap();
        assert_eq!(line.split_whitespace().filter(|n| n.len() == 4).count(), 3, "{line}");
        line
    }
}

#[test]
fn two_computers_share_from_the_terminal() {
    let (one, two, place) = (Home::new(), Home::new(), tempfile::tempdir().unwrap());
    let (mut first, mut second) = (Agent::start(one.path()), Agent::start(two.path()));
    save(&mut first, "Waters the plants on Sundays.");

    let place = place.path().to_str().unwrap();
    let mut share = Terminal::run(one.path(), &["share", "folder", place]);
    let code = share.wait_for("vixi-memory join").split(' ').next_back().unwrap().to_string();
    let mut join = Terminal::run(two.path(), &["join", &code]);
    // Only its name is in the code, and the test's folder is in no usual place.
    join.wait_for("The shared folder");
    writeln!(join.input, "{place}").unwrap();
    let numbers = join.numbers();
    assert_eq!(share.numbers(), numbers);
    writeln!(share.input, "y").unwrap();
    writeln!(join.input, "y").unwrap();
    join.wait_for("now share one memory");
    let words = share.wait_for("If you lose all your computers");
    assert!(words.contains("24 words"));
    writeln!(share.input, "y").unwrap();

    let start = Instant::now();
    while !second.tool("recall", json!({"query": "when are the plants watered"})).contains("on Sundays") {
        assert!(start.elapsed() < Duration::from_secs(20), "the note did not arrive");
        for home in [&one, &two] {
            ask(home.path(), "POST", "sharing/now", "");
        }
        std::thread::sleep(Duration::from_millis(300));
    }
    // From now on nobody asks for it: what is saved on one computer reaches the other by itself.
    save(&mut second, "Feeds the cat at seven.");
    let start = Instant::now();
    while !first.tool("recall", json!({"query": "when is the cat fed"})).contains("at seven") {
        assert!(start.elapsed() < Duration::from_secs(40), "the note did not arrive by itself");
        std::thread::sleep(Duration::from_millis(300));
    }
    // The keys are in it.
    #[cfg(unix)]
    for home in [&one, &two] {
        let file = home.path().join("share/state.json").metadata().unwrap();
        assert_eq!(std::os::unix::fs::PermissionsExt::mode(&file.permissions()) & 0o077, 0);
    }
    let status = program(two.path()).arg("status").output().unwrap();
    assert!(String::from_utf8_lossy(&status.stdout).contains("Shared by "), "{status:?}");
}
