//! What the window can ask for. docs/API.md is the specification.

pub mod sharing;

use crate::{
    agents::{AGENTS, Agent},
    app::{App, Settings},
    project::NONE,
    recall::{Question, lock, overlap, recall, same, shown, telling, words_of},
    record::{Body, Field, Id, Link, Message, Note, notes_of, now, project_id},
    store::{Found, NoteView, Page, ProjectView, SessionView, Store},
    text,
};
use anyhow::{Context, Result, bail};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    sync::atomic::Ordering::Relaxed,
    time::Instant,
};

/// Who is looking. An agent never sees what the person hid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    Person,
    Agent,
}

/// Answers one request. `path` is what follows `/api/`.
pub fn handle(
    app: &App,
    viewer: Viewer,
    method: &str,
    path: &str,
    query: &HashMap<String, String>,
    body: &Value,
) -> Result<Value> {
    let parts: Vec<&str> = path.split('/').filter(|part| !part.is_empty()).collect();
    let page = || Page {
        project: query.get("project").filter(|name| !name.is_empty()).cloned(),
        before: query.get("before").and_then(|time| time.parse().ok()),
        limit: query.get("limit").and_then(|limit| limit.parse().ok()).unwrap_or(50usize).clamp(1, 500),
    };
    // Whether what was forgotten is asked for, and nothing else.
    let forgotten = || match query.get("hidden").is_some_and(|hidden| hidden == "true") {
        true if viewer == Viewer::Agent => bail!("Only the user sees what was forgotten"),
        hidden => Ok(hidden),
    };
    match (method, parts.as_slice()) {
        ("GET", ["state"]) => state(app),
        ("GET", ["map"]) => {
            let store = lock(&app.store);
            let all = store.projects()?;
            let projects: Vec<Value> =
                all.iter().filter(|project| viewer == Viewer::Person || !project.hidden).map(project).collect();
            let (notes, _) = store.notes(&Page { limit: usize::MAX, ..Page::default() }, false)?;
            Ok(json!({"projects": projects, "notes": notes_json(&store, viewer, &notes)?}))
        }
        ("GET", ["notes"]) => {
            let store = lock(&app.store);
            let (notes, more) = store.notes(&page(), forgotten()?)?;
            Ok(json!({"notes": notes_json(&store, viewer, &notes)?, "more": more}))
        }
        ("GET", ["notes", id]) => one_note(&lock(&app.store), viewer, id),
        ("GET", ["sessions"]) => {
            let (sessions, more) = lock(&app.store).sessions(&page(), forgotten()?)?;
            Ok(json!({"sessions": sessions.iter().map(session).collect::<Vec<_>>(), "more": more}))
        }
        ("GET", ["sessions", id]) => {
            one_session(&lock(&app.store), viewer, id, query.get("around").map(String::as_str), page().limit)
        }
        ("GET", ["search"]) => search(app, viewer, query, page().project),
        ("GET", ["around"]) => {
            let ids = query.get("ids").map(String::as_str).unwrap_or_default();
            around(&lock(&app.store), viewer, ids, query.get("passage").map(String::as_str))
        }
        ("POST", ["notes"]) => save_note(app, body),
        ("POST", ["mark"]) => {
            let field: Field = serde_json::from_value(body["field"].clone()).context("Which mark?")?;
            let on = yes_or_no(body, "on")?;
            let id = body["id"].as_str().context("Mark what?")?;
            let project = lock(&app.store).projects()?.into_iter().find(|p| project_id(&p.name).as_str() == id);
            let target = match &project {
                Some(project) => project_id(&project.name),
                None => target(&lock(&app.store), id)?,
            };
            let mut store = lock(&app.store);
            let hid = match store.find(target.as_str())? {
                Some(Found::Note(chosen)) if field == Field::Confirmed && on => store.confirm(&chosen)?,
                _ => {
                    store.write(vec![Body::Mark { target, field, on }])?;
                    vec![]
                }
            };
            drop(store);
            if project.is_some() && field == Field::Hidden && !on {
                app.read_again();
            }
            app.tell("memory");
            Ok(json!({"hid": hid}))
        }
        ("GET", ["erase"]) => {
            would_erase(&lock(&app.store), query.get("id").map(String::as_str).context("Erase what?")?)
        }
        ("POST", ["erase"]) => erase(app, body),
        ("POST", ["agents", id]) => {
            let agent = Agent::find(id)?;
            let program = std::env::current_exe()?;
            agent.connect(yes_or_no(body, "connected")?.then_some(program.as_path()))?;
            app.tell("agents");
            state(app)
        }
        ("POST", ["models"]) => {
            let on = yes_or_no(body, "on")?;
            app.change_settings(|settings| settings.models = on)?;
            app.models_now.ring();
            app.tell("models");
            Ok(json!({}))
        }
        ("GET", ["activity"]) => Ok(json!({"activity": *lock(&app.activity)})),
        ("POST", ["settings"]) => {
            let given = |name: &str| body.get(name).map(|_| yes_or_no(body, name)).transpose();
            let (cards, floating, auto) = (given("cards")?, given("floating")?, given("autoApprove")?);
            let pictures = given("floatingInPictures")?;
            let after =
                body.get("floatingAfter").map(|time| time.as_i64().context("floatingAfter is a time")).transpose()?;
            let window = match body.get("window") {
                Some(Value::Object(window)) if body["window"].to_string().len() <= 4096 => Some(window.clone()),
                Some(_) => bail!("window must be an object of at most 4 KB"),
                None => None,
            };
            app.change_settings(|settings| {
                settings.cards = cards.unwrap_or(settings.cards);
                settings.set_float(floating, auto);
                // Turning it on also ends the time it was hidden for.
                let hidden = if floating == Some(true) { 0 } else { settings.floating_after };
                settings.floating_after = after.unwrap_or(hidden);
                settings.floating_in_pictures = pictures.unwrap_or(settings.floating_in_pictures);
                settings.window = window.unwrap_or(std::mem::take(&mut settings.window));
            })?;
            app.tell("settings");
            Ok(settings_json(&lock(&app.settings)))
        }
        (_, ["sharing", rest @ ..]) => sharing::handle(app, method, rest, query, body),
        _ => bail!("There is nothing at {path}"),
    }
}

