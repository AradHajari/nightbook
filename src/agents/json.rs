//! Changes one member of a JSON text and leaves every other byte as it is. Comments and commas at the end of a list
//! are allowed, because some agents allow them in their settings.

use anyhow::{Context, Result, bail, ensure};
use serde::de::IgnoredAny;
use std::ops::Range;

/// A value and where it is.
pub struct Node {
    pub span: Range<usize>,
    kind: Kind,
}

enum Kind {
    Object(Vec<Member>),
    /// With where the comma after each ends, as in [`Member`].
    Array(Vec<Node>, Vec<Option<usize>>),
    Plain,
}

struct Member {
    key: String,
    /// Where that name is, with its quotes.
    name: Range<usize>,
    value: Node,
    /// Where the comma after it ends, if it has one.
    comma: Option<usize>,
}

pub fn parse(text: &str) -> Result<Node> {
    let mut scan = Scan { text, at: 0 };
    let node = scan.value(0)?;
    scan.space()?;
    ensure!(scan.at == text.len(), "It is not valid JSON");
    Ok(node)
}

impl Node {
    pub fn is_object(&self) -> bool {
        matches!(self.kind, Kind::Object(_))
    }

    /// The value of a member. Two members with one name are an error, because agents differ in which one they use.
    pub fn get(&self, key: &str) -> Result<Option<&Node>> {
        Ok(self.position(key)?.map(|n| &self.members()[n].value))
    }

    pub fn elements(&self) -> &[Node] {
        if let Kind::Array(elements, _) = &self.kind { elements } else { &[] }
    }

    fn members(&self) -> &[Member] {
        if let Kind::Object(members) = &self.kind { members } else { &[] }
    }

    /// Where each member or element is, and where the comma after it ends.
    fn parts(&self) -> Vec<(Range<usize>, Option<usize>)> {
        match &self.kind {
            Kind::Object(members) => {
                members.iter().map(|one| (one.name.start..one.value.span.end, one.comma)).collect()
            }
            Kind::Array(elements, commas) => {
                elements.iter().zip(commas).map(|(one, comma)| (one.span.clone(), *comma)).collect()
            }
            Kind::Plain => vec![],
        }
    }

    /// What the members of an object are called, and where those names are.
    pub fn names(&self) -> impl Iterator<Item = (&str, Range<usize>)> {
        self.members().iter().map(|member| (member.key.as_str(), member.name.clone()))
    }

    /// Every value in it that has a name, with that name.
    pub fn named(&self) -> Vec<(&str, &Node)> {
        let mut found = vec![];
        for Member { key, value, .. } in self.members() {
            found.push((key.as_str(), value));
            found.extend(value.named());
        }
        found.extend(self.elements().iter().flat_map(Node::named));
        found
    }

    fn position(&self, key: &str) -> Result<Option<usize>> {
        let mut found = self.members().iter().enumerate().filter(|(_, member)| member.key == key).map(|(n, _)| n);
        let first = found.next();
        ensure!(found.next().is_none(), "It has two entries called {key}");
        Ok(first)
    }
}

/// Adds a member at the end of an object, in the style of the file.
pub fn insert(text: &str, object: &Node, key: &str, value: &serde_json::Value) -> Result<String> {
    let members = object.members();
    let (open, close) = (object.span.start, object.span.end - 1);
    let last = members.last();
    let after = last.map_or(open + 1, |last| last.comma.unwrap_or(last.value.span.end));
    let place = after + text[after..close].trim_end().len();
    let mut new = text[..after].to_string();
    if last.is_some_and(|last| last.comma.is_none()) {
        new.push(',');
    }
    new += &text[after..place];

    let key = serde_json::to_string(key)?;
    if last.is_some() && !text[open..close].contains('\n') {
        new += &format!("{key}:{value}");
    } else {
        let line = if text.contains("\r\n") { "\r\n" } else { "\n" };
        let outside = indent(text, open);
        // One step to the right, as wide as the first one in the file.
        let step = text.lines().skip(1).map(|line| indent(line, 0)).find(|step| !step.is_empty()).unwrap_or("  ");
        let inside = last.map_or_else(|| format!("{outside}{step}"), |last| indent(text, last.name.start).to_string());
        let mut pretty = Vec::new();
        let format = serde_json::ser::PrettyFormatter::with_indent(step.as_bytes());
        serde::Serialize::serialize(value, &mut serde_json::Serializer::with_formatter(&mut pretty, format))?;
        let pretty = String::from_utf8(pretty)?.replace('\n', &format!("{line}{inside}"));
        new += &format!("{line}{inside}{key}: {pretty}");
        if last.is_none() && !text[place..close].contains('\n') {
            new += &format!("{line}{outside}");
        }
    }
    if last.is_some_and(|last| last.comma.is_some()) {
        new.push(',');
    }
    Ok(new + &text[place..])
}

