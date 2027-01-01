//! Adds Vixi Memory to the settings of the AI apps on this computer, and takes it out again. Only our own entry
//! changes: every other byte of those files stays as it is, and a file we do not understand is left alone.

mod json;

use crate::home::{agent_folder, new_beside, user_folder, variable};
use anyhow::{Context, Result, bail, ensure};
use serde_json::json;
use std::{
    fs,
    io::ErrorKind,
    ops::Range,
    path::{Path, PathBuf},
    sync::Mutex,
};
use toml_edit::{Document, Item, Table};

const NAME: &str = "vixi-memory";

pub struct Agent {
    pub id: &'static str,
    pub name: &'static str,
    /// If this exists in the agent's folder, the agent is here.
    sign: &'static str,
    /// Its settings, in the same folder.
    file: &'static str,
    shape: Shape,
    pub note: Option<&'static str>,
}

/// How a settings file lists MCP servers.
enum Shape {
    /// `{"mcpServers": {"vixi-memory": {"command": …, "args": […]}}}`
    Servers,
    /// The same, with `"type": "stdio"`.
    Typed,
    /// `{"mcp": {"vixi-memory": {"type": "local", "command": […]}}}`
    OpenCode,
    /// `[mcp_servers.vixi-memory]`
    Toml,
}

pub const AGENTS: [Agent; 7] = [
    Agent { id: "claude", name: "Claude Code", sign: "", file: ".claude.json", shape: Shape::Typed, note: None },
    Agent { id: "codex", name: "Codex", sign: "", file: "config.toml", shape: Shape::Toml, note: None },
    Agent {
        id: "antigravity",
        name: "Antigravity",
        sign: "antigravity-cli",
        file: "config/mcp_config.json",
        shape: Shape::Servers,
        note: Some("This is for Antigravity by itself. In T3 Code, add Vixi Memory under Settings, Tools."),
    },
    Agent { id: "pi", name: "Pi", sign: "", file: "mcp.json", shape: Shape::Servers, note: None },
    Agent { id: "opencode", name: "OpenCode", sign: "", file: "opencode.json", shape: Shape::OpenCode, note: None },
    Agent {
        id: "gemini",
        name: "Gemini CLI",
        sign: "settings.json",
        file: "settings.json",
        shape: Shape::Servers,
        note: None,
    },
    Agent {
        id: "cursor",
        name: "Cursor",
        sign: "",
        file: "mcp.json",
        shape: Shape::Servers,
        note: Some("Cursor can use the memory. Its own conversations are not read yet."),
    },
];

/// The entry called `vixi-memory` in an agent's settings.
#[derive(Debug, PartialEq)]
enum Entry {
    Missing,
    /// Starts a program called `vixi-memory` with `mcp`. Where that program is, and where the settings say so.
    Ours(String, Range<usize>),
    Foreign,
}