fn yes_or_no(body: &Value, name: &str) -> Result<bool> {
    body[name].as_bool().with_context(|| format!("Say true or false in {name}"))
}

fn state(app: &App) -> Result<Value> {
    let store = lock(&app.store);
    let (sessions, messages, notes) = app.as_far_as_possible(store.counts())?;
    let every = Page { limit: usize::MAX, ..Page::default() };
    let (all, _) = app.as_far_as_possible(store.notes(&every, false))?;
    let review =
        all.iter().filter(|view| !(view.confirmed || view.accepted) || !view.conflicts_with.is_empty()).count();
    let projects = app.as_far_as_possible(store.projects())?.len();
    let counts =
        json!({"projects": projects, "sessions": sessions, "messages": messages, "notes": notes, "review": review});
    let by_agent: HashMap<String, i64> = app.as_far_as_possible(store.sessions_by_agent())?.into_iter().collect();
    let computer = json!({"id": store.me(), "name": app.name});
    let waiting = app.as_far_as_possible(store.waiting(0))?.1;
    // The rest looks at files. Nobody should wait for that.
    drop(store);

    let agents: Vec<Value> = AGENTS
        .iter()
        .map(|agent| {
            json!({"id": agent.id, "name": agent.name, "installed": agent.is_installed(), "connected": agent.is_connected(),
                   "sessions": by_agent.get(agent.id).unwrap_or(&0), "note": agent.note})
        })
        .collect();
    let (done, total) = app.models.progress();
    let (models, failed) = {
        let download = lock(&app.download);
        match (lock(&app.settings).models, app.models.ready()) {
            (false, _) => ("off", None),
            (_, true) => ("ready", None),
            _ if download.is_running => ("downloading", None),
            _ => ("missing", download.failed.clone()),
        }
    };
    let (error, next) = failed.unzip();
    let bytes: u64 = ["memory.db", "memory.db-wal"]
        .iter()
        .filter_map(|name| app.home.path(name).metadata().ok())
        .map(|data| data.len())
        .sum();
    let settings = lock(&app.settings).clone();
    Ok(json!({
        "version": env!("CARGO_PKG_VERSION"),
        "computer": computer,
        "counts": counts,
        "indexing": {"reading": app.is_reading(), "done": app.progress.done.load(Relaxed), "total": app.progress.total.load(Relaxed)},
        "models": {"state": models, "done": done, "total": total, "waiting": waiting, "error": error, "next": next},
        "damage": app.damage(),
        "agents": agents,
        "sharing": app.share.sharing(),
        // Not the code or the numbers: an agent can read this too.
        "pairing": app.share.pairing().stage,
        "settings": settings_json(&settings),
        "folder": app.home.folder(),
        "bytes": bytes,
    }))
}