/// Gives a member another name.
pub fn rename(text: &str, object: &Node, key: &str, new: &str) -> Result<String> {
    let Some(n) = object.position(key)? else { return Ok(text.into()) };
    let Range { start, end } = object.members()[n].name;
    Ok(format!("{}{}{}", &text[..start], serde_json::to_string(new)?, &text[end..]))
}

/// Takes a member out, with its line.
pub fn remove(text: &str, object: &Node, key: &str) -> Result<String> {
    Ok(object.position(key)?.map_or_else(|| text.into(), |n| remove_at(text, object, n)))
}

/// Takes out one member or element, by its number.
pub fn remove_at(text: &str, list: &Node, n: usize) -> String {
    let parts = list.parts();
    let (Range { start, end }, comma) = parts[n].clone();
    let comma_before = n.checked_sub(1).and_then(|n| parts[n].1);
    let gap = comma_before.unwrap_or(list.span.start + 1);
    let end = comma.unwrap_or(end);
    let rest = &text[end..];
    let blank = rest.len() - rest.trim_start_matches([' ', '\t']).len();
    let ends_line = rest[blank..].starts_with(['\n', '\r']);
    // A comment before it that runs to the end of its line must not swallow what follows.
    let (start, end) = if ends_line || comma.is_none() && !text[gap..start].contains("//") {
        (gap + text[gap..start].trim_end().len(), end)
    } else {
        (start, end + blank)
    };
    let mut head = text[..start].to_string();
    if let (Some(comma_before), None) = (comma_before, comma) {
        head.remove(comma_before - 1);
    }
    let mut rest = &text[end..];
    if parts.len() == 1 && start == list.span.start + 1 {
        rest = rest.trim_start();
    }
    head + rest
}

/// The white space at the start of the line that holds `at`.
fn indent(text: &str, at: usize) -> &str {
    let line = &text[text[..at].rfind('\n').map_or(0, |end| end + 1)..];
    &line[..line.len() - line.trim_start_matches([' ', '\t']).len()]
}

struct Scan<'a> {
    text: &'a str,
    at: usize,
}

