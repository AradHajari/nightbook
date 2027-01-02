//! Reading a whole topic, and proposing several changes that belong together. docs/DESIGN.md, section 4.

use super::{Client, close_line, is_whole};
use crate::{
    app::App,
    recall::{line_in_topic, lock, note_line},
    record::{Id, now},
    store::{
        Effect, Found, Memory, NoteView, Store,
        plans::{Counts, Part, Plan, Wanted, Wish},
    },
    text,
    topics::{self, UNSORTED, is_in, is_same},
};
use anyhow::{Context, Result, bail};
use serde::Deserialize;
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap, HashSet, VecDeque};

/// So much of a topic or of the map comes at once.
const PART: usize = 4000;
/// So many others that only name a topic are listed.
const NAMED: usize = 20;
/// So many existing memories one chat may change one by one within an hour. The next ones wait in a plan: many small steps
/// are no way around the person.
const SINGLE: usize = 5;
/// So many that a plan leaves out are named to the agent.
const MOST_LEFT: usize = 12;
pub const HOUR: i64 = 60 * 60 * 1000;
/// So many chats are known at a time.
const CHATS: usize = 200;

/// What one chat read and did, as long as the program runs.
#[derive(Default)]
pub struct Chat {
    used: i64,
    /// Each memory as this chat last read it.
    read: HashMap<Id, String>,
    /// When it changed something that was there before.
    changed: VecDeque<i64>,
}

/// What names the chat that asks. Without a name of its own it is the program that the agent started for it.
pub fn chat_of(client: &Client, meta: &Value) -> String {
    let said = meta["threadId"].as_str().or(meta["ai.opencode/sessionID"].as_str());
    let inherited = client.session.as_deref().or(client.thread.as_deref());
    let process = client.process.map(|process| process.to_string());
    let name = said.or(inherited).map(String::from).or(process).unwrap_or_default();
    format!("{} {name}", client.agent)
}

/// Notes that this chat read these as they are now.
pub fn has_read<'a>(app: &App, chat: &str, views: impl IntoIterator<Item = &'a NoteView>) {
    with(app, chat, |chat| chat.read.extend(views.into_iter().map(|view| (view.note.id.clone(), view.version()))));
}

fn with<T>(app: &App, name: &str, then: impl FnOnce(&mut Chat) -> T) -> T {
    let mut chats = lock(&app.chats);
    if !chats.contains_key(name) && chats.len() >= CHATS {
        let oldest = chats.iter().min_by_key(|(_, chat)| chat.used).map(|(name, _)| name.clone());
        oldest.and_then(|name| chats.remove(&name));
    }
    let chat = chats.entry(name.into()).or_default();
    chat.used = now();
    then(chat)
}

// ---- one by one ----

/// Makes what an agent wants, as one step, or nothing if the person has to say yes first: something that they approved would
/// not stand any more, or this chat has changed too many already. What counts is what the change does, which is measured.
/// That it puts its own `copy` away does not count.
pub fn at_once<T>(
    app: &App,
    store: &mut Store,
    chat: &str,
    copy: Option<&Id>,
    change: impl Fn(&mut Store) -> Result<T>,
) -> Result<Option<T>> {
    let (_, effect) = store.trial(&change)?;
    if may_change(app, chat, &effect, copy) { store.keeping("Before a change", change).map(Some) } else { Ok(None) }
}

fn may_change(app: &App, chat: &str, effect: &Effect, copy: Option<&Id>) -> bool {
    let was_approved = |was: &Option<Memory>| was.as_ref().is_some_and(|was| was.confirmed);
    if effect.went().any(|one| was_approved(&one.was)) {
        return false;
    }
    let names =
        |one: &Option<Memory>| one.as_ref().map(|one| (one.title.clone(), one.place.clone(), one.about.clone()));
    let moved = effect.all.iter().filter(|one| one.stood() && one.stands() && was_approved(&one.was));
    let moved = moved.filter(|one| names(&one.was) != names(&one.is)).count();
    let many = moved + effect.went().filter(|one| Some(&one.id) != copy).count();
    with(app, chat, |chat| {
        chat.changed.retain(|at| (0..HOUR).contains(&(now() - at)));
        let may = many == 0 || chat.changed.len() + many <= SINGLE;
        chat.changed.extend(std::iter::repeat_n(now(), if may { many } else { 0 }));
        may
    })
}