fn settings_json(settings: &Settings) -> Value {
    json!({"cards": settings.cards, "floating": settings.floats(), "floatingAfter": settings.floating_after,
           "floatingInPictures": settings.floating_in_pictures, "autoApprove": settings.auto_approve,
           "window": settings.window})
}

fn project(view: &ProjectView) -> Value {
    json!({"id": project_id(&view.name), "name": view.name, "sessions": view.sessions, "messages": view.messages,
           "notes": view.notes, "last": view.last, "hidden": view.hidden})
}

fn session(view: &SessionView) -> Value {
    let session = &view.session;
    json!({"id": session.id, "agent": session.agent, "native": session.native, "project": session.project, "title": session.title,
           "started": session.started, "last": view.last, "messages": view.messages, "computer": view.computer, "hidden": view.hidden})
}

fn message(store: &Store, message: &Message) -> Result<Value> {
    Ok(
        json!({"id": message.id, "session": message.session, "who": message.who, "said": message.said, "text": message.text,
              "hidden": store.is_message_hidden(message)?}),
    )
}

fn may_see(viewer: Viewer, hidden: bool) -> bool {
    viewer == Viewer::Person || !hidden
}

fn note(store: &Store, viewer: Viewer, view: &NoteView) -> Result<Value> {
    let note = &view.note;
    let mut replaces = vec![];
    for id in &note.replaces {
        if let Some(Found::Note(old)) = store.find(id.as_str())?
            && may_see(viewer, old.hidden)
        {
            replaces.push(json!({"id": old.note.id, "text": old.note.text, "made": old.note.made}));
        }
    }
    let used = store.uses(&note.id)?.map(|(times, at)| json!({"times": times, "at": at}));
    Ok(json!({
        "id": note.id, "text": note.text, "about": note.about, "project": note.project, "quote": note.quote, "source": view.source,
        "agent": note.agent, "computer": view.computer, "made": note.made, "confirmed": view.confirmed, "accepted": view.accepted,
        "hidden": view.hidden, "used": used,
        "replaces": replaces, "replacedBy": view.replaced_by, "conflictsWith": view.conflicts_with,
    }))
}

fn notes_json(store: &Store, viewer: Viewer, views: &[NoteView]) -> Result<Vec<Value>> {
    views.iter().map(|view| note(store, viewer, view)).collect()
}

fn find_note(store: &Store, id: &str) -> Result<NoteView> {
    match store.find(id)? {
        Some(Found::Note(view)) => Ok(view),
        _ => bail!("This note no longer exists"),
    }
}

fn one_note(store: &Store, viewer: Viewer, id: &str) -> Result<Value> {
    let view = find_note(store, id)?;
    if !may_see(viewer, view.hidden) {
        bail!("This note no longer exists");
    }
    // Oldest last, and never round in a circle.
    let mut history = vec![];
    let mut next = VecDeque::from(view.note.replaces.clone());
    let mut seen = HashSet::from([view.note.id.clone()]);
    while let Some(id) = next.pop_front().filter(|_| seen.len() < 200) {
        if seen.insert(id.clone())
            && let Some(Found::Note(old)) = store.find(id.as_str())?
        {
            next.extend(old.note.replaces.clone());
            if may_see(viewer, old.hidden) {
                history.push(old);
            }
        }
    }
    history.sort_by_key(|old| Reverse(old.note.made));
    let source = source(store, viewer, &view)?;
    let words = source.as_ref().map(|said| message(store, said)).transpose()?;
    let talk = source.map(|said| store.session(&said.session)).transpose()?.flatten();
    let newer = newer(store, viewer, &view)?.map(|new| note(store, viewer, &new)).transpose()?;
    Ok(
        json!({"note": note(store, viewer, &view)?, "newer": newer, "history": notes_json(store, viewer, &history)?, "message": words, "session": talk.as_ref().map(session)}),
    )
}

/// The message a note came from.
fn source(store: &Store, viewer: Viewer, view: &NoteView) -> Result<Option<Message>> {
    match view.source.as_ref().map(|id| store.find(id.as_str())).transpose()?.flatten() {
        Some(Found::Message(said)) if may_see(viewer, store.is_message_hidden(&said)?) => Ok(Some(said)),
        _ => Ok(None),
    }
}