impl Scan<'_> {
    fn rest(&self) -> &str {
        &self.text[self.at..]
    }

    fn next(&self) -> Option<u8> {
        self.text.as_bytes().get(self.at).copied()
    }

    /// Skips white space and comments.
    fn space(&mut self) -> Result<()> {
        loop {
            let rest = self.rest();
            let skip = if rest.starts_with("//") {
                rest.find('\n').unwrap_or(rest.len())
            } else if rest.starts_with("/*") {
                rest.find("*/").context("A comment does not end")? + 2
            } else {
                rest.len() - rest.trim_start_matches([' ', '\t', '\r', '\n']).len()
            };
            if skip == 0 {
                return Ok(());
            }
            self.at += skip;
        }
    }

    fn value(&mut self, depth: usize) -> Result<Node> {
        ensure!(depth < 100, "It is nested too deeply");
        self.space()?;
        let start = self.at;
        let kind = match self.next() {
            Some(b'{') => {
                let members = self.list(b'}', |scan| {
                    let start = scan.at;
                    let key = serde_json::from_str(scan.plain()).context("It is not valid JSON")?;
                    let name = start..scan.at;
                    scan.space()?;
                    ensure!(scan.next() == Some(b':'), "It is not valid JSON");
                    scan.at += 1;
                    Ok(Member { key, name, value: scan.value(depth + 1)?, comma: None })
                })?;
                Kind::Object(members.into_iter().map(|(member, comma)| Member { comma, ..member }).collect())
            }
            Some(b'[') => {
                let elements = self.list(b']', |scan| scan.value(depth + 1))?;
                let (elements, commas) = elements.into_iter().unzip();
                Kind::Array(elements, commas)
            }
            _ => {
                serde_json::from_str::<IgnoredAny>(self.plain()).context("It is not valid JSON")?;
                Kind::Plain
            }
        };
        Ok(Node { span: start..self.at, kind })
    }

    /// What is between two brackets, each with the end of the comma after it.
    fn list<T>(&mut self, end: u8, one: impl Fn(&mut Self) -> Result<T>) -> Result<Vec<(T, Option<usize>)>> {
        self.at += 1;
        let mut all: Vec<(T, Option<usize>)> = Vec::new();
        loop {
            self.space()?;
            if self.next() == Some(end) {
                self.at += 1;
                return Ok(all);
            }
            if let Some((_, None)) = all.last() {
                bail!("A comma is missing");
            }
            let item = one(self)?;
            self.space()?;
            let has_comma = self.next() == Some(b',');
            self.at += has_comma as usize;
            all.push((item, has_comma.then_some(self.at)));
        }
    }

    /// A string, number or word.
    fn plain(&mut self) -> &str {
        let start = self.at;
        let bytes = self.text.as_bytes();
        if self.next() == Some(b'"') {
            self.at += 1;
            while !matches!(self.next(), None | Some(b'"')) {
                self.at += if bytes[self.at] == b'\\' { 2 } else { 1 };
            }
            self.at += 1;
        } else {
            while self.next().is_some_and(|byte| !b" \t\r\n,:/{}[]\"".contains(&byte)) {
                self.at += 1;
            }
        }
        self.at = self.at.min(bytes.len());
        self.text.get(start..self.at).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn a_member_comes_and_goes_and_nothing_else_moves() {
        for (old, new) in [
            ("{}", "{\n  \"new\": {\n    \"a\": 1\n  }\n}"),
            ("{\n}\n", "{\n  \"new\": {\n    \"a\": 1\n  }\n}\n"),
            ("{\"b\":1e999,\"a\": 2 }", "{\"b\":1e999,\"a\": 2,\"new\":{\"a\":1} }"),
            ("{\r\n\t\"b\": 1\r\n}", "{\r\n\t\"b\": 1,\r\n\t\"new\": {\r\n\t\t\"a\": 1\r\n\t}\r\n}"),
            ("{\n    \"b\": 1, // one\n}", "{\n    \"b\": 1, // one\n    \"new\": {\n        \"a\": 1\n    },\n}"),
            ("{\n  \"b\": 1 // one\n}", "{\n  \"b\": 1, // one\n  \"new\": {\n    \"a\": 1\n  }\n}"),
            ("{ // none\n}", "{ // none\n  \"new\": {\n    \"a\": 1\n  }\n}"),
        ] {
            let added = insert(old, &parse(old).unwrap(), "new", &json!({"a": 1})).unwrap();
            assert_eq!(added, new);
            let removed = remove(&added, &parse(&added).unwrap(), "new").unwrap();
            assert_eq!(removed, if old == "{\n}\n" { "{}\n" } else { old });
        }
    }

    #[test]
    fn a_member_goes_from_anywhere() {
        for (old, new) in [
            ("{\"x\": 1, \"b\": 2}", "{\"b\": 2}"),
            ("{\"b\": 2, \"x\": 1}", "{\"b\": 2}"),
            ("{\n  \"x\": [1],\n  // b\n  \"b\": 2\n}", "{\n  // b\n  \"b\": 2\n}"),
            ("{ // x\n \"x\": 1, \"b\": 2}", "{ // x\n \"b\": 2}"),
            ("{ \"b\": 1, // b\n \"x\": 1}", "{ \"b\": 1 // b\n }"),
        ] {
            let removed = remove(old, &parse(old).unwrap(), "x").unwrap();
            assert_eq!(removed, new);
            parse(&removed).unwrap();
        }
    }

    #[test]
    fn an_element_goes_from_anywhere() {
        for (old, new) in [
            ("[\"x\", 1]", "[1]"),
            ("[1, \"x\"]", "[1]"),
            ("[\"x\"]", "[]"),
            ("[\n  1, // one\n  \"x\", // x\n  2,\n]", "[\n  1, // one\n  // x\n  2,\n]"),
            ("[\n  1,\n  \"x\"\n]", "[\n  1\n]"),
        ] {
            let list = parse(old).unwrap();
            let n = list.elements().iter().position(|one| old[one.span.clone()] == *"\"x\"").unwrap();
            assert_eq!(remove_at(old, &list, n), new);
        }
    }

    #[test]
    fn what_is_not_json_is_an_error() {
        for text in [
            "",
            "{",
            "{\"a\"}",
            "{\"a\": 1,, }",
            "{,}",
            "{\"a\": 1 \"b\": 2}",
            "{\"a\": x}",
            "{} {}",
            "{\"a\": \"\\",
            "/*",
        ] {
            assert!(parse(text).is_err(), "{text}");
        }
        assert!(parse(&"[".repeat(100_000)).is_err());
        assert!(parse("{\"a\": 1, \"a\": 2}").unwrap().get("a").is_err());
    }
}
