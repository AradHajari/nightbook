//! Adds Vixi Memory to the settings of the AI apps on this computer, and takes it out again. Only our own entry
//! changes: every other byte of those files stays as it is, and a file we do not understand is left alone.

mod json;

use crate::home::{agent_folder, new_beside, setting, user_folder, variable};
use anyhow::{Context, Result, bail, ensure};
use regex::Regex;
use serde_json::json;
use std::{
    fs,
    io::ErrorKind,
    ops::Range,
    path::{Path, PathBuf},
    str::FromStr,
    sync::Mutex,
};
use toml_edit::{Document, DocumentMut, Item, Key, Table};

/// What our entry is called, and what version 0.2 called it.
const NAME: &str = "vixi-memory";
const FORMER: &str = "nightbook";
/// Where a settings file names servers besides the entry itself, and where it names their tools: what Claude Code, Gemini
/// CLI and OpenCode may use or may not.
const SERVERS: [&str; 4] = ["disabledMcpServers", "enabledMcpServers", "allowed", "excluded"];
const RULES: [&str; 6] = ["allow", "deny", "ask", "allowedTools", "tools", "permission"];
/// What an AI can call, as OpenCode names it after the server. `*` is all of it.
const TOOLS: [&str; 6] = ["recall", "read", "remember", "forget", "show", "*"];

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

const BY_HAND: &str = "It is written in a way that only you can change";
const UNREAD: &str = "It can use the memory. Its own chats are not read.";

pub const AGENTS: [Agent; 8] = [
    Agent { id: "claude", name: "Claude Code", sign: "", file: ".claude.json", shape: Shape::Typed, note: None },
    Agent {
        id: "claude-desktop",
        name: "Claude Desktop",
        sign: "",
        file: "claude_desktop_config.json",
        shape: Shape::Servers,
        note: Some(UNREAD),
    },
    Agent {
        id: "codex",
        name: "Codex",
        sign: "",
        file: "config.toml",
        shape: Shape::Toml,
        note: Some("Also in the ChatGPT desktop app."),
    },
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
    Agent { id: "cursor", name: "Cursor", sign: "", file: "mcp.json", shape: Shape::Servers, note: Some(UNREAD) },
];

/// An entry in an agent's settings.
#[derive(Debug, PartialEq)]
enum Entry {
    Missing,
    /// Starts this program with `mcp`, under its name of now or from before. Where that program is, and where the settings
    /// say so.
    Ours(String, Range<usize>),
    Foreign,
}

/// All of them, for somebody who has none.
pub fn known() -> String {
    let name = |agent: &Agent| match agent.id {
        "codex" => "Codex (also in the ChatGPT desktop app)",
        _ => agent.name,
    };
    format!("{}, and T3 Code through the apps it runs", AGENTS.iter().map(name).collect::<Vec<_>>().join(", "))
}