/// The note that replaced this one.
fn newer(store: &Store, viewer: Viewer, view: &NoteView) -> Result<Option<NoteView>> {
    let newer = view.replaced_by.as_ref().map(|id| find_note(store, id.as_str())).transpose()?;
    Ok(newer.filter(|new| may_see(viewer, new.hidden)))
}

/// So many notes that lie near what a call touched are named with it.
const NEAR: usize = 3;

/// A small piece of the map, for one call of an agent: what has these ids, as far as it is still there, the project that
/// most of it belongs to with the notes nearest to it, and the sentence that was found. It also says whether this viewer
/// may change them.
fn around(store: &Store, viewer: Viewer, ids: &str, passage: Option<&str>) -> Result<Value> {
    let (mut notes, mut sessions): (Vec<NoteView>, Vec<SessionView>) = (vec![], vec![]);
    for id in ids.split(',').take(100) {
        let found = match store.find(id) {
            Ok(Some(Found::Message(message))) if may_see(viewer, store.is_message_hidden(&message)?) => {
                store.session(&message.session)?.map(Found::Session)
            }
            Ok(Some(Found::Message(_))) => None,
            other => other.unwrap_or_default(),
        };
        match found {
            Some(Found::Note(view)) if may_see(viewer, view.hidden) => notes.push(view),
            Some(Found::Session(view)) if may_see(viewer, view.hidden) && !sessions.contains(&view) => {
                sessions.push(view)
            }
            _ => {}
        }
    }
    let places: Vec<Option<String>> = (notes.iter().map(|view| view.note.project.clone()))
        .chain(sessions.iter().map(|view| Some(view.session.project.clone())))
        .collect();
    // Of two with as much of it, the first.
    let place = places.iter().rev().max_by_key(|one| places.iter().filter(|other| other == one).count());
    let place = place.cloned().flatten();
    // A chat outside of any project is no place. There it is what the first note is about.
    let place = place.filter(|name| name != NONE);
    let is_outside = place.is_none() && places.first().is_some_and(|first| first.as_deref() == Some(NONE));
    let page = Page { project: place.clone(), before: None, limit: usize::MAX };
    let mut near = store.notes(&page, false)?.0;
    let subject = is_outside.then(|| notes.first().and_then(|view| subject(&view.note, &near))).flatten();
    near.retain(|view| match &subject {
        Some(name) => is_about(&view.note, name),
        None => view.note.project.clone().filter(|name| name != NONE) == place,
    });
    let all = near.len();

    let mut found = vec![];
    for (i, view) in notes.iter().enumerate() {
        let newer = newer(store, viewer, view)?;
        let now = newer.as_ref().unwrap_or(view);
        let from = match source(store, viewer, now)? {
            Some(said) => store.session(&said.session)?.filter(|talk| !talk.hidden),
            None => None,
        };
        near.retain(|other| other.note.id != now.note.id);
        if i == 0 {
            // Newest first, but before those what disagrees with it and what is about the same.
            let same = |other: &NoteView| other.note.about.iter().any(|name| now.note.about.contains(name));
            near.sort_by_key(|other| (!now.conflicts_with.contains(&other.note.id), !same(other)));
        }
        let newer = newer.as_ref().map(|new| note(store, viewer, new)).transpose()?;
        found.push(json!({"note": note(store, viewer, view)?, "newer": newer, "from": from.as_ref().map(session)}));
    }
    near.truncate(NEAR);
    Ok(json!({
        "notes": found,
        "sessions": sessions.iter().map(session).collect::<Vec<_>>(),
        "place": {"project": place, "subject": subject, "notes": all},
        "near": notes_json(store, viewer, &near)?,
        "passage": passage.map(|place| words_at(store, viewer, place)).transpose()?.flatten(),
        "mayChange": viewer == Viewer::Person,
    }))
}

/// The same name, however it is written.
fn is_about(note: &Note, name: &str) -> bool {
    note.about.iter().any(|one| one.trim().to_lowercase() == name.trim().to_lowercase())
}

/// The first thing a note is about that others are about too, or else the first.
fn subject(note: &Note, all: &[NoteView]) -> Option<String> {
    let is_shared = |name: &&String| all.iter().any(|view| view.note.id != note.id && is_about(&view.note, name));
    note.about.iter().find(is_shared).or(note.about.first()).cloned()
}

