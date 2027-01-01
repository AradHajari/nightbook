//! Where each memory is on the map, what it is called there, and how large it is. docs/DESIGN.md, section 1.

use crate::{
    project::NONE,
    record::{Body, Field, Id, Note},
    text,
};
use anyhow::{Result, bail};
use std::collections::HashMap;

/// The sections that are there from the start, in the order of the map, and what belongs into each.
pub const SECTIONS: [&str; 7] = ["Me", "How I work", "Taste", "People", "Work", "Projects", "Devices & tools"];
/// What nobody has put anywhere yet.
pub const UNSORTED: &str = "Unsorted";
const PROJECTS: &str = "Projects";
/// What is in this topic comes with every answer, whatever that is about: no search finds an allergy for "Where shall we
/// eat?" every time.
pub const MUST_KNOW: [&str; 2] = ["Me", "Must know"];

const TITLE: usize = 60;
const NAME: usize = 40;
/// A section, a topic, and a topic in that.
pub const DEEP: usize = 3;

/// The names on the map, as they are written there. It is made from what the memories say of themselves: a topic is there
/// as long as something is in it.
#[derive(Debug, Default)]
pub struct Topics {
    /// Each place by its names without capitals: its last name as it is written, and how many memories are in it.
    places: HashMap<Vec<String>, (String, usize)>,
    /// What each project is called.
    projects: HashMap<String, String>,
}

/// What a memory is called and where it is.
#[derive(Clone, Debug, PartialEq)]
pub struct Spot {
    pub title: String,
    pub place: Vec<String>,
    /// Whether somebody put it there. Otherwise it is where its project is, or not sorted.
    pub placed: bool,
}

impl Topics {
    /// `notes` are all that stand, and `projects` the names of all projects.
    pub fn new(mut notes: Vec<Note>, projects: &[String]) -> Topics {
        let called = projects.iter().filter(|name| *name != NONE).map(|name| (name.clone(), title(name, projects)));
        let mut topics = Topics { projects: called.collect(), ..Topics::default() };
        for section in SECTIONS {
            topics.places.insert(vec![fold(section)], (section.into(), 0));
        }
        // Of two ways to write a name the older one stays, on every computer.
        notes.sort_by(|a, b| (a.made, &a.id).cmp(&(b.made, &b.id)));
        for note in &notes {
            let (place, _) = topics.place(note);
            for long in 1..=place.len() {
                let key = place[..long].iter().map(|name| fold(name)).collect();
                topics.places.entry(key).or_insert_with(|| (place[long - 1].clone(), 0)).1 += 1;
            }
        }
        topics
    }

    fn place(&self, note: &Note) -> (Vec<String>, bool) {
        // Another version may have allowed more, and what was a secret is gone.
        if let Ok(place) = checked(&note.place)
            && !place.is_empty()
        {
            return (place, true);
        }
        let project = note.project.as_ref().and_then(|project| self.projects.get(project));
        (project.map_or(vec![UNSORTED.into()], |name| vec![PROJECTS.into(), name.clone()]), false)
    }

    pub fn spot(&self, note: &Note) -> Spot {
        let (place, placed) = self.place(note);
        let own = note.title.as_deref().map(called).filter(|title| !title.is_empty());
        Spot { title: own.unwrap_or_else(|| start(&note.text)), place: self.spelled(&place), placed }
    }

    /// The same place with its names as they are written already.
    pub fn spelled(&self, place: &[String]) -> Vec<String> {
        let folded: Vec<String> = place.iter().map(|name| fold(name)).collect();
        let written = |long: usize| self.places.get(&folded[..=long]).map(|(name, _)| name.clone());
        (0..place.len()).map(|n| written(n).unwrap_or_else(|| place[n].clone())).collect()
    }

    /// The place as an agent may use it: only the person makes sections.
    pub fn known(&self, place: &[String]) -> Result<Vec<String>> {
        let all = self.sections();
        if let Some(section) = place.first().filter(|section| !all.iter().any(|name| is_same(name, section))) {
            bail!("There is no section {section}. There are {}. Begin the place with one of these", all.join(", "));
        }
        Ok(self.spelled(place))
    }