/// Puts one change more into the plan that waits for the changes of this chat.
pub fn add_to_plan(store: &mut Store, chat: &str, agent: &str, change: Wanted) -> Result<(Plan, String)> {
    let steps = store.draft(&Wish { changes: vec![change], ..Wish::default() }, agent)?;
    let (plan, _) = store.propose(chat, agent, None, steps, true)?;
    let text = format!(
        "This chat changed {SINGLE} memories one by one within an hour, so this change was not made. It waits for the user in a plan [{}], with {}.",
        plan.id.short(),
        match plan.groups.len() {
            1 => "the next ones".into(),
            many => format!("{} others", many - 1),
        }
    );
    Ok((plan, text))
}

// ---- several at once ----

/// What the agent proposes waits for the person. Gives the answer and the plan.
pub fn rearrange(app: &App, client: &Client, chat: &str, arguments: &Value) -> Result<(String, Plan)> {
    // A single change is often sent without the list around it.
    let is_one =
        arguments.get("changes").is_none() && (arguments.get("from").is_some() || arguments.get("to").is_some());
    let one = is_one.then(|| json!({"why": arguments["why"], "changes": [arguments]}));
    let mut wish = Wish::deserialize(one.as_ref().unwrap_or(arguments)).context(
        "Write changes as [{\"from\": [\"first id\", \"second id\"], \"to\": [{\"text\": \"What both say\"}]}], and topics as \
         [{\"from\": \"Projects/Harbor\", \"to\": \"Projects/Marina\"}]",
    )?;
    for id in wish.changes.iter_mut().flat_map(|change| &mut change.from) {
        *id = id.trim_matches(['[', ']']).into();
    }
    wish.changes = wish.changes.into_iter().flat_map(each_moves).collect();
    let mut store = lock(&app.store);
    let mut others = vec![];
    for id in wish.changes.iter().flat_map(|change| &change.from) {
        if let Some(Found::Note(view)) = store.find(id)?
            && view.stands()
            && with(app, chat, |chat| chat.read.get(&view.note.id) != Some(&view.version()))
        {
            others.push(view);
        }
    }
    // Who gives a topic another name has to know what is in it.
    let from: Vec<_> = wish.topics.iter().filter_map(|topic| topics::parse(&topic.from).ok()).collect();
    let mut inside = if from.is_empty() { vec![] } else { store.standing()? };
    inside.retain(|view| {
        from.iter().any(|from| is_in(&view.spot.place, from))
            && !others.iter().any(|other| other.note.id == view.note.id)
            && with(app, chat, |chat| chat.read.get(&view.note.id) != Some(&view.version()))
    });
    if inside.len() > NAMED {
        let names: Vec<String> = wish.topics.iter().map(|topic| format!("\"{}\"", topic.from)).collect();
        bail!("Nothing was proposed: read {} first, and then send the same again", names.join(" and "));
    }
    others.extend(inside);
    if !others.is_empty() {
        has_read(app, chat, &others);
        let lines: Vec<String> = others.iter().map(note_line).collect();
        bail!(
            "Nothing was proposed: this chat has not read these as they are now. If it is still right, send the same again.\n{}",
            lines.join("\n")
        );
    }
    let steps = store.draft(&wish, &client.agent)?;
    let (plan, before) = store.propose(chat, &client.agent, wish.why.as_deref(), steps, false)?;
    let mut text = format!(
        "Plan [{}] waits for the user's yes: {}. Nothing changed yet, and they can leave parts out.",
        plan.id.short(),
        in_short(&plan.counts)
    );
    let left = left_out(&store, &plan)?;
    if !left.is_empty() {
        text += &format!(" {} other {} in the same topics stay as they are.", left.len(), memories(left.len()));
    }
    if before.is_some() {
        text += " It took the place of your plan before it.";
    }
    // Whoever proposes three of twelve has mostly not looked at the others.
    if (1..=MOST_LEFT).contains(&left.len()) {
        let lines: Vec<String> = left.iter().map(close_line).collect();
        text +=
            &format!(" If one of these has to change too, send the whole plan again with it:\n{}", lines.join("\n"));
        has_read(app, chat, left.iter().filter(|view| is_whole(view)));
    }
    drop(store);
    app.tell("memory");
    Ok((text, plan))
}

/// Several memories and one place for them, without a text or title that says what they become: each one moves there as it
/// is.
fn each_moves(change: Wanted) -> Vec<Wanted> {
    match change.to.as_slice() {
        [Part { text: None, title: None, place: Some(_), .. }] if change.from.len() > 1 => {}
        _ => return vec![change],
    }
    change.from.into_iter().map(|id| Wanted { from: vec![id], to: change.to.clone() }).collect()
}