/// Where a sentence is in what somebody said, so that it can be read again as long as it is there.
pub fn passage(message: &Message, sentence: Range<usize>) -> String {
    format!("{}.{}.{}", message.id, sentence.start, sentence.end)
}

fn words_at(store: &Store, viewer: Viewer, place: &str) -> Result<Option<Value>> {
    let mut parts = place.split('.');
    let id = parts.next().unwrap_or_default();
    let (Some(start), Some(end)) =
        (parts.next().and_then(|n| n.parse().ok()), parts.next().and_then(|n| n.parse().ok()))
    else {
        return Ok(None);
    };
    let Ok(Some(Found::Message(message))) = store.find(id) else { return Ok(None) };
    if viewer == Viewer::Agent && store.is_message_hidden(&message)? {
        return Ok(None);
    }
    let words = message.text.get(start..end);
    Ok(words.map(
        |text| json!({"text": unmarked(text), "message": message.id, "session": message.session, "who": message.who}),
    ))
}

fn one_session(store: &Store, viewer: Viewer, id: &str, around: Option<&str>, limit: usize) -> Result<Value> {
    let person = viewer == Viewer::Person;
    let view = match store.find(id)? {
        Some(Found::Session(view)) if person || !view.hidden => view,
        _ => bail!("This session no longer exists"),
    };
    let from = match around.map(|id| store.find(id)).transpose()?.flatten() {
        Some(Found::Message(message)) if message.session == view.session.id => Some(message),
        _ => None,
    };
    // One place is kept for the message itself.
    let back = (limit - 1) / 2;
    let mut before = store.messages(&view.session.id, from.as_ref(), true, back + 1, person)?;
    let more_before = before.len() > back;
    if more_before {
        before.remove(0);
    }
    let ahead = limit - before.len();
    let mut after = store.messages(&view.session.id, from.as_ref(), false, ahead + 1, person)?;
    let more_after = after.len() > ahead;
    after.truncate(ahead);
    let messages: Vec<Value> = before.iter().chain(&after).map(|m| message(store, m)).collect::<Result<_>>()?;
    Ok(json!({"session": session(&view), "messages": messages, "before": more_before, "after": more_after}))
}

fn search(app: &App, viewer: Viewer, query: &HashMap<String, String>, project: Option<String>) -> Result<Value> {
    let start = Instant::now();
    let words = query.get("q").map(|q| q.trim()).unwrap_or_default();
    let terms = text::terms(words);
    let telling = telling(&terms);
    let typing = query.get("typing").is_some_and(|typing| typing == "true");
    let mut hits = vec![];
    let mut weak = false;
    // While the person types, only words count, and the last one may be unfinished.
    if typing {
        let store = lock(&app.store);
        let among = project.map(|project| store.items_of(Some(&project), None)).transpose()?;
        let mut seen: Vec<Found> = vec![];
        for (item, _) in store.matching(&terms, true, among.as_ref(), 100)? {
            let Some(found) = shown(&store, item)?.filter(|found| !seen.iter().any(|other| same(other, found))) else {
                continue;
            };
            let session = if let Found::Message(m) = &found { store.session(&m.session)? } else { None };
            let words = words_of(&found);
            let from = marks(words, &telling, true).first().map_or(0, |mark| mark.start);
            let range = text::floor(words, from.saturating_sub(60))..text::floor(words, from + 200);
            hits.push(hit(&store, viewer, &found, session.as_ref(), range, &telling, true)?);
            seen.push(found);
            if hits.len() == 30 {
                break;
            }
        }
    } else {
        let question = Question { text: words.into(), project, ..Question::default() };
        let answer = recall(&app.store, app.models(), &question)?;
        weak = answer.weak;
        let store = lock(&app.store);
        for one in &answer.hits {
            hits.push(hit(&store, viewer, &one.found, one.session.as_ref(), one.range.clone(), &telling, false)?);
        }
    }
    Ok(json!({"nothing": hits.is_empty(), "weak": weak, "hits": hits, "ms": start.elapsed().as_millis() as u64}))
}