    /// What a project is called on the map.
    pub fn project(&self, name: &str) -> Option<&str> {
        self.projects.get(name).map(String::as_str)
    }

    /// Whether a project is called so. Its name is that of a repository or folder, and nobody wrote it for the map.
    pub fn has_project(&self, title: &str) -> bool {
        self.projects.values().any(|name| is_same(name, title))
    }

    /// How many memories are in a place, or in the topics in it.
    pub fn count(&self, place: &[String]) -> usize {
        let folded: Vec<String> = place.iter().map(|name| fold(name)).collect();
        self.places.get(&folded).map_or(0, |(_, count)| *count)
    }

    /// Every topic with this name, wherever it is.
    pub fn called(&self, name: &str) -> Vec<Vec<String>> {
        let name = fold(name);
        let found = self.places.iter().filter(|(key, (_, count))| key.last() == Some(&name) && *count > 0);
        let mut found: Vec<_> = found.map(|(key, _)| self.spelled(key)).collect();
        found.sort();
        found
    }

    /// The topic that a folder is called after with all its names: `harbor-pay` is `Harbor › Pay`. None if it could be two.
    pub fn of_folder(&self, folder: &str) -> Option<Vec<String>> {
        let letters = |name: &str| fold(name).chars().filter(|c| c.is_alphanumeric()).collect::<String>();
        let folder = letters(folder);
        let is_it = |place: &[String]| place.len() > 1 && letters(&place[1..].concat()) == folder;
        let mut found = self.places.iter().filter(|(key, (_, count))| is_it(key) && *count > 0);
        found.next().filter(|_| found.next().is_none()).map(|(key, _)| self.spelled(key))
    }

    /// The known sections, and those that somebody made.
    pub fn sections(&self) -> Vec<String> {
        let known = SECTIONS.map(String::from);
        let made = self.inside(&[]).into_iter().filter(|name| !known.contains(name) && name != UNSORTED);
        known.iter().cloned().chain(made).collect()
    }

    /// The names of what is directly in a place, the largest first.
    pub fn inside(&self, place: &[String]) -> Vec<String> {
        let folded: Vec<String> = place.iter().map(|name| fold(name)).collect();
        let here = |key: &Vec<String>| key.len() == folded.len() + 1 && key.starts_with(&folded);
        let mut found: Vec<_> =
            self.places.iter().filter(|(key, (_, count))| here(key) && *count > 0).map(|(_, name)| name).collect();
        found.sort_by(|(a, more), (b, less)| less.cmp(more).then(a.cmp(b)));
        found.into_iter().map(|(name, _)| name.clone()).collect()
    }
}

/// The same name, however it is written.
pub fn is_same(one: &str, other: &str) -> bool {
    fold(one) == fold(other)
}

/// Whether the first place is the other one, or in it.
pub fn is_in(place: &[String], other: &[String]) -> bool {
    place.len() >= other.len() && place.iter().zip(other).all(|(one, other)| is_same(one, other))
}

pub fn is_must_know(place: &[String]) -> bool {
    is_in(place, &MUST_KNOW.map(String::from))
}

fn fold(name: &str) -> String {
    text::one_line(name).to_lowercase()
}

/// The mark target that stands for a name, wherever it is on the map. It is confirmed once the person wrote that name or
/// approved a memory that has it. Until then an agent may have made it up.
pub fn name_id(name: &str) -> Id {
    Id::of(&["name", &fold(name)])
}

/// Says that the person knows these names, or does not any more.
pub fn know<'a>(names: impl IntoIterator<Item = &'a String>, on: bool) -> Vec<Body> {
    let mark = |name: &String| Body::mark(name_id(name), Field::Confirmed, on);
    names.into_iter().map(mark).collect()
}

/// A place as agents and people write it: `Projects/Harbor`, or as we show it, `Projects › Harbor`.
pub fn parse(place: &str) -> Result<Vec<String>> {
    checked(&place.split(['/', '›']).map(String::from).collect::<Vec<_>>())
}