impl Agent {
    pub fn find(id: &str) -> Result<&'static Agent> {
        AGENTS
            .iter()
            .find(|agent| agent.id == id)
            .with_context(|| format!("Vixi Memory does not know an AI app called {id}"))
    }

    /// The settings file, which may not exist yet.
    fn path(&self) -> PathBuf {
        let folder = agent_folder(self.id);
        match self.id {
            // Beside its folder, unless the person moved it.
            "claude" if variable("CLAUDE_CONFIG_DIR").is_none() => user_folder(self.file),
            // OpenCode reads both, and this one wins.
            "opencode" if folder.join("opencode.jsonc").exists() => folder.join("opencode.jsonc"),
            _ => folder.join(self.file),
        }
    }

    /// Whether Vixi Memory understands its logs.
    pub fn is_readable(&self) -> bool {
        self.id != "cursor"
    }

    pub fn is_installed(&self) -> bool {
        agent_folder(self.id).join(self.sign).exists()
    }

    pub fn is_connected(&self) -> bool {
        let entry = fs::read_to_string(self.path()).map(|text| self.entry(&text));
        matches!(entry, Ok(Ok(Entry::Ours(..))))
    }

    /// Whether our entry is there, but switched off by the person. That stays as it is.
    pub fn is_off(&self) -> bool {
        self.is_connected() && fs::read_to_string(self.path()).is_ok_and(|text| self.says_off(&text))
    }

    fn says_off(&self, text: &str) -> bool {
        let entry = || -> Option<bool> {
            if matches!(self.shape, Shape::Toml) {
                return Document::parse(text).ok()?.get("mcp_servers")?.get(NAME)?.get("enabled")?.as_bool();
            }
            let entry = json::parse(or_empty(text))
                .ok()?
                .get(self.key())
                .ok()??
                .get(NAME)
                .ok()??
                .get("enabled")
                .ok()??
                .span
                .clone();
            serde_json::from_str(&text[entry]).ok()
        };
        entry() == Some(false)
    }

    fn key(&self) -> &'static str {
        if matches!(self.shape, Shape::OpenCode) { "mcp" } else { "mcpServers" }
    }

    fn entry(&self, text: &str) -> Result<Entry> {
        let (program, arguments) = if matches!(self.shape, Shape::Toml) {
            let all = Document::parse(text).context("It is not valid TOML")?;
            let Some(entry) = all.get("mcp_servers").and_then(|servers| servers.get(NAME)) else {
                return Ok(Entry::Missing);
            };
            let arguments = entry.get("args").and_then(Item::as_array);
            let arguments = arguments.into_iter().flatten().map(|argument| argument.as_str().map(str::to_string));
            let program = entry.get("command").and_then(|program| Some((program.as_str()?.into(), program.span()?)));
            (program, arguments.collect())
        } else {
            let all = json::parse(or_empty(text))?;
            ensure!(all.is_object(), "It is not a JSON object");
            let Some(servers) = all.get(self.key())? else { return Ok(Entry::Missing) };
            let Some(entry) = servers.get(NAME)? else { return Ok(Entry::Missing) };
            let string = |node: &json::Node| serde_json::from_str::<String>(&text[node.span.clone()]).ok();
            let program = |node: &json::Node| Some((string(node)?, node.span.clone()));
            let command = entry.get("command")?;
            if matches!(self.shape, Shape::OpenCode) {
                let command = command.map_or(&[][..], json::Node::elements);
                (command.first().and_then(program), command.iter().skip(1).map(string).collect::<Vec<_>>())
            } else {
                let arguments = entry.get("args")?.map_or(&[][..], json::Node::elements);
                (command.and_then(program), arguments.iter().map(string).collect())
            }
        };
        let name = |program: &str| program.rsplit(['/', '\\']).next().unwrap_or_default().to_ascii_lowercase();
        Ok(match program {
            Some((program, span))
                if matches!(name(&program).as_str(), "vixi-memory" | "vixi-memory.exe")
                    && arguments == [Some("mcp".to_string())] =>
            {
                Entry::Ours(program, span)
            }
            _ => Entry::Foreign,
        })
    }

    /// `program` is the program to start, or `None` to take it out.
    pub fn connect(&self, program: Option<&Path>) -> Result<()> {
        // Two requests at once would both start from the same old file.
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|error| error.into_inner());
        self.change(&self.path(), program)
    }

    fn change(&self, path: &Path, program: Option<&Path>) -> Result<()> {
        let path = follow(path)?;
        let old = match fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error).with_context(|| format!("Cannot read {}", path.display())),
        };
        let text = old.as_deref().unwrap_or_default();
        let is_left = || format!("{} was left as it is", path.display());
        let new = self.edit(text, program).with_context(is_left)?;
        if new == text { Ok(()) } else { save(&path, old.as_deref(), &new).with_context(is_left) }
    }

    fn edit(&self, old: &str, program: Option<&Path>) -> Result<String> {
        let program = program.map(|program| program.to_string_lossy());
        let is_toml = matches!(self.shape, Shape::Toml);
        let new = match (self.entry(old)?, program.as_deref()) {
            (Entry::Foreign, _) => bail!("It has an entry called {NAME} that is not from this program"),
            (Entry::Missing, None) => return Ok(old.into()),
            (Entry::Ours(..), None) if is_toml => remove_table(old)?,
            (Entry::Ours(..), None) => {
                let all = json::parse(old)?;
                json::remove(old, all.get(self.key())?.context("It has no servers")?, NAME)?
            }
            (Entry::Ours(_, span), Some(program)) => {
                let program = if is_toml { toml_edit::value(program).to_string() } else { json!(program).to_string() };
                format!("{}{program}{}", &old[..span.start], &old[span.end..])
            }
            (Entry::Missing, Some(program)) if is_toml => add_table(old, program),
            (Entry::Missing, Some(program)) => {
                let entry = match self.shape {
                    Shape::OpenCode => json!({"type": "local", "command": [program, "mcp"], "enabled": true}),
                    Shape::Typed => json!({"type": "stdio", "command": program, "args": ["mcp"], "env": {}}),
                    _ => json!({"command": program, "args": ["mcp"]}),
                };
                let old = or_empty(old);
                let all = json::parse(old)?;
                match all.get(self.key())? {
                    Some(servers) => {
                        ensure!(servers.is_object(), "{} is not an object", self.key());
                        json::insert(old, servers, NAME, &entry)?
                    }
                    None => json::insert(old, &all, self.key(), &json!({ NAME: entry }))?,
                }
            }
        };
        // Before anything is written, the result must say what we meant.
        let is_right = match (self.entry(&new)?, program) {
            (Entry::Ours(now, _), Some(program)) => now == program,
            (Entry::Missing, None) => true,
            _ => false,
        };
        ensure!(is_right, "It is written in a way that only you can change");
        Ok(new)
    }
}