/// Where words of the question are in a text, in bytes, in any of their forms. With `typing`, the last word may be
/// unfinished.
fn marks(text: &str, terms: &[String], typing: bool) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    for word in text.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()) {
        let start = word.as_ptr() as usize - text.as_ptr() as usize;
        let lower = word.to_lowercase();
        if lower.len() != word.len() || word.chars().any(text::is_cjk) {
            // No spaces between words: every place counts.
            out.extend(
                terms
                    .iter()
                    .flat_map(|term| word.match_indices(term.as_str()))
                    .map(|(at, term)| start + at..start + at + term.len()),
            );
        } else if terms.iter().any(|term| text::stem(&lower) == text::stem(term))
            || typing && terms.last().is_some_and(|term| lower.starts_with(term.as_str()))
        {
            out.push(start..start + word.len());
        }
    }
    out.sort_by_key(|range| range.start);
    out.dedup_by(|next, last| {
        let touches = next.start <= last.end;
        if touches {
            last.end = last.end.max(next.end);
        }
        touches
    });
    out
}

/// What the list shows of a text: from the sentence that has most of the question, without the signs of Markdown.
fn excerpt(text: &str, range: Range<usize>, terms: &[String]) -> String {
    let part = &text[range.clone()];
    let best = text::sentences(part).into_iter().rev().max_by_key(|sentence| overlap(&part[sentence.clone()], terms));
    let from = best.map_or(0, |sentence| sentence.start);
    let lines = part[from..text::floor(part, from + 400)].lines().map(unmarked);
    let dots = if range.start + from > 0 { "…" } else { "" };
    format!("{dots}{}", lines.collect::<Vec<_>>().join("\n"))
}

/// A line without the signs of Markdown.
fn unmarked(line: &str) -> String {
    let line = line.trim_start_matches(['#', ' ']);
    line.strip_prefix("- ").or(line.strip_prefix("* ")).unwrap_or(line).replace("**", "").replace('`', "")
}

fn hit(
    store: &Store,
    viewer: Viewer,
    found: &Found,
    view: Option<&SessionView>,
    range: Range<usize>,
    terms: &[String],
    typing: bool,
) -> Result<Value> {
    let words = excerpt(words_of(found), range, terms);
    // The window counts as JavaScript does.
    let place = |at: usize| words[..at].encode_utf16().count();
    let marks: Vec<[usize; 2]> =
        marks(&words, terms, typing).into_iter().map(|mark| [place(mark.start), place(mark.end)]).collect();
    Ok(match found {
        Found::Note(view) => json!({"kind": "note", "id": view.note.id, "text": words, "marks": marks, "session": null,
            "note": note(store, viewer, view)?, "who": null, "at": view.note.made, "project": view.note.project}),
        Found::Message(message) => json!({"kind": "message", "id": message.id, "text": words, "marks": marks,
            "session": view.map(session), "note": null, "who": message.who, "at": message.said,
            "project": view.map(|view| &view.session.project)}),
        Found::Session(_) => Value::Null,
    })
}

/// More than a sentence belongs in the project's own documents.
pub const LONGEST_NOTE: usize = 1000;

fn save_note(app: &App, body: &Value) -> Result<Value> {
    // A wrong type is a mistake to report, not something left out.
    let text_in = |name: &str| match &body[name] {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.trim()).filter(|text| !text.is_empty()).map(String::from)),
        _ => bail!("{name} must be text"),
    };
    let text = text_in("text")?.context("Write a sentence first")?;
    if text.chars().count() > LONGEST_NOTE {
        bail!("A note has at most {LONGEST_NOTE} characters");
    }
    let about = match &body["about"] {
        Value::Null => vec![],
        list => serde_json::from_value(list.clone()).context("about must be a list of texts")?,
    };
    let made = match &body["made"] {
        Value::Null => None,
        time => {
            Some(time.as_i64().filter(|time| (0..=now()).contains(time)).context("made must be a time in the past")?)
        }
    };
    let agent = text_in("agent")?;
    if agent.is_none() && !body["agent"].is_null() {
        bail!("agent must be a name, or left out for a note of the person");
    }
    let mut store = lock(&app.store);
    let old = text_in("replaces")?.map(|id| find_note(&store, &id)).transpose()?;
    let id = match (&agent, made) {
        // The same note brought in twice is one note, and one that was erased stays away.
        (Some(agent), Some(made)) => Id::of(&["note", agent, &made.to_string(), &text]),
        _ => Id::random(),
    };
    let (quote, links, mut replaces) = match &old {
        Some(old) => (old.note.quote.clone(), store.links_of(&old.note.id)?, old.note.line()),
        None => Default::default(),
    };
    replaces.retain(|old| *old != id);
    let new = Note {
        id: id.clone(),
        text,
        about,
        project: text_in("project")?,
        quote,
        replaces,
        agent,
        made: made.unwrap_or_else(now),
    };
    let mut bodies: Vec<Body> = links.into_iter().map(|link| Body::Link(Link { note: id.clone(), ..link })).collect();
    // What the person writes is confirmed. What an agent wrote somewhere else waits for them.
    if new.agent.is_none() {
        bodies.push(Body::Mark { target: id.clone(), field: Field::Confirmed, on: true });
    }
    bodies.push(Body::Note(new));
    store.write(bodies)?;
    let saved = note(&store, Viewer::Person, &find_note(&store, id.as_str())?)?;
    drop(store);
    app.tell("memory");
    Ok(saved)
}