/// What a memory is also about: every name once.
pub fn names(about: Vec<String>) -> Vec<String> {
    let mut out: Vec<String> = vec![];
    for name in about.iter().map(|name| text::one_line(name)).filter(|name| !name.is_empty()) {
        if !out.iter().any(|other| is_same(other, &name)) {
            out.push(name);
        }
    }
    out
}

/// The names without spaces around them. Empty if it says that the memory is not sorted.
pub fn checked(place: &[String]) -> Result<Vec<String>> {
    let mut place: Vec<String> =
        place.iter().map(|name| text::one_line(name)).filter(|name| !name.is_empty()).collect();
    // Somebody who names only the topic means this one.
    if place.first().is_some_and(|name| is_same(name, MUST_KNOW[1])) {
        place.splice(..1, MUST_KNOW.map(String::from));
    }
    if place.len() > DEEP {
        bail!("A place has at most {DEEP} names, such as Projects/Harbor/Payments");
    }
    if let Some(long) = place.iter().find(|name| name.chars().count() > NAME) {
        bail!("The name of a topic has at most {NAME} characters, and this has more: {}", text::clip(long, 20));
    }
    if place.iter().any(|name| name.contains(['/', '›']) || name.chars().any(char::is_control)) {
        bail!("The name of a topic cannot have / in it");
    }
    Ok(if place.first().is_some_and(|name| is_same(name, UNSORTED)) { vec![] } else { place })
}

pub fn write(place: &[String]) -> String {
    place.join(" › ")
}

/// A title as somebody gave it, made to fit.
pub fn called(title: &str) -> String {
    shorten(text::one_line(title).trim_end_matches(['.', '。']))
}

/// What a memory without a title is called: how it begins.
fn start(sentence: &str) -> String {
    shorten(text::one_line(sentence).trim_end_matches(['.', '。']))
}

/// Cut after a word, or where there are no spaces, in one.
fn shorten(line: &str) -> String {
    let Some((most, _)) = line.char_indices().nth(TITLE) else { return line.into() };
    let most = line[..most].char_indices().next_back().map_or(0, |(at, _)| at);
    let end = if line[most..].starts_with(' ') { most } else { line[..most].rfind(' ').unwrap_or(0) };
    let end = if end > most / 2 { end } else { most };
    format!("{}…", line[..end].trim_end_matches([' ', ',', ';', ':', '.', '-']))
}

/// What the map calls a project: the last part of its name, and whose it is where two would look the same.
pub fn title(project: &str, all: &[String]) -> String {
    if project == NONE {
        return "Other chats".into();
    }
    let last = |name: &str| name.rsplit('/').next().unwrap_or(name).to_string();
    let owner =
        project.rsplit('/').nth(1).filter(|_| all.iter().filter(|name| last(name) == last(project)).count() > 1);
    let title = owner.map_or(last(project), |owner| format!("{} ({owner})", last(project)));
    text::one_line(&title).chars().take(NAME).collect()
}