/// In the words of the window: `12 memories become 7 (3 merged, 2 reworded)`, or `2 memories moved` where the number of
/// memories says nothing.
pub fn in_short(counts: &Counts) -> String {
    let Counts { before, after, merged, reworded, moved, renamed, split, forgotten, added } = *counts;
    let parts = [
        (merged, "merged"),
        (reworded, "reworded"),
        (moved, "moved"),
        (renamed, "renamed"),
        (split, "split"),
        (forgotten, if forgotten == 1 { "goes" } else { "go" }),
        (added, "new"),
    ];
    let parts: Vec<(usize, &str)> = parts.into_iter().filter(|(many, _)| *many > 0).collect();
    let others = |parts: &[(usize, &str)]| {
        parts.iter().map(|(many, what)| format!("{many} {what}")).collect::<Vec<_>>().join(", ")
    };
    let Some(((many, what), rest)) = parts.split_first() else { return "Only names change".into() };
    if before != after && before > 0 && after > 0 {
        let verb = if before == 1 { "becomes" } else { "become" };
        return format!("{before} {} {verb} {after} ({})", memories(before), others(&parts));
    }
    let first = if *what == "new" {
        format!("{many} new {}", memories(*many))
    } else {
        format!("{many} {} {what}", memories(*many))
    };
    if rest.is_empty() { first } else { format!("{first}, {}", others(rest)) }
}

pub fn memories(many: usize) -> &'static str {
    if many == 1 { "memory" } else { "memories" }
}

/// The memories of the topics that a plan touches which are not in it.
fn left_out(store: &Store, plan: &Plan) -> Result<Vec<NoteView>> {
    let before = || plan.groups.iter().flat_map(|group| &group.before);
    let named: HashSet<&Id> = before().map(|seen| &seen.id).collect();
    let moved: Vec<&Vec<String>> = plan.groups.iter().filter_map(|group| group.from.as_ref()).collect();
    let places: Vec<&[String]> = before()
        .filter(|seen| seen.place.len() > 1)
        .map(|seen| &seen.place[..2])
        .chain(moved.iter().map(|from| &from[..]))
        .collect();
    let is_left = |view: &NoteView| {
        let place = &view.spot.place;
        places.iter().any(|topic| is_in(place, topic))
            && !moved.iter().any(|from| is_in(place, from))
            && !named.contains(&view.note.id)
    };
    let mut left = store.standing()?;
    left.retain(is_left);
    Ok(left)
}

// ---- reading ----

/// The map, or a topic by its place or by its name, or nothing if there is none. `:2` after it asks for the second part.
pub fn read(app: &App, chat: &str, what: &str) -> Result<Option<String>> {
    let mut store = lock(&app.store);
    let numbered = what.rsplit_once(':').and_then(|(name, part)| Some((name.trim(), part.parse().ok()?)));
    let (name, part): (&str, usize) = numbered.unwrap_or((what, 1));
    let (head, lines) = if is_same(name, "map") {
        map(&store)?
    } else {
        let Some(place) = place_called(&store, name)? else { return Ok(None) };
        topic(&mut store, &place)?
    };
    // Whole lines, and every part says that there is another one.
    let (mut parts, mut left) = (vec![vec![]], PART);
    for line in lines {
        let cost = text::tokens(&line.0) + 1;
        if cost > left {
            parts.push(vec![]);
            left = PART;
        }
        left = left.saturating_sub(cost);
        parts.last_mut().unwrap().push(line);
    }
    let many = parts.len();
    if part == 0 || part > many {
        bail!("{name} has {many} {}", if many == 1 { "part" } else { "parts" });
    }
    let mut out = if many > 1 { format!("{head} Part {part} of {many}.") } else { head };
    for (line, view) in &parts[part - 1] {
        out += &format!("\n{line}");
        has_read(app, chat, view);
    }
    if part < many {
        out += &format!("\nThe next part: read \"{name}:{}\".", part + 1);
    }
    Ok(Some(out))
}

/// Lines, each with the memory that it says in full.
type Lines = Vec<(String, Option<NoteView>)>;

fn place_called(store: &Store, name: &str) -> Result<Option<Vec<String>>> {
    let topics = store.topics()?;
    if is_same(name, UNSORTED) {
        return Ok(Some(vec![UNSORTED.into()]));
    }
    let Ok(place) = topics::parse(name) else { return Ok(None) };
    if topics.count(&place) > 0 {
        return Ok(Some(topics.spelled(&place)));
    }
    let mut all = if place.len() == 1 { topics.called(&place[0]) } else { vec![] };
    if all.len() > 1 {
        let all: Vec<String> = all.iter().map(|place| topics::write(place)).collect();
        bail!("Which one? {}", all.join(", "));
    }
    Ok(all.pop())
}