/// An empty file stands for settings without entries.
fn or_empty(text: &str) -> &str {
    if text.trim().is_empty() { "{}\n" } else { text }
}

fn add_table(old: &str, program: &str) -> String {
    let line = if old.contains("\r\n") { "\r\n" } else { "\n" };
    let program = toml_edit::value(program);
    let table = format!("[mcp_servers.{NAME}]{line}command = {program}{line}args = [\"mcp\"]");
    if old.is_empty() {
        table + line
    } else if old.ends_with('\n') {
        format!("{old}{line}{table}{line}")
    } else {
        format!("{old}{line}{line}{table}")
    }
}

/// Takes out our table and the tables in it, with the empty line that [`add_table`] put before it.
fn remove_table(old: &str) -> Result<String> {
    let all = Document::parse(old).context("It is not valid TOML")?;
    let table = all.get("mcp_servers").and_then(|servers| servers.get(NAME)).and_then(Item::as_table);
    let mut spans = Vec::new();
    collect(table.context("It is written in a way that only you can change")?, &mut spans);
    spans.sort_by_key(|span| span.start);
    let mut new = String::new();
    let mut from = 0;
    for span in spans {
        // A table that only holds others has the place of the first of them.
        if span.start < from {
            continue;
        }
        new += &old[from..span.start];
        let end = old[span.end..].find('\n');
        from = end.map_or(old.len(), |end| span.end + end + 1);
        let is_blank = new.ends_with("\n\n") || new.ends_with("\n\r\n");
        // At the end of a file without a last line break, the one before our line goes too.
        for _ in 0..is_blank as usize + end.is_none() as usize {
            new.truncate(new.strip_suffix('\n').map_or(new.len(), |text| text.trim_end_matches('\r').len()));
        }
    }
    Ok(new + &old[from..])
}

/// Where a table is, from its header to its last value, and where the tables in it are.
fn collect(table: &Table, spans: &mut Vec<Range<usize>>) {
    let mut whole = table.span();
    for (_, item) in table {
        match item {
            Item::Table(inner) if !inner.is_dotted() => collect(inner, spans),
            Item::ArrayOfTables(all) => all.iter().for_each(|inner| collect(inner, spans)),
            item => {
                let mut inside = Vec::new();
                match item {
                    Item::Table(dotted) => collect(dotted, &mut inside),
                    _ => inside.extend(item.span()),
                }
                for span in inside {
                    whole = whole.map(|whole| whole.start..whole.end.max(span.end));
                }
            }
        }
    }
    spans.extend(whole);
}

/// Settings are often a link into a folder of dotfiles. Replacing the link would cut it off.
fn follow(path: &Path) -> Result<PathBuf> {
    ensure!(path.is_absolute(), "This computer does not say where your home folder is");
    if fs::symlink_metadata(path).is_err_and(|error| error.kind() == ErrorKind::NotFound) {
        return Ok(path.into());
    }
    let real = path.canonicalize().with_context(|| format!("{} is a link to nothing", path.display()))?;
    ensure!(real.is_file(), "{} is not a file", path.display());
    Ok(real)
}