/// The full id of a note, session or message.
pub fn target(store: &Store, id: &str) -> Result<Id> {
    Ok(match store.find(id)?.with_context(|| format!("There is nothing with the id {id}"))? {
        Found::Note(view) => view.note.id,
        Found::Message(message) => message.id,
        Found::Session(view) => view.session.id,
    })
}

/// What goes when this is erased: of a project everything in it, and otherwise the thing itself.
fn part_of(store: &Store, id: &str) -> Result<Vec<Id>> {
    let project = store.projects()?.into_iter().find(|project| project_id(&project.name).as_str() == id);
    Ok(match project {
        Some(project) => store.ids_of(&project.name)?,
        None => vec![target(store, id)?],
    })
}

/// How much an erasure would take, for the question before it. `taken` are the other notes that came from it.
fn would_erase(store: &Store, id: &str) -> Result<Value> {
    let targets = part_of(store, id)?;
    let (mut sessions, mut messages, mut notes) = (0, 0, 0);
    let mut taken = HashSet::new();
    for target in &targets {
        match store.find(target.as_str())? {
            Some(Found::Session(view)) => (sessions, messages) = (sessions + 1, messages + view.messages),
            Some(Found::Message(_)) => messages += 1,
            Some(Found::Note(_)) => notes += 1,
            None => {}
        }
        taken.extend(store.notes_from(target)?);
    }
    let taken = taken.iter().filter(|note| !targets.contains(note)).count();
    Ok(json!({"sessions": sessions, "messages": messages, "notes": notes, "taken": taken}))
}

fn erase(app: &App, body: &Value) -> Result<Value> {
    let id = body["id"].as_str().context("Erase what?")?;
    let notes = yes_or_no(body, "notes")?;
    let mut store = lock(&app.store);
    let targets = part_of(&store, id)?;
    let with_notes = targets.iter().filter(|_| notes).map(notes_of).collect::<Vec<_>>();
    store.write(targets.into_iter().chain(with_notes).map(|target| Body::Erased { target }).collect())?;
    drop(store);
    app.tell("memory");
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::record::Who;

    #[test]
    fn only_the_words_that_were_asked_for_are_marked() {
        let marked = |text: &'static str, question: &str, typing: bool| -> Vec<&str> {
            marks(text, &telling(&text::terms(question)), typing).into_iter().map(|range| &text[range]).collect()
        };
        let text = "I deployed the website, then its docs. There is an import in it.";
        assert_eq!(marked(text, "how do I deploy the websites", false), ["deployed", "website"]);
        assert_eq!(marked(text, "deploy the web", true), ["deployed", "website"]);
        assert_eq!(marked("Größe: pnpm install, then pnpm-lock", "pnpm größe", false), ["Größe", "pnpm", "pnpm"]);
        assert_eq!(marked("我们用 pnpm 安装依赖。", "安装依赖", false), ["安装依赖"]);
    }

    #[test]
    fn the_list_shows_the_sentence_that_answers() {
        let text = "Done.\n## Next\nThe **tag** starts `release.yml`. Wait for it.";
        assert_eq!(excerpt(text, 0..text.len(), &["tag".into()]), "…The tag starts release.yml. Wait for it.");
        assert_eq!(unmarked("- **Charts** cover 25 km"), "Charts cover 25 km");
        assert_eq!(excerpt("Uses pnpm.", 0..10, &["npm".into()]), "Uses pnpm.");
    }

    #[test]
    fn who_is_written_as_the_window_expects() {
        let who = [Who::Person, Who::Agent, Who::Program];
        assert_eq!(json!(who), json!(["person", "agent", "program"]));
    }
}