/// Every memory in a topic, those elsewhere that are about it, and which others name it.
fn topic(store: &mut Store, place: &[String]) -> Result<(String, Lines)> {
    let mut all = store.standing()?;
    all.sort_by_key(|view| (view.note.made, view.note.id.clone()));
    let (here, others): (Vec<_>, Vec<_>) = all.into_iter().partition(|view| is_in(&view.spot.place, place));
    let mut inside: BTreeMap<Vec<String>, Vec<NoteView>> = BTreeMap::new();
    for view in here {
        inside.entry(view.spot.place.clone()).or_default().push(view);
    }
    let many: usize = inside.values().map(Vec::len).sum();
    let counts = inside.iter().filter(|(topic, _)| topic.len() > place.len());
    let counts: Vec<String> =
        counts.map(|(topic, views)| format!("{} {}", topic[place.len()..].join(" › "), views.len())).collect();
    let counts = if counts.is_empty() { String::new() } else { format!(" ({})", counts.join(", ")) };
    let head = format!("{}: {many} {}{counts}.", topics::write(place), memories(many));

    let mut lines: Lines = vec![];
    for (topic, views) in inside {
        if topic.len() > place.len() {
            lines.push((format!("\n{}:", topics::write(&topic)), None));
        }
        lines.extend(views.into_iter().map(|view| (line_in_topic(&view), Some(view))));
    }
    let name = text::exact(&place[place.len() - 1]);
    let (about, others): (Vec<_>, Vec<_>) =
        others.into_iter().partition(|view| view.note.about.iter().any(|about| text::exact(about) == name));
    if !about.is_empty() {
        lines.push(("\nElsewhere, about it:".into(), None));
        lines.extend(about.into_iter().map(|view| (note_line(&view), Some(view))));
    }
    let names_it = |view: &&NoteView| text::holds(&text::exact(&view.note.text), &name);
    let named: Vec<&NoteView> = others.iter().filter(names_it).collect();
    if !named.is_empty() {
        let more = named.len().saturating_sub(NAMED);
        let more = if more > 0 { format!(", and {more} more: recall the name") } else { String::new() };
        let list = named.iter().take(NAMED).map(|view| format!("[{}] {}", view.note.id.short(), view.spot.title));
        lines.push((format!("\nElsewhere, naming it: {}{more}", list.collect::<Vec<_>>().join(", ")), None));
    }
    for plan in store.waiting_plans()? {
        let is_here = plan.groups.iter().any(|group| {
            group.before.iter().any(|seen| is_in(&seen.place, place))
                || group.from.as_ref().is_some_and(|from| is_in(from, place) || is_in(place, from))
        });
        if is_here {
            let why = plan.why.map(|why| format!(" \"{why}\"")).unwrap_or_default();
            let line =
                format!("\nA plan{why} from {} waits for the user here: {}.", plan.agent, in_short(&plan.counts));
            lines.push((line, None));
        }
    }
    Ok((head, lines))
}

/// Every topic with how many memories are in it, and what the person has to sort out.
fn map(store: &Store) -> Result<(String, Lines)> {
    let all = store.standing()?;
    let topics = store.topics()?;
    let mut lines: Lines = vec![];
    for section in topics.inside(&[]) {
        let section = vec![section];
        let inside = |place: &[String]| -> Vec<(Vec<String>, String)> {
            let names = topics.inside(place).into_iter();
            names
                .map(|name| [place, std::slice::from_ref(&name)].concat())
                .map(|place| (place.clone(), counted(&topics, &place)))
                .collect()
        };
        let list = inside(&section).into_iter().map(|(place, line)| {
            let deeper: Vec<String> = inside(&place).into_iter().map(|(_, line)| line).collect();
            if deeper.is_empty() { line } else { format!("{line} ({})", deeper.join(", ")) }
        });
        let list: Vec<String> = list.collect();
        let list = if list.is_empty() { String::new() } else { format!(": {}", list.join(", ")) };
        lines.push((format!("{}{list}", counted(&topics, &section)), None));
    }
    let mut seen = HashSet::new();
    for view in all.iter().filter(|view| !view.conflicts_with.is_empty()) {
        let ids = view.conflicts_with.iter().chain([&view.note.id]);
        if seen.insert(view.note.id.clone()) {
            let ids: Vec<&Id> = ids.collect();
            seen.extend(ids.iter().map(|id| (*id).clone()));
            let ids: Vec<&str> = ids.into_iter().map(Id::short).collect();
            lines.push((format!("Disagree: {}", ids.join(", ")), None));
        }
    }
    Ok((format!("{} {}. Read a topic for what is in it.", all.len(), memories(all.len())), lines))
}

fn counted(topics: &topics::Topics, place: &[String]) -> String {
    format!("{} {}", place[place.len() - 1], topics.count(place))
}