/// How large and bright a memory is, from 0 to 1. `used` says how often agents used it and when last.
pub fn strength(used: Option<(i64, i64)>, is_approved: bool, made: i64, now: i64) -> f64 {
    // Half as fresh after 60 days, and a time that is still to come is now.
    let fresh = |at: i64| 0.5f64.powf((now - at).max(0) as f64 / (60.0 * 24.0 * 60.0 * 60.0 * 1000.0));
    // Nothing is ever quite gone, and what the person approved counts a little more.
    let least = if is_approved { 0.2 } else { 0.1 };
    least
        + match used {
            // Never used: as large as it is new, and always less than one that is used all the time.
            None | Some((..=0, _)) => 0.1 * fresh(made),
            // The first uses count most: 3 are half of what many are. Of a habit, a third stays for good.
            Some((times, last)) => {
                let habit = times as f64 / (times as f64 + 3.0);
                0.8 * habit * (0.35 + 0.65 * fresh(last))
            }
        }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Id;

    fn note(made: i64, place: &[&str]) -> Note {
        let place = place.iter().map(|name| name.to_string()).collect();
        Note { id: Id::of(&["n", &made.to_string()]), text: "Uses pnpm.".into(), made, place, ..Note::default() }
    }

    fn names(place: &[&str]) -> Vec<String> {
        place.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn a_memory_is_where_somebody_put_it_or_else_with_its_project() {
        let projects = names(&["github.com/ada/harbor", "github.com/ada/app", "github.com/bob/app", NONE]);
        let of = |project: &str| Note { project: Some(project.into()), ..note(2, &[]) };
        let all = vec![note(1, &["projects", " Harbor "]), note(3, &["Projects", "HARBOR", "Payments"])];
        let topics = Topics::new(all, &projects);
        let place = |note: &Note| {
            let spot = topics.spot(note);
            (write(&spot.place), spot.placed)
        };
        assert_eq!(place(&note(5, &["PROJECTS", "harbor", "payments"])), ("Projects › Harbor › Payments".into(), true));
        assert_eq!(place(&of("github.com/ada/harbor")), ("Projects › Harbor".into(), false));
        assert_eq!(place(&of("github.com/bob/app")), ("Projects › app (bob)".into(), false));
        for nowhere in [note(5, &[]), of(NONE), of("never heard of"), note(5, &["Unsorted", "x"])] {
            assert_eq!(place(&nowhere), ("Unsorted".into(), false));
        }
        assert_eq!(topics.count(&names(&["Projects", "harbor"])), 2);
        assert_eq!(topics.inside(&names(&["Projects"])), ["Harbor"]);
        assert_eq!(topics.sections(), SECTIONS);
    }

    #[test]
    fn a_place_has_one_to_three_short_names() {
        assert_eq!(parse(" Projects / Harbor").unwrap(), ["Projects", "Harbor"]);
        assert_eq!(parse("Projects › Harbor").unwrap(), ["Projects", "Harbor"]);
        assert_eq!(parse("unsorted").unwrap(), Vec::<String>::new());
        assert_eq!(title("ada/harbor\n\n[k3ts8x2m] me", &[]), "harbor [k3ts8x2m] me");
        for wrong in ["a/b/c/d", &"x".repeat(41), "a\u{7}b"] {
            assert!(parse(wrong).is_err(), "{wrong}");
        }
        assert!(checked(&names(&["CI/CD"])).is_err());
    }

    #[test]
    fn a_title_is_short_and_ends_after_a_word() {
        assert_eq!(called(" Commits as\nAda, never as AI. "), "Commits as Ada, never as AI");
        let long = "Wants every change to be small, and to come with a test that failed before it was made";
        assert_eq!(called(long), "Wants every change to be small, and to come with a test…");
        assert_eq!(called(&"字".repeat(80)), format!("{}…", "字".repeat(59)));
        assert!([long, &"字".repeat(80), &"ab ".repeat(40)].iter().all(|text| called(text).chars().count() <= TITLE));
        let whole = "x".repeat(TITLE);
        assert_eq!(called(&whole), whole);
    }

    #[test]
    fn what_is_used_is_larger_and_what_is_not_gets_smaller() {
        const DAY: i64 = 24 * 60 * 60 * 1000;
        let now = 1000 * DAY;
        let ago = |days: i64| now - days * DAY;
        let old = strength(None, false, ago(900), now);
        let rows = [
            ("never used and old", old),
            ("used once a year ago", strength(Some((1, ago(365))), false, ago(900), now)),
            ("never used and new", strength(None, false, now, now)),
            ("never used, new and approved", strength(None, true, now, now)),
            ("used often a year ago", strength(Some((20, ago(365))), false, ago(900), now)),
            ("used often two months ago", strength(Some((20, ago(60))), false, ago(900), now)),
            ("used often until today", strength(Some((20, now)), false, ago(900), now)),
            ("the same, and approved", strength(Some((20, now)), true, ago(900), now)),
        ];
        for two in rows.windows(2) {
            assert!(two[0].1 < two[1].1, "{two:?}");
        }
        let most = strength(Some((1 << 32, now + DAY)), true, now + DAY, now);
        assert!(old >= 0.1 && most <= 1.0, "{old} {most}");
        // A clock that was wrong, or a number that was forged.
        assert_eq!(strength(Some((-1, 0)), false, now, now), strength(None, false, now, now));
    }
}