/// Replaces the settings, or creates them, unless another program changed them after we read `old`.
fn save(path: &Path, old: Option<&str>, new: &str) -> Result<()> {
    let folder = path.parent().context("no folder")?;
    fs::create_dir_all(folder)?;
    let part = new_beside(path, new.as_bytes())?;
    let changed = "Another program changed it just now. Try again";
    if let Some(old) = old {
        // Opening it says whether we may write in it, which moving another file there would not ask.
        fs::File::options().write(true).open(path).context("It may not be changed")?;
        let data = path.metadata()?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::{MetadataExt, fchown};
            fchown(part.as_file(), Some(data.uid()), Some(data.gid())).context("Its owner would change")?;
        }
        part.as_file().set_permissions(data.permissions())?;
        ensure!(fs::read(path)? == old.as_bytes(), changed);
        part.persist(path)?;
    } else {
        part.persist_noclobber(path).context(changed)?;
    }
    #[cfg(unix)]
    fs::File::open(folder)?.sync_all()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const HERE: &str = "/bin/vixi-memory";

    fn on(agent: &Agent, text: &str) -> String {
        agent.edit(text, Some(Path::new(HERE))).unwrap()
    }

    fn off(agent: &Agent, text: &str) -> String {
        agent.edit(text, None).unwrap()
    }

    fn is_on(agent: &Agent, text: &str) -> bool {
        matches!(agent.entry(text), Ok(Entry::Ours(..)))
    }

    fn json_agents() -> impl Iterator<Item = &'static Agent> {
        AGENTS.iter().filter(|agent| !matches!(agent.shape, Shape::Toml))
    }

    fn codex() -> &'static Agent {
        Agent::find("codex").unwrap()
    }

    #[test]
    fn adding_and_removing_leaves_every_other_byte_alone() {
        let json = [
            "{\n  \"theme\": \"dark\",\n  \"SERVERS\": {\n    \"other\": {\n      \"command\": \"x\"\n    }\n  }\n}\n",
            "{\"n\":18446744073709551617,\"SERVERS\":{\"other\":{}},\"f\":1.10}",
            "{\r\n\t// mine\r\n\t\"SERVERS\": {\r\n\t\t\"b\": {}, /* b */\r\n\t},\r\n\t\"a\": 1e999\r\n}",
        ];
        for agent in json_agents() {
            for old in json {
                let old = old.replace("SERVERS", agent.key());
                let new = on(agent, &old);
                assert!(is_on(agent, &new) && !is_on(agent, &old), "{new}");
                assert_eq!(on(agent, &new), new, "twice is once");
                assert_eq!(off(agent, &new), old);
                assert_eq!(off(agent, &old), old, "there was nothing to take out");
            }
        }
        for old in [
            "",
            "# mine\nmodel = \"x\"\n\n[mcp_servers.other]\ncommand = \"y\" # keep\n",
            "[mcp_servers] # keep\n[mcp_servers.other]\ncommand=\"y\"\n\n# last words",
            "a.x = 1\r\nb = 2\r\na.y = 3\r\n",
            "a = 1",
        ] {
            let new = on(codex(), old);
            assert!(new.starts_with(old) && is_on(codex(), &new), "{new}");
            assert_eq!(on(codex(), &new), new, "twice is once");
            assert_eq!(off(codex(), &new), old);
            assert_eq!(off(codex(), old), old);
        }
    }

    #[test]
    fn a_table_in_the_middle_goes_with_the_tables_in_it() {
        let ours = "[mcp_servers.vixi-memory]\ncommand = \"/old/vixi-memory\"\nargs = [\n  \"mcp\",\n] # why\n";
        let old = format!(
            "a = 1\n\n{ours}\n# about z\n[z]\nq = 1\n\n[mcp_servers.vixi-memory.tools.recall]\napproval_mode = \"approve\"\n"
        );
        assert_eq!(off(codex(), &old), "a = 1\n\n# about z\n[z]\nq = 1\n");
    }

    #[test]
    fn a_program_in_another_place_changes_only_its_command() {
        let old = "[mcp_servers.vixi-memory]\ncommand = '/old/vixi-memory' # mine\nargs = [\"mcp\"]\nstartup_timeout_sec = 9\n";
        assert_eq!(on(codex(), old), old.replace("'/old/vixi-memory'", "\"/bin/vixi-memory\""));
        for agent in json_agents() {
            let old = on(agent, "{}").replace(HERE, r"C:\\old\\vixi-memory.exe").replacen('{', "{ // mine", 1);
            assert!(is_on(agent, &old), "{old}");
            assert_eq!(on(agent, &old), old.replace(r"C:\\old\\vixi-memory.exe", HERE));
        }
    }

    #[test]
    fn an_entry_that_is_switched_off_is_known_and_stays_so() {
        let on = codex().edit("", Some("/old/vixi-memory".as_ref())).unwrap();
        let off = format!("{}enabled = false\n", on.trim_end().to_string() + "\n");
        assert!(!codex().says_off(&on) && codex().says_off(&off), "{off}");
        let new = codex().edit(&off, Some("/new/vixi-memory".as_ref())).unwrap();
        assert!(new.contains("/new/vixi-memory") && codex().says_off(&new), "{new}");
        let opencode = Agent::find("opencode").unwrap();
        let on = opencode.edit("", Some("/a/vixi-memory".as_ref())).unwrap();
        assert!(!opencode.says_off(&on) && opencode.says_off(&on.replace("true", "false")), "{on}");
        assert!(!json_agents().any(|agent| agent.says_off("{}") || agent.says_off("")));
    }

    #[test]
    fn an_entry_that_is_not_ours_is_neither_connected_nor_changed() {
        let foreign = [
            r#"{"SERVERS": {"vixi-memory": {"command": "other", "args": ["mcp"]}}}"#,
            r#"{"SERVERS": {"vixi-memory": {"command": "/bin/vixi-memory", "args": ["mcp", "--fast"]}}}"#,
            r#"{"SERVERS": {"vixi-memory": {"url": "https://example.com"}}}"#,
            r#"{"SERVERS": {"vixi-memory": {"type": "local", "command": ["other", "mcp"]}}}"#,
        ];
        let check = |agent: &Agent, text: &str| {
            assert!(!is_on(agent, text));
            for program in [Some(Path::new(HERE)), None] {
                assert!(agent.edit(text, program).unwrap_err().to_string().contains("not from this program"));
            }
        };
        for agent in json_agents() {
            foreign.iter().for_each(|text| check(agent, &text.replace("SERVERS", agent.key())));
        }
        check(codex(), "[mcp_servers.vixi-memory]\ncommand = \"other\"\nargs = [\"mcp\"]\n");
    }

    #[test]
    fn a_file_we_do_not_understand_is_left_alone() {
        for agent in &AGENTS {
            assert!(agent.edit("{ // a comment\n \"a\": 1,, }", Some(Path::new(HERE))).is_err());
        }
        assert!(codex().edit("mcp_servers = {}\n", Some(Path::new(HERE))).is_err());
        assert!(json_agents().all(|agent| agent.edit("[]", Some(Path::new(HERE))).is_err()));
    }

    #[test]
    fn empty_settings_get_only_our_entry() {
        for agent in &AGENTS {
            assert!(is_on(agent, &on(agent, "")));
        }
    }

    #[test]
    fn a_file_that_changed_meanwhile_is_not_replaced() {
        let folder = tempfile::tempdir().unwrap();
        let path = folder.path().join("settings.json");
        save(&path, None, "one").unwrap();
        assert!(save(&path, None, "two").is_err(), "somebody else made the file first");
        fs::write(&path, "theirs").unwrap();
        assert!(save(&path, Some("one"), "two").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "theirs");
        save(&path, Some("theirs"), "two").unwrap();
        assert_eq!(fs::read_to_string(&path).unwrap(), "two");
        assert_eq!(fs::read_dir(folder.path()).unwrap().count(), 1, "nothing is left behind");
    }

    #[cfg(unix)]
    #[test]
    fn links_and_permissions_stay() {
        use std::os::unix::fs::{MetadataExt, PermissionsExt, symlink};
        let folder = tempfile::tempdir().unwrap();
        let (link, real) = (folder.path().join("settings.json"), folder.path().join("dotfiles.json"));
        let agent = Agent::find("cursor").unwrap();
        symlink(&real, &link).unwrap();
        let error = agent.change(&link, Some(Path::new(HERE))).unwrap_err();
        assert!(error.to_string().contains("link to nothing") && !real.exists());

        fs::write(&real, "{}\n").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        let before = fs::metadata(&real).unwrap();
        agent.change(&link, Some(Path::new(HERE))).unwrap();
        let after = fs::metadata(&real).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(is_on(agent, &fs::read_to_string(&real).unwrap()));
        assert_eq!((after.mode(), after.uid(), after.gid()), (before.mode(), before.uid(), before.gid()));

        fs::set_permissions(&real, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(agent.change(&link, None).is_err(), "a file that may only be read");
        assert!(is_on(agent, &fs::read_to_string(&real).unwrap()));
    }
}