/// The ChatGPT desktop app has the settings of Codex, and makes their folder when it starts for the first time. An older
/// app with the same name knows nothing of them. See https://learn.chatgpt.com/docs/extend/mcp. Where it is on Windows is
/// not documented.
fn has_chatgpt() -> bool {
    let folders = match setting("APPS") {
        Some(folder) => vec![folder.into()],
        None => vec![PathBuf::from("/Applications"), user_folder("Applications")],
    };
    let is_it = |folder: PathBuf| {
        let about = fs::read(folder.join("ChatGPT.app/Contents/Info.plist")).unwrap_or_default();
        let id = b"com.openai.codex";
        about.windows(id.len()).any(|part| part == id)
    };
    cfg!(target_os = "macos") && folders.into_iter().any(is_it)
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
        !["cursor", "claude-desktop"].contains(&self.id)
    }

    pub fn is_installed(&self) -> bool {
        agent_folder(self.id).join(self.sign).exists() || self.id == "codex" && has_chatgpt()
    }

    pub fn is_connected(&self) -> bool {
        fs::read_to_string(self.path()).is_ok_and(|text| self.ours(&text).is_some())
    }

    /// Whether our entry still has the name from before, which [`Agent::connect`] changes.
    pub fn has_former_name(&self) -> bool {
        fs::read_to_string(self.path()).is_ok_and(|text| self.is_former(&text))
    }

    /// Whether our entry is there, but switched off by the person. That stays as it is.
    pub fn is_off(&self) -> bool {
        self.is_connected() && fs::read_to_string(self.path()).is_ok_and(|text| self.says_off(&text))
    }

    fn says_off(&self, text: &str) -> bool {
        let entry = || -> Option<bool> {
            let name = self.ours(text)?;
            if matches!(self.shape, Shape::Toml) {
                return Document::parse(text).ok()?.get("mcp_servers")?.get(name)?.get("enabled")?.as_bool();
            }
            let entry = json::parse(or_empty(text))
                .ok()?
                .get(self.key())
                .ok()??
                .get(name)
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

    /// What our entry is called, if there is one.
    fn ours(&self, text: &str) -> Option<&'static str> {
        [NAME, FORMER].into_iter().find(|name| matches!(self.entry(text, name), Ok(Entry::Ours(..))))
    }

    fn entry(&self, text: &str, name: &str) -> Result<Entry> {
        let (program, arguments) = if matches!(self.shape, Shape::Toml) {
            let all = Document::parse(text).context("It is not valid TOML")?;
            let Some(entry) = all.get("mcp_servers").and_then(|servers| servers.get(name)) else {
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
            let Some(entry) = servers.get(name)? else { return Ok(Entry::Missing) };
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
        let called = |program: &str| program.rsplit(['/', '\\']).next().unwrap_or_default().to_ascii_lowercase();
        Ok(match program {
            Some((program, span))
                if [NAME, FORMER].contains(&called(&program).trim_end_matches(".exe"))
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
        let settings = Change::new(&self.path(), |text| self.edit(text, program))?;
        // Claude Code keeps what its tools may do in a file of its own, and the names in both have to be the same. That one
        // goes first: if the program is killed between the two, the next try does both again.
        if self.id == "claude" && program.is_some() && settings.old.as_deref().is_some_and(|old| self.is_former(old)) {
            let rules = Change::new(&agent_folder(self.id).join("settings.json"), rename_in_lists)?;
            if let Some(old) = &rules.old {
                may_write(&settings.path).with_context(|| is_left(&settings.path))?;
                rules.save()?;
                return settings.save().inspect_err(|_| {
                    let _ = save(&rules.path, Some(&rules.new), old);
                });
            }
        }
        settings.save()
    }

    fn is_former(&self, text: &str) -> bool {
        matches!(self.entry(text, FORMER), Ok(Entry::Ours(..)))
    }

    fn edit(&self, old: &str, program: Option<&Path>) -> Result<String> {
        if !self.is_former(old) {
            return self.edit_entry(old, program);
        }
        match (self.entry(old, NAME)?, program) {
            (Entry::Missing, Some(_)) => self.edit_entry(&self.rename(old)?, program),
            (Entry::Foreign, None) => self.remove(old, FORMER),
            (Entry::Foreign, Some(_)) => bail!("It has an entry called {NAME} that is not from this program"),
            (_, None) => self.edit_entry(&self.remove(old, FORMER)?, None),
            // Both start us, and one is enough. What the person set for either one holds for it.
            (Entry::Ours(..), Some(_)) => {
                let [former, now] = [self.set_on(old, FORMER)?, self.set_on(old, NAME)?];
                ensure!(
                    former.iter().all(|one| now.contains(one)),
                    "It has different settings for {FORMER} and for {NAME}. Delete one of them"
                );
                let left = self.remove(old, FORMER)?;
                let left = if matches!(self.shape, Shape::Toml) { left } else { rename_in_lists(&left)? };
                self.edit_entry(&left, program)
            }
        }
    }

    /// What an entry of ours says besides what to start, as it is written there.
    fn set_on(&self, text: &str, name: &str) -> Result<Vec<(String, String)>> {
        let all: Vec<(String, String)> = if matches!(self.shape, Shape::Toml) {
            let all = Document::parse(text).context("It is not valid TOML")?;
            let mut out = vec![];
            if let Some(entry) = all.get("mcp_servers").and_then(|servers| servers.get(name)) {
                values("", entry, &mut out);
            }
            out
        } else {
            let all = json::parse(text)?;
            let entry = all.get(self.key())?.context("It has no servers")?.get(name)?.context("It has no entry")?;
            let mut all = vec![];
            for (key, _) in entry.names() {
                let value = entry.get(key)?.map_or("", |value| &text[value.span.clone()]);
                // However it is spaced. With a comment in it, it stands as it is written.
                let plain = serde_json::from_str::<serde_json::Value>(value).map(|value| value.to_string());
                all.push((key.to_string(), plain.unwrap_or_else(|_| value.into())));
            }
            all
        };
        let is_usual = |key: &str, value: &str| {
            ["command", "args", "type"].contains(&key) || [("enabled", "true"), ("env", "{}")].contains(&(key, value))
        };
        Ok(all.into_iter().filter(|(key, value)| !is_usual(key, value)).collect())
    }

    /// Our entry from before gets its name of now, and what else the person set about it stays.
    fn rename(&self, old: &str) -> Result<String> {
        if !matches!(self.shape, Shape::Toml) {
            let new = rename_in_lists(old)?;
            let all = json::parse(&new)?;
            return json::rename(&new, all.get(self.key())?.context("It has no servers")?, FORMER, NAME);
        }
        let all = Document::parse(old).context("It is not valid TOML")?;
        let servers = all.get("mcp_servers").and_then(Item::as_table_like).context("It has no servers")?;
        let mut names = vec![];
        if let Some(table) = servers.get(FORMER).and_then(Item::as_table) {
            collect(table, &mut names);
        }
        let header = Regex::new(&format!(r#"^\[\s*["']?mcp_servers["']?\s*\.\s*(["']?{FORMER}["']?)\s*[.\]]"#))?;
        let in_header = |table: Range<usize>| {
            let name = header.captures(&old[table.start..])?.get(1)?.range();
            Some(table.start + name.start..table.start + name.end)
        };
        let mut names: Vec<_> = names.into_iter().filter_map(in_header).collect();
        // Without a header of its own it is a name like any other.
        if names.is_empty() {
            names.extend(servers.key(FORMER).and_then(Key::span));
        }
        let new = replace(old, names.into_iter().map(|name| (name, NAME.into())).collect());
        let is_right = matches!(self.entry(&new, FORMER)?, Entry::Missing);
        ensure!(is_right && self.ours(&new).is_some(), BY_HAND);
        Ok(new)
    }

    fn remove(&self, old: &str, name: &str) -> Result<String> {
        let new = if matches!(self.shape, Shape::Toml) {
            remove_table(old, name)?
        } else {
            let all = json::parse(old)?;
            json::remove(old, all.get(self.key())?.context("It has no servers")?, name)?
        };
        ensure!(matches!(self.entry(&new, name), Ok(Entry::Missing)), BY_HAND);
        Ok(new)
    }

    fn edit_entry(&self, old: &str, program: Option<&Path>) -> Result<String> {
        let program = program.map(|program| program.to_string_lossy());
        let is_toml = matches!(self.shape, Shape::Toml);
        let new = match (self.entry(old, NAME)?, program.as_deref()) {
            (Entry::Foreign, _) => bail!("It has an entry called {NAME} that is not from this program"),
            (Entry::Missing, None) => return Ok(old.into()),
            (Entry::Ours(..), None) => self.remove(old, NAME)?,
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
        let is_right = match (self.entry(&new, NAME)?, program) {
            (Entry::Ours(now, _), Some(program)) => now == program,
            (Entry::Missing, None) => true,
            _ => false,
        };
        ensure!(is_right, BY_HAND);
        Ok(new)
    }
}

/// What else a settings file says about our server and its tools, under the name of now: what the person allowed, asked to
/// be asked about, or switched off.
fn rename_in_lists(text: &str) -> Result<String> {
    let text = settle_doubles(or_empty(text))?;
    let all = json::parse(&text)?;
    let mut places = vec![];
    for (list, node) in all.named() {
        let elements = node.elements().iter().map(|element| element.span.clone());
        for name in elements.chain(node.names().map(|(_, span)| span)) {
            let new = serde_json::from_str::<String>(&text[name.clone()]).ok().and_then(|name| renamed(list, &name));
            places.extend(new.map(|new| (name, json!(new).to_string())));
        }
    }
    Ok(replace(&text, places))
}

/// What a name in one of these lists becomes, if it is of our server or one of its tools: the server alone,
/// `mcp__nightbook__recall` in Claude Code, `nightbook_recall` in OpenCode. Another server may be called `nightbook_work`.
fn renamed(list: &str, name: &str) -> Option<String> {
    let rest = name.strip_prefix("mcp__").unwrap_or(name).strip_prefix(FORMER)?;
    let is_ours = if SERVERS.contains(&list) {
        name == FORMER
    } else if name.starts_with("mcp__") {
        RULES.contains(&list) && (rest.is_empty() || rest.starts_with("__"))
    } else {
        RULES.contains(&list) && rest.strip_prefix('_').is_some_and(|tool| TOOLS.contains(&tool))
    };
    is_ours.then(|| name.replacen(FORMER, NAME, 1))
}

/// Where there is a rule under both names, only the stricter one stays. What a list names is in it once.
fn settle_doubles(text: &str) -> Result<String> {
    let strict = ["true", "\"allow\"", "\"ask\"", "\"deny\"", "false"];
    let all = json::parse(text)?;
    for (list, rules) in all.named() {
        let names = rules.elements().iter().map(|one| serde_json::from_str::<String>(&text[one.span.clone()]).ok());
        let names: Vec<_> = names.collect();
        for (n, name) in names.iter().enumerate() {
            let Some(name) = name else { continue };
            let Some(new) = renamed(list, name) else { continue };
            if names.contains(&Some(new)) || names[..n].contains(&Some(name.clone())) {
                return settle_doubles(&json::remove_at(text, rules, n));
            }
        }
        for (name, _) in rules.names() {
            let Some(new) = renamed(list, name) else { continue };
            let (Some(former), Some(now)) = (rules.get(name)?, rules.get(&new)?) else { continue };
            let [former, now] = [former, now].map(|rule| &text[rule.span.clone()]);
            let [is, was] = [now, former].map(|rule| strict.iter().position(|one| *one == rule));
            ensure!(
                former == now || is.is_some() && was.is_some(),
                "It has rules for {name} and for {new}. Delete one of them"
            );
            return settle_doubles(&json::remove(text, rules, if was > is { &new } else { name })?);
        }
    }
    Ok(text.into())
}

/// Puts something else in some places, and leaves every other byte as it is.
fn replace(text: &str, mut places: Vec<(Range<usize>, String)>) -> String {
    places.sort_by_key(|(place, _)| place.start);
    let (mut new, mut from) = (String::new(), 0);
    for (place, words) in places {
        new += &text[from..place.start];
        new += &words;
        from = place.end;
    }
    new + &text[from..]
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

/// Takes out our table and the tables in it, with the empty line that [`add_table`] put before it. Somebody may have written
/// it as `vixi-memory = { … }`, in `[mcp_servers]` or in `mcp_servers = { … }`.
fn remove_table(old: &str, name: &str) -> Result<String> {
    let all = Document::parse(old).context("It is not valid TOML")?;
    let servers = all.get("mcp_servers").context(BY_HAND)?;
    if let Some(inline) = servers.as_inline_table() {
        let mut left = DocumentMut::from_str(old)?["mcp_servers"].as_inline_table().context(BY_HAND)?.clone();
        left.remove(name);
        let place = inline.span().context(BY_HAND)?;
        return Ok(replace(old, vec![(place, left.to_string().trim().into())]));
    }
    let servers = servers.as_table().context(BY_HAND)?;
    if let Some((key, entry)) = servers.get_key_value(name).filter(|(_, entry)| entry.is_inline_table()) {
        let (start, end) = (key.span().context(BY_HAND)?.start, entry.span().context(BY_HAND)?.end);
        let start = old[..start].rfind('\n').map_or(0, |end| end + 1);
        let end = old[end..].find('\n').map_or(old.len(), |line| end + line + 1);
        return Ok(replace(old, vec![(start..end, String::new())]));
    }
    let mut spans = Vec::new();
    collect(servers.get(name).and_then(Item::as_table).context(BY_HAND)?, &mut spans);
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

/// Every value in a table and in the tables in it, each with its path.
fn values(path: &str, item: &Item, out: &mut Vec<(String, String)>) {
    let inner = |key: &str| if path.is_empty() { key.to_string() } else { format!("{path}.{key}") };
    if let Some(table) = item.as_table_like() {
        table.iter().for_each(|(key, item)| values(&inner(key), item, out));
    } else if let Some(all) = item.as_array_of_tables() {
        for (n, table) in all.iter().enumerate() {
            table.iter().for_each(|(key, item)| values(&inner(&format!("{n}.{key}")), item, out));
        }
    } else {
        out.push((path.into(), item.to_string().trim().into()));
    }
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

/// A settings file before and after, thought through before anything is written.
struct Change {
    path: PathBuf,
    old: Option<String>,
    new: String,
}

impl Change {
    fn new(path: &Path, edit: impl Fn(&str) -> Result<String>) -> Result<Change> {
        let path = follow(path)?;
        let old = match fs::read_to_string(&path) {
            Ok(text) => Some(text),
            Err(error) if error.kind() == ErrorKind::NotFound => None,
            Err(error) => return Err(error).with_context(|| format!("Cannot read {}", path.display())),
        };
        let new = edit(old.as_deref().unwrap_or_default()).with_context(|| is_left(&path))?;
        Ok(Change { path, old, new })
    }

    fn save(&self) -> Result<()> {
        if self.old.as_deref().unwrap_or_default() == self.new {
            return Ok(());
        }
        save(&self.path, self.old.as_deref(), &self.new).with_context(|| is_left(&self.path))
    }
}

fn is_left(path: &Path) -> String {
    format!("{} was left as it is", path.display())
}

/// Opening a file says whether we may write in it, which moving another one to its place would not ask.
fn may_write(path: &Path) -> Result<()> {
    fs::File::options().write(true).open(path).map(drop).context("It may not be changed")
}

/// Replaces the settings, or creates them, unless another program changed them after we read `old`.
fn save(path: &Path, old: Option<&str>, new: &str) -> Result<()> {
    let folder = path.parent().context("no folder")?;
    fs::create_dir_all(folder)?;
    let part = new_beside(path, new.as_bytes())?;
    let changed = "Another program changed it just now. Try again";
    if let Some(old) = old {
        may_write(path)?;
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
        matches!(agent.entry(text, NAME), Ok(Entry::Ours(..)))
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

    /// What the person set on it stays, also in the tables in it. Nothing else has our name only by chance.
    #[test]
    fn an_entry_from_before_gets_the_new_name_and_keeps_the_rest() {
        let old = "# nightbook\n[mcp_servers.nightbook]\ncommand = '/old/nightbook' # mine\nargs = [\"mcp\"]\nenabled = false\n\n\
                   [mcp_servers.nightbook.tools.recall]\napproval_mode = \"approve\"\n\n[ mcp_servers . \"nightbook\" . env ]\nA = \"nightbook\"\n\n\
                   [mcp_servers.nightbook-two]\ncommand = \"/old/nightbook\"\n";
        let new = old.replace("[mcp_servers.nightbook]", "[mcp_servers.vixi-memory]");
        let new = new.replace("[mcp_servers.nightbook.tools", "[mcp_servers.vixi-memory.tools");
        let new =
            new.replace(". \"nightbook\" .", ". vixi-memory .").replace("'/old/nightbook'", "\"/bin/vixi-memory\"");
        assert_eq!(on(codex(), old), new);
        assert!(codex().ours(old).is_some() && codex().says_off(old) && codex().says_off(&new));
        let old = "[mcp_servers]\nnightbook = { command = \"/old/nightbook\", args = [\"mcp\"] }\n";
        let new = old.replace("nightbook =", "vixi-memory =").replace("/old/nightbook", HERE);
        assert_eq!(on(codex(), old), new);
        let split = "[mcp_servers]\nnightbook.command = \"/old/nightbook\"\nnightbook.args = [\"mcp\"]\n";
        assert!(
            codex().edit(split, Some(Path::new(HERE))).is_err() && codex().ours(split).is_some(),
            "it goes on as it is"
        );

        for agent in json_agents() {
            let new = on(agent, "{\n  // nightbook\n  \"a\": [\"nightbook\"],\n  \"z\": 1.10\n}");
            let new = new.replacen("[\"mcp\"]", "[\"mcp\"], \"trust\": true", 1);
            let old = new.replace("\"vixi-memory\":", "\"nightbook\":").replace(HERE, "/old/nightbook");
            assert!(agent.ours(&old).is_some() && !is_on(agent, &old), "{old}");
            assert_eq!(on(agent, &old), new);
            assert_eq!(agent.ours(&off(agent, &old)), None);
        }
    }

    #[test]
    fn there_is_never_a_second_entry() {
        for agent in &AGENTS {
            let now = on(agent, "");
            let former = now.replace("vixi-memory", "nightbook");
            let both = if agent.id == "codex" {
                format!("{former}\n{}", now.replace(HERE, "/elsewhere/vixi-memory"))
            } else {
                let all = json::parse(&former).unwrap();
                let ours = serde_json::from_str::<serde_json::Value>(&now).unwrap()[agent.key()][NAME].clone();
                json::insert(&former, all.get(agent.key()).unwrap().unwrap(), NAME, &ours).unwrap()
            };
            for (program, left) in [(Some(Path::new(HERE)), true), (None, false)] {
                let new = agent.edit(&both, program).unwrap();
                assert!(!agent.is_former(&new) && is_on(agent, &new) == left, "{new}");
            }
        }
        // Another program has our new name. Ours goes on under its former one.
        let both = "[mcp_servers.nightbook]\ncommand = \"/old/nightbook\"\nargs = [\"mcp\"]\n\n[mcp_servers.vixi-memory]\ncommand = \"x\"\n";
        assert!(codex().edit(both, Some(Path::new(HERE))).unwrap_err().to_string().contains("not from this program"));
        assert_eq!(off(codex(), both), "\n[mcp_servers.vixi-memory]\ncommand = \"x\"\n");
    }

    #[test]
    fn what_was_allowed_and_forbidden_stays_so_and_nothing_is_added() {
        let old = r#"{"permissions": {"allow": ["mcp__nightbook__recall", "Bash(nightbook status)", "mcp__nightbooks__x"],
            "deny": ["mcp__nightbook"], "ask": ["mcp__nightbook__*"]}, // mcp__nightbook
            "mcp": {"excluded": ["nightbook", "other"]}, "tools": {"nightbook_forget": false}, "names": ["nightbook"]}"#;
        let new = r#"{"permissions": {"allow": ["mcp__vixi-memory__recall", "Bash(nightbook status)", "mcp__nightbooks__x"],
            "deny": ["mcp__vixi-memory"], "ask": ["mcp__vixi-memory__*"]}, // mcp__nightbook
            "mcp": {"excluded": ["vixi-memory", "other"]}, "tools": {"vixi-memory_forget": false}, "names": ["nightbook"]}"#;
        assert_eq!(rename_in_lists(old).unwrap(), new);
        assert_eq!(rename_in_lists(new).unwrap(), new);
    }

    #[test]
    fn what_another_server_is_called_or_allowed_stays() {
        let old = r#"{"mcpServers": {"nightbook": {"command": "/old/nightbook", "args": ["mcp"]}, "nightbook_work": {"command": "other"}},
            "projects": {"/work": {"disabledMcpServers": ["nightbook", "nightbook_work", "nightbook_recall"]}},
            "tools": {"nightbook_work_*": false, "nightbook_*": true}, "permission": {"nightbook_work": "deny"}}"#;
        let new = old.replace("\"nightbook\"", "\"vixi-memory\"").replace("nightbook_*", "vixi-memory_*");
        assert_eq!(on(Agent::find("claude").unwrap(), old), new.replace("/old/nightbook", HERE));
    }

    #[test]
    fn of_two_rules_for_one_tool_the_stricter_one_stays() {
        for (former, now, left) in [
            (r#""deny""#, r#""ask""#, r#""deny""#),
            (r#""allow""#, r#""ask""#, r#""ask""#),
            (r#""ask""#, r#""ask""#, r#""ask""#),
            ("false", "true", "false"),
            ("true", "false", "false"),
        ] {
            let old = format!(
                r#"{{"permission": {{"nightbook_recall": {former}, "bash": "ask", "vixi-memory_recall": {now}}}}}"#
            );
            let new: serde_json::Value = serde_json::from_str(&rename_in_lists(&old).unwrap()).unwrap();
            let left: serde_json::Value = serde_json::from_str(left).unwrap();
            assert_eq!(new, json!({"permission": {"vixi-memory_recall": left, "bash": "ask"}}), "{old}");
            assert!(!rename_in_lists(&old).unwrap().contains("nightbook"));
        }
        let unclear = r#"{"permission": {"nightbook_recall": {"*": "ask"}, "vixi-memory_recall": "allow"}}"#;
        assert!(rename_in_lists(unclear).unwrap_err().to_string().contains("Delete one of them"));
    }

    #[test]
    fn what_a_list_names_under_both_names_is_in_it_once() {
        let old = r#"{"permissions": {"allow": ["mcp__nightbook__recall", "Bash", "mcp__vixi-memory__recall"],
            "ask": ["mcp__nightbook__read", "mcp__nightbook__read"], "deny": [
              "mcp__vixi-memory", // all of it
              "mcp__nightbook"
            ]}, "disabledMcpServers": ["nightbook", "vixi-memory"], "mine": ["nightbook", "nightbook"]}"#;
        let new = r#"{"permissions": {"allow": ["Bash", "mcp__vixi-memory__recall"],
            "ask": ["mcp__vixi-memory__read"], "deny": [
              "mcp__vixi-memory" // all of it
            ]}, "disabledMcpServers": ["vixi-memory"], "mine": ["nightbook", "nightbook"]}"#;
        assert_eq!(rename_in_lists(old).unwrap(), new);
    }

    #[test]
    fn of_two_entries_the_rules_of_both_hold() {
        let [claude, opencode] = ["claude", "opencode"].map(|id| Agent::find(id).unwrap());
        let entry = |name: &str| format!(r#""{name}": {{"command": "/bin/{name}", "args": ["mcp"]}}"#);
        let both = format!("{}, {}", entry(FORMER), entry(NAME));
        let old = format!(r#"{{"mcpServers": {{{both}}}, "disabledMcpServers": ["nightbook"]}}"#);
        let new = format!(r#"{{"mcpServers": {{{}}}, "disabledMcpServers": ["vixi-memory"]}}"#, entry(NAME));
        assert_eq!(on(claude, &old), new);

        let entry = |name: &str| format!(r#""{name}": {{"type": "local", "command": ["/bin/{name}", "mcp"]}}"#);
        let both = format!("{}, {}", entry(FORMER), entry(NAME));
        for (rules, left) in [
            (r#"{"nightbook_recall": "deny"}"#, r#"{"vixi-memory_recall": "deny"}"#),
            (r#"{"nightbook_recall": "deny", "vixi-memory_recall": "allow"}"#, r#"{"vixi-memory_recall": "deny"}"#),
        ] {
            let old = format!(r#"{{"mcp": {{{both}}}, "permission": {rules}}}"#);
            assert_eq!(on(opencode, &old), format!(r#"{{"mcp": {{{}}}, "permission": {left}}}"#, entry(NAME)));
            assert!(!is_on(opencode, &off(opencode, &old)));
        }
    }

    /// Codex has such rules in the entry itself, and the others may have some there too.
    #[test]
    fn two_entries_that_are_set_differently_are_the_persons_to_settle() {
        let entry =
            |name: &str, more: &str| format!("[mcp_servers.{name}]\ncommand = \"{name}\"\nargs = [\"mcp\"]\n{more}\n");
        let rule = "disabled_tools = [\"forget\"]";
        let here = Some(Path::new(HERE));
        for (former, now, is_same) in
            [(rule, "", false), ("enabled = false", "", false), (rule, rule, true), ("", rule, true)]
        {
            let both = entry(FORMER, former) + &entry(NAME, now);
            let new = codex().edit(&both, here);
            assert_eq!(new.is_ok(), is_same, "{both}");
            assert!(new.map_or_else(|error| error.to_string().contains("Delete one"), |new| new.contains(rule)));
            assert!(!is_on(codex(), &off(codex(), &both)));
        }
        // Also deep in it, where each tool has a table of its own.
        let tool = |name: &str, tool: &str| format!("[mcp_servers.{name}.tools.{tool}]\napproval_mode = \"prompt\"");
        for (at, is_same) in [("forget", true), ("recall", false)] {
            let both = entry(FORMER, &tool(FORMER, "forget")) + &entry(NAME, &tool(NAME, at));
            let new = codex().edit(&both, here);
            assert_eq!(new.as_ref().is_ok_and(|new| new.contains(&tool(NAME, "forget"))), is_same, "{both}");
            assert_eq!(new.is_ok(), is_same, "{both}");
        }
        // How it is spaced says nothing.
        let claude = Agent::find("claude").unwrap();
        let [former, now] = [(FORMER, "{ }"), (NAME, "{}")].map(|(name, env)| {
            format!(r#""{name}": {{"command": "{name}", "args": ["mcp"], "env": {env}, "a": [1,2]}}"#)
        });
        let both = format!(r#"{{"mcpServers": {{{former}, {}}}}}"#, now.replace("[1,2]", "[1, 2]"));
        assert!(is_on(claude, &claude.edit(&both, here).unwrap()), "{both}");
        for agent in json_agents() {
            let now = on(agent, "");
            let all = json::parse(&now).unwrap();
            let former = match agent.shape {
                Shape::OpenCode => json!({"command": ["nightbook", "mcp"], "enabled": false}),
                _ => json!({"command": "nightbook", "args": ["mcp"], "env": {"A": "b"}}),
            };
            let both = json::insert(&now, all.get(agent.key()).unwrap().unwrap(), FORMER, &former).unwrap();
            assert!(agent.edit(&both, here).unwrap_err().to_string().contains("Delete one of them"), "{both}");
        }
    }

    #[test]
    fn an_entry_on_one_line_goes_too() {
        for name in [NAME, FORMER] {
            let line = format!("{name} = {{ command = \"{name}\", args = [\"mcp\"], enabled = false }} # why\n");
            for (old, new) in [
                (format!("[mcp_servers]\n{line}"), "[mcp_servers]\n"),
                (format!("[mcp_servers]\na = {{}}\n{line}b = {{}}\n[c]\n"), "[mcp_servers]\na = {}\nb = {}\n[c]\n"),
                (
                    format!(
                        "# mine\nmcp_servers = {{ a = {{ command = \"x\" }}, {} }}\nb = 1\n",
                        line.trim_end_matches(" # why\n")
                    ),
                    "# mine\nmcp_servers = { a = { command = \"x\" }}\nb = 1\n",
                ),
            ] {
                assert!(codex().ours(&old).is_some());
                assert_eq!(off(codex(), &old), new);
            }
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
        let change = |program: Option<&str>| {
            Change::new(&link, |text| agent.edit(text, program.map(Path::new))).and_then(|change| change.save())
        };
        let error = change(Some(HERE)).unwrap_err();
        assert!(error.to_string().contains("link to nothing") && !real.exists());

        fs::write(&real, "{}\n").unwrap();
        fs::set_permissions(&real, fs::Permissions::from_mode(0o640)).unwrap();
        let before = fs::metadata(&real).unwrap();
        change(Some(HERE)).unwrap();
        let after = fs::metadata(&real).unwrap();
        assert!(fs::symlink_metadata(&link).unwrap().is_symlink());
        assert!(is_on(agent, &fs::read_to_string(&real).unwrap()));
        assert_eq!((after.mode(), after.uid(), after.gid()), (before.mode(), before.uid(), before.gid()));

        fs::set_permissions(&real, fs::Permissions::from_mode(0o444)).unwrap();
        assert!(change(None).is_err(), "a file that may only be read");
        assert!(is_on(agent, &fs::read_to_string(&real).unwrap()));
    }
}
