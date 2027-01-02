//! What the window can ask for. docs/API.md is the specification.

pub mod sharing;

use crate::{
    agents::{AGENTS, Agent},
    app::{self, App, Named, Settings},
    cuts::GONE,
    project::NONE,
    recall::{self, Hit, Question, heard, is_weak, lock, recall, same, shown, telling, words_of},
    record::{Body, Field, Id, Message, Note, Stamp, Who, now, project_id},
    share::{Needs, Trouble},
    store::{
        Along, Change, Found, Marked, NoteView, Page, ProjectView, SessionView, Store,
        checkpoints::AnotherWay,
        plans::{Moves, Otherwise, Plan},
    },
    text,
    topics::{self, UNSORTED, is_in},
};
use anyhow::{Context, Error, Result, bail};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    cmp::Reverse,
    collections::{BTreeSet, HashMap, HashSet, VecDeque},
    ops::Range,
    sync::atomic::Ordering::Relaxed,
    time::Instant,
};

/// Who is looking. An agent sees only memories, and never what the person hid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Viewer {
    Person,
    Agent,
}

/// What was asked for is not there, or no longer.
#[derive(Debug)]
pub struct Missing(String);

impl std::fmt::Display for Missing {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for Missing {}

/// What should change is not any more as the person read it. An app that shows the window in a frame passes on what it
/// `needs`, and not the status.
pub fn stale() -> Error {
    let text = "This memory was changed since you read it, so nothing was saved".to_owned();
    Trouble { text, help: None, needs: Some(Needs::Reading) }.into()
}

/// The status that says whose fault an error is: nothing is there, something else is there by now, Vixi Memory could
/// not read or write, or the question was wrong.
pub fn status(error: &Error) -> u16 {
    if error.is::<Missing>() {
        404
    } else if error.is::<Otherwise>()
        || error.is::<AnotherWay>()
        || error.downcast_ref::<Trouble>().is_some_and(|trouble| trouble.needs == Some(Needs::Reading))
    {
        409
    } else if app::is_ours(error) {
        500
    } else {
        400
    }
}

/// What an agent may read.
const FOR_AGENTS: [&str; 5] = ["state", "map", "notes", "search", "around"];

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
    if viewer == Viewer::Agent && !(method == "GET" && parts.first().is_some_and(|part| FOR_AGENTS.contains(part))) {
        bail!(Missing(format!("There is nothing at {path}")));
    }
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
            Ok(json!({"notes": notes_json(&store, viewer, &store.standing()?)?}))
        }
        ("GET", ["chats"]) => {
            let projects = lock(&app.store).projects()?;
            Ok(json!({"projects": projects.iter().map(project).collect::<Vec<_>>()}))
        }
        ("GET", ["notes"]) => {
            let store = lock(&app.store);
            let (notes, more) = store.notes(&page(), forgotten()?)?;
            Ok(json!({"notes": notes_json(&store, viewer, &notes)?, "more": more}))
        }
        ("GET", ["notes", id]) => one_note(&lock(&app.store), viewer, id),
        ("PUT", ["notes", id]) => change_note(app, id, body),
        ("POST", ["places"]) => move_topic(app, body),
        ("GET", ["sessions"]) => {
            let (sessions, more) = lock(&app.store).sessions(&page(), forgotten()?)?;
            Ok(json!({"sessions": sessions.iter().map(session).collect::<Vec<_>>(), "more": more}))
        }
        ("GET", ["sessions", id]) => {
            one_session(&lock(&app.store), id, query.get("around").map(String::as_str), page().limit)
        }
        ("GET", ["messages"]) => {
            if !forgotten()? {
                bail!("Messages are read with their conversation. Only the forgotten ones have a list: hidden=true");
            }
            let store = lock(&app.store);
            let (found, more) = store.forgotten_messages(&page())?;
            let one = |(said, talk): &(Message, SessionView)| -> Result<Value> {
                Ok(json!({"message": message(&store, said)?, "session": session(talk)}))
            };
            Ok(json!({"messages": found.iter().map(one).collect::<Result<Vec<_>>>()?, "more": more}))
        }
        ("GET", ["search"]) => search(app, viewer, query, page().project),
        ("GET", ["around"]) => {
            let ids = query.get("ids").map(String::as_str).unwrap_or_default();
            let near = query.get("near").and_then(|near| near.parse().ok()).unwrap_or(NEAR).min(MOST_NEAR);
            around(&lock(&app.store), viewer, ids, near)
        }
        ("POST", ["notes"]) => save_note(app, body),
        ("POST", ["marks"]) => {
            let mut store = lock(&app.store);
            let projects: HashSet<Id> = store.names()?.iter().map(|name| project_id(name)).collect();
            let (mut marks, mut names) = (vec![], vec![]);
            for mark in body["marks"].as_array().context("Which marks?")? {
                let field: Field = serde_json::from_value(mark["field"].clone()).context("Which mark?")?;
                let id = mark["id"].as_str().context("Mark what?")?;
                let on = yes_or_no(mark, "on")?;
                // The sentence of a memory is always the same. Its place may be another one than the person read.
                if let Some(version) = version_in(mark)?
                    && let (Field::Confirmed, true, Some(Found::Note(view))) = (field, on, store.find(id)?)
                    && view.changed == version
                {
                    names.extend(view.spot.place);
                }
                let project = projects.iter().find(|project| project.as_str() == id).cloned();
                marks.push((project.map_or_else(|| target(&store, id), Ok)?, field, on));
            }
            let (hid, changed) = store.keeping("Before a choice", |store| {
                let mut changed = vec![];
                for (id, field, on) in &marks {
                    if store.has_mark(id, *field)? != *on {
                        changed.push(json!({"id": id, "field": field, "on": on}));
                    }
                }
                let Marked { hid, back } = store.mark(&marks)?;
                changed.extend(back.iter().map(|id| json!({"id": id, "field": Field::Hidden, "on": false})));
                store.write(topics::know(&names, true))?;
                Ok((hid, changed))
            })?;
            drop(store);
            if marks.iter().any(|(id, field, on)| *field == Field::Hidden && !on && projects.contains(id)) {
                app.read_again();
            }
            app.changed();
            Ok(json!({"hid": hid, "changed": changed}))
        }
        ("GET", ["plans", id]) => plan_json(lock(&app.store).plan(id)?),
        ("POST", ["plans", id]) => undo(app, id, body),
        ("GET", ["checkpoints"]) => Ok(json!({"checkpoints": lock(&app.store).checkpoints()?})),
        ("GET", ["checkpoints", id]) => {
            let way = lock(&app.store).look_back(id)?;
            Ok(serde_json::to_value(way.with_context(|| no_checkpoint(id))?)?)
        }
        ("POST", ["checkpoints", id]) => {
            let without = match &body["without"] {
                Value::Null => vec![],
                ids => serde_json::from_value(ids.clone()).context("without is a list of ids")?,
            };
            let before = lock(&app.store).go_back(id, mark_in(body)?, &without)?;
            let before = before.with_context(|| no_checkpoint(id))?;
            // A project that is not forgotten any more may have left messages out.
            app.read_again();
            app.changed();
            Ok(json!({"checkpoint": before}))
        }
        ("GET", ["erase"]) => {
            would_erase(&mut lock(&app.store), query.get("id").map(String::as_str).context("Erase what?")?)
        }
        ("POST", ["erase"]) => erase(app, body),
        ("POST", ["repair"]) => Ok(json!({"saved": app.repair()?})),
        ("POST", ["agents", id]) => {
            let agent = Agent::find(id).map_err(|error| Missing(error.to_string()))?;
            if body.get("read").is_some() {
                let read = yes_or_no(body, "read")?;
                app.change_settings(|settings| settings.read(agent.id, read))?;
                app.look_now();
            } else {
                let program = crate::home::program()?;
                agent.connect(yes_or_no(body, "connected")?.then_some(program.as_path()))?;
            }
            app.tell("agents");
            state(app)
        }
        ("POST", ["models"]) => {
            let on = yes_or_no(body, "on")?;
            app.change_settings(|settings| settings.models = on)?;
            // Why it did not work the last time says nothing about this time.
            lock(&app.download).failed = None;
            app.models_now.ring();
            app.tell("models");
            Ok(json!({}))
        }
        ("GET", ["activity"]) => {
            let mut store = lock(&app.store);
            let mut activity = lock(&app.activity);
            // As the memories are called now. What was erased since is not named any more.
            for did in activity.iter_mut() {
                let mut names = vec![];
                for one in &did.notes {
                    if let Some(Found::Note(view)) = store.find(one.id.as_str())? {
                        names.push(Named::from(&view));
                    }
                }
                did.notes = names;
                if let Some(plan) = &mut did.plan
                    && let Some(now) = store.plan(plan.id.as_str())?
                {
                    *plan = now;
                }
            }
            Ok(json!({"activity": *activity}))
        }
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
        _ => bail!(Missing(format!("There is nothing at {path}"))),
    }
}

fn no_checkpoint(id: &str) -> Missing {
    Missing(format!("There is no checkpoint {id} any more"))
}

/// With it, whether this viewer may decide.
fn plan_json(plan: Option<Plan>) -> Result<Value> {
    Ok(serde_json::to_value(plan.with_context(|| Missing("This plan no longer exists".into()))?)?)
}

fn undo(app: &App, id: &str, body: &Value) -> Result<Value> {
    if body["do"] != "undo" {
        bail!("do is undo");
    }
    let groups: Option<Vec<usize>> = serde_json::from_value(body["groups"].clone()).context("Which groups?")?;
    let plan = lock(&app.store).undo_plan(id, groups.as_deref(), mark_in(body)?);
    let plan = plan_json(plan?)?;
    app.changed();
    app.tell("activity");
    Ok(plan)
}

/// What the person saw when they said yes.
fn mark_in(body: &Value) -> Result<&str> {
    body["mark"].as_str().context("Say in mark which state of it you saw")
}

fn yes_or_no(body: &Value, name: &str) -> Result<bool> {
    body[name].as_bool().with_context(|| format!("Say true or false in {name}"))
}

fn state(app: &App) -> Result<Value> {
    let store = lock(&app.store);
    let (sessions, messages, _) = app.as_far_as_possible(store.counts())?;
    let all = app.as_far_as_possible(store.standing())?;
    let review =
        all.iter().filter(|view| !(view.confirmed || view.accepted) || !view.conflicts_with.is_empty()).count();
    let unsorted = all.iter().filter(|view| view.spot.place[0] == UNSORTED).count();
    let mut projects = app.as_far_as_possible(store.names())?;
    projects.retain(|name| name != NONE && store.is_project_hidden(name).is_ok_and(|hidden| !hidden));
    let forgotten = app.as_far_as_possible(store.forgotten())?;
    let by_agent = app.as_far_as_possible(store.sessions_by_agent())?;
    let counts = json!({"projects": projects.len(), "sessions": sessions, "messages": messages, "notes": all.len(), "memories": all.len(),
                        "review": review, "unsorted": unsorted});
    let computer = json!({"id": store.me(), "name": app.name});
    let revision = store.revision;
    let waiting = app.as_far_as_possible(store.waiting(0))?.1;
    // The rest looks at files. Nobody should wait for that.
    drop(store);

    let unread = lock(&app.settings).unread.clone();
    let agents: Vec<Value> = AGENTS
        .iter()
        .map(|agent| {
            let is_off = agent.is_off();
            let note = if is_off { Some("Its own settings switch Vixi Memory off.") } else { agent.note };
            json!({"id": agent.id, "name": agent.name, "installed": agent.is_installed(), "connected": agent.is_connected(),
                   "sessions": by_agent.get(agent.id).unwrap_or(&0), "note": note, "off": is_off,
                   "read": agent.is_readable().then(|| !unread.contains(agent.id))})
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
        "revision": revision,
        "counts": counts,
        "forgotten": forgotten,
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

fn may_see(store: &Store, viewer: Viewer, view: &NoteView) -> Result<bool> {
    Ok(viewer == Viewer::Person || !view.hidden && !recall::is_unsaid(store, view)?)
}

pub fn note(store: &Store, viewer: Viewer, view: &NoteView) -> Result<Value> {
    let note = &view.note;
    let mut replaces = vec![];
    for id in store.came_from(note)? {
        if let Some(Found::Note(old)) = store.find(id.as_str())?
            && may_see(store, viewer, &old)?
        {
            replaces.push(json!({"id": old.note.id, "text": old.note.text, "made": old.note.made}));
        }
    }
    let was = Some(&note.was).filter(|was| !was.is_empty() && **was != [GONE]);
    let quote =
        note.quote.as_ref().filter(|_| viewer == Viewer::Person || !recall::is_quote_gone(store, view).unwrap_or(true));
    let used = store.uses(note)?.map(|(times, at)| json!({"times": times, "at": at}));
    Ok(json!({
        "id": note.id, "title": view.spot.title, "place": view.spot.place, "placed": view.spot.placed, "was": was,
        "changed": view.changed.word(),
        "strength": strength(store, view)?, "text": note.text, "about": note.about, "project": note.project, "quote": quote, "source": view.source,
        "agent": note.agent, "computer": view.computer, "made": note.made, "confirmed": view.confirmed, "accepted": view.accepted,
        "hidden": view.hidden, "used": used, "heard": heard(store, view)?,
        "replaces": replaces, "replacedBy": view.replaced_by, "conflictsWith": view.conflicts_with,
    }))
}

fn notes_json(store: &Store, viewer: Viewer, views: &[NoteView]) -> Result<Vec<Value>> {
    let mut all = vec![];
    for view in views {
        if may_see(store, viewer, view)? {
            all.push(note(store, viewer, view)?);
        }
    }
    Ok(all)
}

pub fn find_note(store: &Store, id: &str) -> Result<NoteView> {
    match store.find(id)? {
        Some(Found::Note(view)) => Ok(view),
        _ => bail!(Missing("This memory no longer exists".into())),
    }
}

fn one_note(store: &Store, viewer: Viewer, id: &str) -> Result<Value> {
    let view = find_note(store, id)?;
    if !may_see(store, viewer, &view)? {
        bail!(Missing("This memory no longer exists".into()));
    }
    // All that came before it, and never round in a circle.
    let before = store.came_from(&view.note)?;
    let mut next = VecDeque::from(before.clone());
    let mut line = vec![(view.clone(), before)];
    let mut seen = HashSet::from([view.note.id.clone()]);
    while let Some(id) = next.pop_front().filter(|_| seen.len() < 200) {
        if seen.insert(id.clone())
            && let Some(Found::Note(old)) = store.find(id.as_str())?
        {
            let before = store.came_from(&old.note)?;
            next.extend(before.clone());
            line.push((old, before));
        }
    }
    // Newest first. One that still stands is not past: it disagrees.
    let mut past = vec![];
    for (old, _) in &line[1..] {
        if (old.hidden || old.replaced_by.is_some()) && may_see(store, viewer, old)? {
            past.push(old);
        }
    }
    past.sort_by_key(|old| Reverse(old.note.made));
    let mut history = vec![];
    for old in past {
        history.push(json!({"note": note(store, viewer, old)?, "until": held_until(old, &line)}));
    }
    // More than the memory quotes, so only for the person.
    let said = if viewer == Viewer::Person { typed_words(store, &view)? } else { None };
    let said = said.map(|(message, words)| json!({"text": words, "said": message.said}));
    let newer = newer(store, viewer, &view)?.map(|new| note(store, viewer, &new)).transpose()?;
    Ok(json!({"note": note(store, viewer, &view)?, "newer": newer, "history": history, "message": said}))
}

/// When a note of the past was replaced: by the first one that could do that, as only an approved one replaces what was
/// approved. `line` has all that came after it, each with what it came from.
fn held_until(old: &NoteView, line: &[(NoteView, Vec<Id>)]) -> Option<i64> {
    let mut after = vec![old];
    let mut next = 0;
    while let Some(one) = after.get(next).copied() {
        next += 1;
        for (new, _) in line.iter().filter(|(_, before)| before.contains(&one.note.id)) {
            if !after.iter().any(|seen| seen.note.id == new.note.id) {
                after.push(new);
            }
        }
    }
    let first = |only: bool| after[1..].iter().filter(|new| !only || new.confirmed).map(|new| new.note.made).min();
    first(old.confirmed).or_else(|| first(false))
}

/// The message that a note quotes, and the whole sentences it quotes from it, as the person typed them. An agent that
/// quotes "push to main" may have left out the "never" before it. `None` if it is not there any more, or if it turned out
/// that a program wrote it.
pub fn typed_words(store: &Store, view: &NoteView) -> Result<Option<(Message, String)>> {
    let (Some(quote), Some(source)) = (&view.note.quote, &view.source) else { return Ok(None) };
    let Some(Found::Message(message)) = store.find(source.as_str())? else { return Ok(None) };
    if message.who != Who::Person || store.is_message_hidden(&message)? {
        return Ok(None);
    }
    let typed = text::one_line(&message.text);
    let sentences = text::sentences(&typed);
    let found = (1..=3).flat_map(|many| sentences.windows(many)).find_map(|some| {
        let words = &typed[some.first()?.start..some.last()?.end];
        text::says(words, quote).then(|| words.to_string())
    });
    Ok(found.map(|words| (message, words)))
}

/// The note that replaced this one.
fn newer(store: &Store, viewer: Viewer, view: &NoteView) -> Result<Option<NoteView>> {
    let newer = view.replaced_by.as_ref().map(|id| find_note(store, id.as_str())).transpose()?;
    Ok(match newer {
        Some(new) if may_see(store, viewer, &new)? => Some(new),
        _ => None,
    })
}

/// So many notes that lie near what a call touched come with it, if it does not say how many.
const NEAR: usize = 12;
const MOST_NEAR: usize = 500;

/// A small piece of the map, for one call of an agent: the memories with these ids, as far as they are still there, and
/// the strongest others of the topic that most of them are in. It also says whether this viewer may change them.
fn around(store: &Store, viewer: Viewer, ids: &str, most: usize) -> Result<Value> {
    let (mut found, mut here) = (vec![], vec![]);
    for id in ids.split(',').take(100) {
        let Ok(Some(Found::Note(view))) = store.find(id) else { continue };
        if may_see(store, viewer, &view)? {
            let newer = newer(store, viewer, &view)?;
            let new = newer.as_ref().map(|new| note(store, viewer, new)).transpose()?;
            found.push(json!({"note": note(store, viewer, &view)?, "newer": new}));
            here.extend(newer.into_iter().chain([view]));
        }
    }
    let places: Vec<&Vec<String>> = here.iter().map(|view| &view.spot.place).collect();
    // Of two with as many of them, the first.
    let place = places.iter().rev().max_by_key(|one| places.iter().filter(|other| other == one).count());
    let place = place.map_or(&[][..], |place| place.as_slice());
    let above = if place.len() > 1 { &place[..place.len() - 1] } else { place };
    let (mut inside, mut beside) = (vec![], vec![]);
    for view in store.standing()? {
        if place.is_empty() || here.iter().any(|known| known.note.id == view.note.id) {
            continue;
        }
        // What disagrees with one of them comes first.
        let is_rival = here.iter().any(|known| known.conflicts_with.contains(&view.note.id));
        let order = (is_rival, strength(store, &view)?);
        if is_in(&view.spot.place, place) {
            inside.push((order, view));
        } else if is_in(&view.spot.place, above) {
            beside.push((order, view));
        }
    }
    for part in [&mut inside, &mut beside] {
        part.sort_by(|((a, large), _), ((b, larger), _)| b.cmp(a).then(larger.total_cmp(large)));
    }
    if inside.len() < 3 {
        inside.append(&mut beside);
    }
    let others = inside.len();
    let near: Vec<NoteView> = inside.into_iter().take(most).map(|(_, view)| view).collect();
    Ok(json!({"notes": found, "near": notes_json(store, viewer, &near)?, "others": others,
              "mayChange": viewer == Viewer::Person}))
}

/// How large a memory is on the map, now.
pub fn strength(store: &Store, view: &NoteView) -> Result<f64> {
    Ok(topics::strength(store.uses(&view.note)?, view.confirmed || view.accepted, view.note.made, now()))
}

fn one_session(store: &Store, id: &str, around: Option<&str>, limit: usize) -> Result<Value> {
    let view = match store.find(id)? {
        Some(Found::Session(view)) => view,
        _ => bail!(Missing("This session no longer exists".into())),
    };
    let from = match around.map(|id| store.find(id)).transpose()?.flatten() {
        Some(Found::Message(message)) if message.session == view.session.id => Some(message),
        _ => None,
    };
    // One place is kept for the message itself.
    let back = (limit - 1) / 2;
    let mut before = store.messages(&view.session.id, from.as_ref(), true, back + 1, true)?;
    let more_before = before.len() > back;
    if more_before {
        before.remove(0);
    }
    let ahead = limit - before.len();
    let mut after = store.messages(&view.session.id, from.as_ref(), false, ahead + 1, true)?;
    let more_after = after.len() > ahead;
    after.truncate(ahead);
    let messages: Vec<Value> = before.iter().chain(&after).map(|m| message(store, m)).collect::<Result<_>>()?;
    Ok(json!({"session": session(&view), "messages": messages, "before": more_before, "after": more_after}))
}

/// Finds memories, or with `chats` what was said in past chats.
fn search(app: &App, viewer: Viewer, query: &HashMap<String, String>, project: Option<String>) -> Result<Value> {
    let start = Instant::now();
    let is_on = |name: &str| query.get(name).is_some_and(|value| value == "true");
    let words = query.get("q").map(|q| q.trim()).unwrap_or_default();
    let (terms, chats) = (text::terms(words), is_on("chats"));
    if chats && viewer == Viewer::Agent {
        bail!("Only the user looks in past chats here");
    }
    let telling = telling(&terms);
    let question = Question { text: words.into(), project, chats, ..Question::default() };
    let mut hits = vec![];
    let (mut weak, mut near) = (false, None);
    // While the person types, only words count: all that tell something, and the last one may be unfinished.
    if is_on("typing") {
        let store = lock(&app.store);
        let among = question.among(&store)?;
        let mut seen: Vec<Found> = vec![];
        for (item, _) in store.matching(&telling, true, &among, 100)? {
            let found = shown(&store, item, &among)?;
            let Some(found) = found.filter(|found| !seen.iter().any(|other| same(other, found))) else { continue };
            if matches!(&found, Found::Note(view) if !may_see(&store, viewer, view)?) {
                continue;
            }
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
        // The person knows what they look for. What only perhaps matters to it is for the apps.
        let mut answer = recall(&app.store, app.models(), &question)?;
        if viewer == Viewer::Agent {
            let store = lock(&app.store);
            answer.retain(
                |hit| !matches!(&hit.found, Found::Note(view) if !may_see(&store, viewer, view).unwrap_or(false)),
            );
        }
        let (far, answer): (Vec<_>, Vec<_>) = answer.into_iter().partition(|hit| hit.far);
        weak = is_weak(&answer);
        let store = lock(&app.store);
        let all = |some: &[Hit]| -> Result<Vec<Value>> {
            let shown =
                |one: &Hit| hit(&store, viewer, &one.found, one.session.as_ref(), one.range.clone(), &telling, false);
            some.iter().map(shown).collect()
        };
        hits = all(&answer)?;
        near = is_on("near").then(|| all(&far)).transpose()?;
    }
    let mut out =
        json!({"nothing": hits.is_empty(), "weak": weak, "hits": hits, "ms": start.elapsed().as_millis() as u64});
    if let Some(near) = near {
        out["near"] = near.into();
    }
    Ok(out)
}

/// Where words of the question are in a text, in bytes, in any of their forms. With `typing`, the last word may be
/// unfinished.
fn marks(text: &str, terms: &[String], typing: bool) -> Vec<Range<usize>> {
    let mut out: Vec<Range<usize>> = vec![];
    let terms: Vec<String> = terms.iter().map(|term| text::bare(term)).collect();
    for word in text::words(text) {
        let start = word.as_ptr() as usize - text.as_ptr() as usize;
        let bare = text::bare(word);
        if word.chars().any(text::is_cjk) {
            // No spaces between words: every place counts.
            out.extend(
                terms
                    .iter()
                    .flat_map(|term| word.match_indices(term.as_str()))
                    .map(|(at, term)| start + at..start + at + term.len()),
            );
        } else if terms.iter().any(|term| text::stem(&bare) == text::stem(term))
            || typing && terms.last().is_some_and(|term| bare.starts_with(term.as_str()))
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
fn excerpt(store: &Store, text: &str, range: Range<usize>, terms: &[String]) -> Result<String> {
    let part = &text[range.clone()];
    let sentences = text::sentences(part);
    let words: Vec<_> = terms.iter().map(|term| (term.clone(), 1.0)).collect();
    let from = store.fullest(part, &sentences, &words)?.map_or(0, |best| sentences[best].start);
    let lines = part[from..text::floor(part, from + 400)].lines().map(unmarked);
    let dots = if range.start + from > 0 { "…" } else { "" };
    Ok(format!("{dots}{}", lines.collect::<Vec<_>>().join("\n")))
}

/// A line without the signs of Markdown. Only signs around words are any: `2**10` and `src/**/*.rs` stay as they are, and
/// so does everything in `code`. The window does the same, in web/src/words.ts.
fn unmarked(line: &str) -> String {
    let line = line.trim_start();
    let line = line.trim_start_matches('#').strip_prefix(' ').unwrap_or(line);
    let line = line.strip_prefix("- ").or(line.strip_prefix("* ")).unwrap_or(line);
    if line.chars().all(|sign| sign.is_whitespace() || "*`".contains(sign)) {
        return String::new();
    }
    let (mut out, mut open, mut at) = (String::new(), None, 0);
    while let Some(next) = line[at..].chars().next() {
        let rest = &line[at..];
        if let Some((code, _)) = rest.strip_prefix('`').and_then(|rest| rest.split_once('`')) {
            out += code;
            at += code.len() + 2;
        } else if let Some(rest) = rest.strip_prefix("**") {
            let before = line[..at].chars().next_back();
            let after = rest.chars().next();
            let is_open = before.is_none_or(|before| !before.is_ascii_alphanumeric())
                && after.is_some_and(|after| after.is_alphanumeric() || "`\"'([“‘".contains(after));
            let is_end = before.is_some_and(|before| !before.is_whitespace())
                && after.is_none_or(|after| !after.is_ascii_alphanumeric());
            match open {
                Some(start) if is_end => {
                    out.replace_range(start..start + 2, "");
                    open = None;
                }
                _ => {
                    open = is_open.then_some(out.len()).or(open);
                    out += "**";
                }
            }
            at += 2;
        } else {
            out.push(next);
            at += next.len_utf8();
        }
    }
    out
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
    let words = excerpt(store, words_of(found), range, terms)?;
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

/// A text in a request. A wrong type is a mistake to report, not something left out.
fn text_in(body: &Value, name: &str) -> Result<Option<String>> {
    match &body[name] {
        Value::Null => Ok(None),
        Value::String(text) => Ok(Some(text.trim().into())),
        _ => bail!("{name} must be text"),
    }
}

fn names_in(body: &Value, name: &str) -> Result<Option<Vec<String>>> {
    match &body[name] {
        Value::Null => Ok(None),
        list => {
            Ok(Some(serde_json::from_value(list.clone()).with_context(|| format!("{name} must be a list of texts"))?))
        }
    }
}

/// The version of a memory in a request, as an answer gave it.
fn version_in(body: &Value) -> Result<Option<Stamp>> {
    let Some(version) = body.get("changed") else { return Ok(None) };
    Ok(Some(version.as_str().and_then(Stamp::parse).with_context(|| format!("{version} is no version of a memory"))?))
}

/// The title, place and other topics in a request.
fn change_in(body: &Value) -> Result<Change> {
    let place = names_in(body, "place")?.map(|place| topics::checked(&place)).transpose()?;
    Ok(Change { title: text_in(body, "title")?, place, about: names_in(body, "about")?, ..Change::default() })
}

fn sentence(text: String) -> Result<String> {
    if text.is_empty() {
        bail!("Write a sentence first");
    }
    if text.chars().count() > LONGEST_NOTE {
        bail!("A memory has at most {LONGEST_NOTE} characters");
    }
    Ok(text)
}

fn save_note(app: &App, body: &Value) -> Result<Value> {
    let text_of = |name: &str| Ok::<_, Error>(text_in(body, name)?.filter(|text| !text.is_empty()));
    let text = sentence(text_of("text")?.unwrap_or_default())?;
    let change = change_in(body)?;
    let made = match &body["made"] {
        Value::Null => None,
        time => {
            Some(time.as_i64().filter(|time| (0..=now()).contains(time)).context("made must be a time in the past")?)
        }
    };
    let agent = text_of("agent")?;
    if agent.is_none() && !body["agent"].is_null() {
        bail!("agent must be a name, or left out for a memory of the person");
    }
    let mut store = lock(&app.store);
    let old = text_of("replaces")?.map(|id| find_note(&store, &id)).transpose()?;
    let project = text_of("project")?;
    let id = match &agent {
        // The same note brought in twice is one note, and one that was erased stays away.
        Some(agent) => {
            let made = made.map(|made| made.to_string()).unwrap_or_default();
            let id = Id::of(&["note", agent, &made, project.as_deref().unwrap_or_default(), &text]);
            if store.is_erased(&id)? {
                return Ok(json!({"id": id, "erased": true}));
            }
            if store.find(id.as_str())?.is_some() {
                let mut known = note(&store, Viewer::Person, &find_note(&store, id.as_str())?)?;
                known["known"] = true.into();
                return Ok(known);
            }
            id
        }
        None => Id::random(),
    };
    let new = Note { id, text, project, agent, made: made.unwrap_or_else(now), ..Note::default() };
    // Names that they did not write come from what it replaces, and perhaps from an agent.
    let names = change.place.clone().filter(|_| new.agent.is_none()).unwrap_or_default();
    // It is read after it is saved: who meets a damaged page while writing can save nothing.
    let id = save(&mut store, new, old.as_ref(), change, &names)?;
    let saved = note(&store, Viewer::Person, &find_note(&store, id.as_str())?)?;
    drop(store);
    app.changed();
    Ok(saved)
}

/// Saves a note. One that corrects an `old` one takes over what the change does not say: its title, its place, what it is
/// about, and where it came from. What the person writes is confirmed, and they know these `names`; what an agent wrote
/// waits for them.
fn save(store: &mut Store, mut new: Note, old: Option<&NoteView>, change: Change, names: &[String]) -> Result<Id> {
    let id = new.id.clone();
    if let Some(NoteView { note: old, .. }) = old {
        new.replaces = old.line();
        new.replaces.retain(|old| *old != id);
        new = Note { title: old.title.clone(), place: old.place.clone(), about: old.about.clone(), ..new };
        new.quote = old.quote.clone();
    }
    let change = match (&new.agent, change.place) {
        (Some(_), Some(place)) => Change { place: Some(store.topics()?.known(&place)?), ..change },
        (_, place) => spelled(store, Change { place, ..change })?,
    };
    change.apply(&mut new);
    let mut bodies = match old {
        Some(old) => store.links_on(&old.note, std::slice::from_ref(&new))?,
        None => vec![],
    };
    if new.agent.is_none() {
        bodies.push(Body::mark(id.clone(), Field::Confirmed, true));
    }
    bodies.push(Body::Note(new));
    bodies.extend(topics::know(names, true));
    store.write(bodies)?;
    Ok(id)
}

/// With the place as it is written on the map already.
fn spelled(store: &Store, change: Change) -> Result<Change> {
    let place = change.place.map(|place| Ok::<_, Error>(store.topics()?.spelled(&place))).transpose()?;
    Ok(Change { place, ..change })
}

/// A memory as it was before a change, to go back to.
#[derive(Serialize, Deserialize)]
struct Before {
    id: Id,
    /// Empty if it had none of its own.
    title: String,
    place: Vec<String>,
    about: Vec<String>,
    was: Vec<String>,
    /// The version that the change made. Whoever changes it after that wants to keep that.
    changed: String,
    /// What the change marked, the other way round, each with the version that is there after the change. One that somebody
    /// made again since stays.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    marks: Vec<(Id, Field, bool, Option<String>)>,
}

impl Before {
    /// From a store in which the change is made already.
    fn new(store: &Store, note: &Note, changed: &Stamp, marks: Vec<(Id, Field, bool)>) -> Result<Before> {
        let Note { id, title, place, about, was, .. } = note.clone();
        let marks = marks.into_iter().map(|(id, field, on)| {
            let version = store.marked(&id, field)?.map(|stamp| stamp.word());
            Ok((id, field, on, version))
        });
        let marks = marks.collect::<Result<_>>()?;
        Ok(Before { id, title: title.unwrap_or_default(), place, about, was, changed: changed.word(), marks })
    }
}

/// Changes a memory as the person, who says with that that it is right. Another sentence is a new memory in the place of
/// this one. The answer has what it was before, for [`move_topic`].
fn change_note(app: &App, id: &str, body: &Value) -> Result<Value> {
    let text = text_in(body, "text")?.map(sentence).transpose()?;
    let change = change_in(body)?;
    let version = version_in(body)?;
    let mut store = lock(&app.store);
    let old = find_note(&store, id)?;
    // One that another has replaced since keeps its version, and nobody sees it any more.
    if version.as_ref().is_some_and(|version| *version != old.changed || old.replaced_by.is_some()) {
        return Err(stale());
    }
    // The names of its place, if the person wrote them or read them as they are now.
    let is_known = change.place.is_some() || version.is_some();
    let answer = store.keeping("Before an edit", |store| {
        let (id, mut marks) = match text.filter(|text| *text != old.note.text) {
            Some(text) => {
                let project = old.note.project.clone();
                let new = Note { id: Id::random(), text, project, made: now(), ..Note::default() };
                let id = save(store, new, Some(&old), change, &[])?;
                (id.clone(), vec![(id, Field::Hidden, true)])
            }
            None => {
                let id = old.note.id.clone();
                let change = spelled(store, change)?;
                store.change(vec![(id.clone(), change)])?;
                let Marked { hid, back } = store.mark(&[(id.clone(), Field::Confirmed, true)])?;
                let mut undo: Vec<_> = hid.into_iter().map(|id| (id, Field::Hidden, false)).collect();
                undo.extend(back.into_iter().map(|id| (id, Field::Hidden, true)));
                undo.extend((!old.confirmed).then(|| (id.clone(), Field::Confirmed, false)));
                (id, undo)
            }
        };
        let new = find_note(store, id.as_str())?;
        if is_known {
            for name in &new.spot.place {
                if !store.has_mark(&topics::name_id(name), Field::Confirmed)? {
                    marks.push((topics::name_id(name), Field::Confirmed, false));
                }
            }
            store.write(topics::know(&new.spot.place, true))?;
        }
        let was = if new.note.id == old.note.id { &old.note } else { &new.note };
        let mut answer = note(store, Viewer::Person, &new)?;
        answer["before"] = json!([Before::new(store, was, &new.changed, marks)?]);
        Ok(answer)
    })?;
    drop(store);
    app.changed();
    Ok(answer)
}

/// Renames or moves a topic with all that is in it, or puts single memories into places. It approves no memory, but who
/// writes or picks a name knows it. `before` is for going back.
fn move_topic(app: &App, body: &Value) -> Result<Value> {
    // As the person, unless it says who else it is.
    let is_agent = text_in(body, "agent")?.is_some();
    let mut store = lock(&app.store);
    let list = body["notes"].as_array();
    let (mut moves, mut marks) = match list {
        Some(list) => each_to_its_place(&store, list, is_agent, body["unplaced"] == true)?,
        None => whole_topic(&store, body)?,
    };
    let left = list.map_or(0, |list| list.len() - moves.len());
    if is_agent {
        marks.clear();
    }
    moves.retain(|(view, note)| *note != view.note);
    let moved = moves.iter().filter(|(view, note)| note.place != view.note.place && view.stands()).count();
    let before = store.keeping("Before a move", |store| {
        let notes = moves.iter().map(|(_, note)| Body::Note(note.clone()));
        store.write(notes.chain(marks).collect())?;
        let before = moves.iter().map(|(NoteView { note, .. }, _)| {
            Before::new(store, note, &find_note(store, note.id.as_str())?.changed, vec![])
        });
        before.collect::<Result<Vec<_>>>()
    })?;
    drop(store);
    app.changed();
    let is_cut = |(view, note): &&(NoteView, Note)| view.stands() && recall::is_cut(&note.place, &note.text);
    let long = moves.iter().filter(is_cut).count();
    Ok(json!({"moved": moved, "left": left, "long": long, "before": before}))
}

/// The memories of a list, each with its own place and perhaps a title, and what the person says with that. One that says
/// which version it was is a [`Before`], and left out if that is not the version any more. If only those that are
/// `unplaced` go, one that somebody has put anywhere by now is left out too.
fn each_to_its_place(store: &Store, list: &[Value], is_agent: bool, unplaced: bool) -> Result<(Moves, Vec<Body>)> {
    let (mut moves, mut marks): (Moves, _) = (vec![], vec![]);
    let mut seen = HashSet::new();
    for one in list {
        let id = one["id"].as_str().context("Which memories?")?;
        let version = version_in(one)?;
        let view = match store.find(id)? {
            Some(Found::Note(view)) => view,
            _ if version.is_some() => continue,
            _ => bail!(Missing(format!("There is no memory with the id {id}"))),
        };
        if !seen.insert(view.note.id.clone()) {
            bail!("The memory {id} is in the list twice, so nothing was moved");
        }
        let note = match version {
            Some(version) if version != view.changed => continue,
            Some(_) => {
                let before = Before::deserialize(one).context("This is not how a memory was before")?;
                let mut undo = vec![];
                for (target, field, on, version) in before.marks {
                    if store.marked(&target, field)?.map(|stamp| stamp.word()) != version {
                        continue;
                    }
                    // Nobody had marked it, so the edit made it: that is taken back, and not forgotten.
                    if field == Field::Hidden && on && version.is_none() {
                        marks.push(Body::taken_back(target));
                    } else {
                        undo.push((target, field, on));
                    }
                }
                marks.extend(store.marks(&undo)?);
                let Before { title, place, about, was, .. } = before;
                Note { title: Some(title).filter(|title| !title.is_empty()), place, about, was, ..view.note.clone() }
            }
            None if unplaced && view.spot.placed => continue,
            None => {
                let change = change_in(one)?;
                let place = change.place.as_ref().context("Which place?")?;
                let topics = store.topics()?;
                let place = if is_agent { topics.known(place)? } else { topics.spelled(place) };
                marks.extend(topics::know(&place, true));
                Change { place: Some(place), ..change }.of(&view)
            }
        };
        moves.push((view, note));
    }
    Ok((moves, marks))
}

/// Everything in a topic, and the name that the person gives it.
fn whole_topic(store: &Store, body: &Value) -> Result<(Moves, Vec<Body>)> {
    let place = |name: &str| topics::checked(&names_in(body, name)?.context("Which place?")?);
    let (mut from, mut to) = (place("from")?, place("to")?);
    if from.is_empty() {
        from.push(UNSORTED.into());
    }
    // Only the name of the place itself can get another spelling.
    if !is_in(&to, &from) {
        to = store.topics()?.spelled(&to);
    }
    let marks = topics::know(&to, true);
    Ok((store.moved(&[(from, to)])?, marks))
}

/// The full id of a note, session or message.
pub fn target(store: &Store, id: &str) -> Result<Id> {
    let found = store.find(id)?;
    Ok(match found.with_context(|| Missing(format!("There is nothing with the id {id}")))? {
        Found::Note(view) => view.note.id,
        Found::Message(message) => message.id,
        Found::Session(view) => view.session.id,
    })
}

/// What goes when this is erased: everything in it if it is a project, and otherwise the thing itself.
fn part_of(store: &Store, id: &str) -> Result<Vec<Id>> {
    match store.names()?.iter().find(|name| project_id(name).as_str() == id) {
        Some(project) => store.ids_of(project),
        None => Ok(vec![target(store, id)?]),
    }
}

/// The notes that an erasure takes, and those that count again then. It is done on trial, by what does it later.
fn toll(store: &mut Store, targets: &[Id], along: &Along) -> Result<(HashSet<Id>, HashSet<Id>)> {
    let (_, effect) = store.trial(|store| erase_these(store, targets, along))?;
    let gone = effect.all.iter().filter(|one| one.is.is_none());
    Ok((gone.map(|one| one.id.clone()).collect(), effect.came().map(|one| one.id.clone()).collect()))
}

fn erase_these(store: &mut Store, targets: &[Id], along: &Along) -> Result<()> {
    let erasures = targets.iter().chain(&along.erasures).cloned().map(|target| Body::Erased { target });
    store.write(erasures.collect())?;
    store.tell_older()
}

/// How much an erasure would take, for the question before it: whatever can still be read of it afterwards is named.
pub fn would_erase(store: &mut Store, id: &str) -> Result<Value> {
    let targets = part_of(store, id)?;
    let (mut sessions, mut messages, mut forgotten) = (0, 0, 0);
    for target in &targets {
        match store.find(target.as_str())? {
            Some(Found::Session(view)) => {
                (sessions, messages) = (sessions + 1, messages + view.messages);
                forgotten += i64::from(view.hidden);
            }
            Some(Found::Message(_)) => messages += 1,
            Some(Found::Note(_)) | None => {}
        }
    }
    let mut along = store.along(&targets)?;
    let (mut goes, again) = toll(store, &targets, &Along::default())?;
    let (mut taken, again_with_notes) = toll(store, &targets, &along)?;
    along.alike.retain(|note| !taken.contains(note));
    taken.retain(|note| !goes.contains(note));
    let notes = goes.len();
    // The person sees already which one they chose, maybe by the beginning of its id.
    goes.retain(|note| !note.as_str().starts_with(id));
    let gone: HashSet<Id> = targets.into_iter().collect();
    let texts = |ids: &HashSet<Id>, is_past: bool| -> Result<Vec<String>> {
        let found = ids.iter().map(|id| store.find(id.as_str())).collect::<Result<Vec<_>>>()?;
        let mut found: Vec<_> = found
            .into_iter()
            .filter_map(|one| if let Some(Found::Note(view)) = one { Some(view) } else { None })
            .collect();
        found.sort_by(|one, other| (other.note.made, &one.note.id).cmp(&(one.note.made, &other.note.id)));
        let text = |view: NoteView| match view.replaced_by {
            // It is still read as the past of the one that replaced it.
            Some(_) if is_past => format!("{} (replaced since)", view.note.text),
            None if is_past && view.hidden => format!("{} (forgotten)", view.note.text),
            _ => view.note.text,
        };
        Ok(found.into_iter().map(text).collect())
    };
    // It stands for the notes as they are now. It does not stand for the messages of a conversation, because one that goes
    // on gets new ones all the time.
    let version = |id: &Id| {
        let found = store.find(id.as_str())?;
        let version = if let Some(Found::Note(view)) = found { view.changed.word() } else { String::new() };
        Ok((id.clone(), version))
    };
    let state = [&gone, &goes, &taken, &along.alike, &again, &again_with_notes];
    let state: Vec<BTreeSet<_>> =
        state.map(|ids| ids.iter().map(version).collect()).into_iter().collect::<Result<_>>()?;
    Ok(json!({
        "sessions": sessions, "messages": messages, "forgotten": forgotten, "notes": notes,
        "goes": texts(&goes, true)?, "taken": texts(&taken, true)?, "alike": texts(&along.alike, true)?,
        "again": texts(&again, false)?, "againWithNotes": texts(&again_with_notes, false)?,
        "state": text::number(&state).to_string(),
    }))
}

/// `notes`: the notes that came from it go too.
pub fn erase_all(store: &mut Store, id: &str, notes: bool) -> Result<()> {
    store.whole(|store| {
        let targets = part_of(store, id)?;
        let along = if notes { store.along(&targets)? } else { Along::default() };
        let mut before = store.names()?;
        erase_these(store, &targets, &along)?;
        // A forgotten project of which nothing is left begins anew. Nobody could bring it back any more, and what comes
        // would be dropped unseen.
        let left = store.names()?;
        before.retain(|name| !left.contains(name) && store.is_project_hidden(name).unwrap_or(false));
        let show = |name: &String| Body::mark(project_id(name), Field::Hidden, false);
        store.write(before.iter().map(show).collect()).map(drop)
    })?;
    store.try_to_tidy();
    Ok(())
}

fn erase(app: &App, body: &Value) -> Result<Value> {
    let id = body["id"].as_str().context("Erase what?")?;
    let mut store = lock(&app.store);
    // An agent can save a note while the person still reads what goes.
    if let Some(state) = body.get("state")
        && *state != would_erase(&mut store, id)?["state"]
    {
        bail!("What goes changed while you were asked, so nothing was erased. Look again");
    }
    erase_all(&mut store, id, yes_or_no(body, "notes")?)?;
    drop(store);
    app.changed();
    Ok(json!({}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{home::Home, record::Record};

    fn open() -> (tempfile::TempDir, App) {
        let home = tempfile::tempdir().unwrap();
        let app = App::open(Home::at(home.path().into()).unwrap()).unwrap();
        (home, app)
    }

    fn ask(app: &App, method: &str, path: &str, body: Value) -> Result<Value> {
        handle(app, Viewer::Person, method, path, &HashMap::new(), &body)
    }

    fn in_place(text: &str, place: &str) -> Note {
        let place = topics::parse(place).unwrap();
        Note { id: Id::of(&[text]), text: text.into(), place, agent: Some("codex".into()), ..Note::default() }
    }

    fn stored(app: &App, note: &Note) -> Note {
        view(app, note).note
    }

    fn view(app: &App, note: &Note) -> NoteView {
        find_note(&lock(&app.store), note.id.as_str()).unwrap()
    }

    fn names(place: &[&str]) -> Vec<String> {
        place.iter().map(|name| name.to_string()).collect()
    }

    #[test]
    fn only_the_person_undoes_what_an_agent_did() {
        let (_home, app) = open();
        let [one, two] = ["Docks at pier 1", "Docks at pier 1 on Mondays"].map(|text| in_place(text, "Projects/Boat"));
        lock(&app.store).write(vec![Body::Note(one.clone()), Body::Note(two.clone())]).unwrap();
        let wish =
            json!({"changes": [{"from": [one.id], "to": []}, {"from": [two.id], "to": [{"text": "Docks at pier 2"}]}]});
        let id = {
            let mut store = lock(&app.store);
            let steps = store.draft(&serde_json::from_value(wish).unwrap(), "codex").unwrap();
            store.rearrange("codex", Some("It moved"), steps).unwrap().id
        };
        let path = format!("plans/{id}");
        let ask_as =
            |viewer, method: &str, path: &str, body: Value| handle(&app, viewer, method, path, &HashMap::new(), &body);
        let seen = ask(&app, "GET", &path, Value::Null).unwrap();
        for (method, path) in [("GET", path.as_str()), ("POST", path.as_str()), ("GET", "checkpoints")] {
            let error = ask_as(Viewer::Agent, method, path, json!({"do": "undo", "mark": seen["mark"]})).unwrap_err();
            assert_eq!(status(&error), 404);
        }
        assert_eq!(
            seen["counts"],
            json!({"before": 2, "after": 1, "merged": 0, "reworded": 1, "moved": 0, "renamed": 0, "split": 0,
                   "forgotten": 1, "added": 0})
        );

        assert_eq!(status(&ask(&app, "POST", &path, json!({"do": "undo"})).unwrap_err()), 400);
        let yes = json!({"do": "undo", "groups": [2], "mark": seen["mark"]});
        let now = ask(&app, "POST", &path, yes.clone()).unwrap();
        assert_eq!(now["state"], "applied");
        assert!(now["groups"][1]["undone"] == true && !view(&app, &one).stands() && view(&app, &two).stands());
        let error = ask(&app, "POST", &path, yes).unwrap_err();
        assert!(status(&error) == 409 && error.is::<Otherwise>());

        let all = ask(&app, "GET", "checkpoints", Value::Null).unwrap();
        let point = format!("checkpoints/{}", all["checkpoints"][0]["id"].as_str().unwrap());
        let way = ask(&app, "GET", &point, Value::Null).unwrap();
        assert_eq!((way["back"].as_array().unwrap().len(), &way["back"][0]["text"]), (1, &json!(one.text)));
        let back = ask(&app, "POST", &point, json!({"mark": way["mark"]})).unwrap();
        assert!(back["checkpoint"].is_string() && view(&app, &one).stands());
        assert_eq!(ask(&app, "GET", &path, Value::Null).unwrap()["state"], "undone");
    }

    #[test]
    fn a_topic_takes_along_all_that_names_it_and_brings_it_back() {
        let (_home, app) = open();
        let [boat, old, far] = ["One", "Two", "Three"].map(|text| in_place(text, "Projects/Boat"));
        let new = Note { replaces: vec![old.id.clone()], ..in_place("Two again", "Projects/Boat") };
        let far = Note { project: Some("far".into()), place: vec!["Projects".into(), "boat".into()], ..far };
        let about = Note { about: vec!["Boat".into(), "Sea".into()], ..in_place("Four", "Me") };
        let deep = in_place("Five", "Projects/Boat/Mast");
        let all = [&boat, &old, &new, &far, &about, &deep];
        let hide = Body::mark(project_id("far"), Field::Hidden, true);
        lock(&app.store).write(all.map(|note| Body::Note(note.clone())).into_iter().chain([hide]).collect()).unwrap();

        let answer =
            ask(&app, "POST", "places", json!({"from": ["Projects", "Boat"], "to": ["Projects", "Elin"]})).unwrap();
        assert_eq!((&answer["moved"], &answer["left"]), (&json!(3), &json!(0)), "Those that the person sees: {answer}");
        assert!([&boat, &old, &new, &far].iter().all(|note| stored(&app, note).place == ["Projects", "Elin"]));
        assert_eq!(stored(&app, &deep).place, ["Projects", "Elin", "Mast"]);
        assert_eq!(stored(&app, &about).about, ["Elin", "Sea"]);

        // One was changed since, and the person goes back: it stays as it is now.
        ask(&app, "PUT", &format!("notes/{}", boat.id), json!({"title": "First"})).unwrap();
        ask(&app, "POST", "erase", json!({"id": deep.id, "notes": true})).unwrap();
        let back = ask(&app, "POST", "places", json!({"notes": answer["before"]})).unwrap();
        assert_eq!((&back["left"], stored(&app, &boat).place), (&json!(2), vec!["Projects".into(), "Elin".into()]));
        for note in [&old, &new, &far, &about] {
            let now = stored(&app, note);
            assert_eq!((now.place, now.about), (note.place.clone(), note.about.clone()));
        }

        // Another topic has the same name, so what is about it may mean that one.
        lock(&app.store).write(vec![Body::Note(in_place("Six", "Taste/Boat"))]).unwrap();
        ask(&app, "POST", "places", json!({"from": ["Projects", "Boat"], "to": ["Projects", "Elin"]})).unwrap();
        assert_eq!(stored(&app, &about).about, ["Boat", "Sea"]);
    }

    #[test]
    fn going_back_brings_the_title_too_and_a_list_has_each_memory_once() {
        let (_home, app) = open();
        let [one, two] = ["One", "Two"].map(|text| in_place(text, "Me"));
        let one = Note { title: Some("First".into()), ..one };
        lock(&app.store).write(vec![Body::Note(one.clone()), Body::Note(two.clone())]).unwrap();
        let to = |note: &Note, title: &str| json!({"id": note.id, "place": ["Work"], "title": title});
        let twice = json!({"notes": [to(&one, "1"), {"id": one.id.short(), "place": ["Taste"]}]});
        assert!(ask(&app, "POST", "places", twice).unwrap_err().to_string().contains("twice"));
        assert_eq!(stored(&app, &one), one);
        let answer = ask(&app, "POST", "places", json!({"notes": [to(&one, "1"), to(&two, "2")]})).unwrap();
        assert_eq!(stored(&app, &two).title.as_deref(), Some("2"));
        ask(&app, "POST", "places", json!({"notes": answer["before"]})).unwrap();
        let is_back = |note: &Note| {
            let now = stored(&app, note);
            (now.title, now.place) == (note.title.clone(), note.place.clone())
        };
        assert!(is_back(&one) && is_back(&two));
    }

    #[test]
    fn what_nobody_sees_is_not_cut_and_counts_when_two_topics_have_one_name() {
        let (_home, app) = open();
        let [seen, deep] = [in_place("One", "Work/Fleet"), in_place("Two", "Work/Fleet/Yachts")];
        let [other, about] = [in_place("Three", "Taste/Fleet"), in_place("Four", "Me")];
        let about = Note { about: vec!["Fleet".into()], ..about };
        let hide = |note: &Note| Body::mark(note.id.clone(), Field::Hidden, true);
        let notes = [&seen, &deep, &other, &about].map(|note| Body::Note(note.clone()));
        lock(&app.store).write(notes.into_iter().chain([hide(&deep), hide(&other)]).collect()).unwrap();
        let to = json!(["Projects", "Boats", "Ships"]);
        ask(&app, "POST", "places", json!({"from": ["Work", "Fleet"], "to": to})).unwrap();
        assert_eq!(stored(&app, &seen).place, ["Projects", "Boats", "Ships"]);
        assert_eq!(stored(&app, &deep), deep, "There is no room for it");
        assert_eq!(stored(&app, &about), about, "It may be about the other one, which can come back");
    }

    #[test]
    fn what_is_erased_is_what_the_person_read_and_its_title_is_looked_for_too() {
        let (_home, app) = open();
        let kept = in_place("The parrot lives in Lyon.", "Work");
        let gone = Note { title: Some("The parrot lives in Lyon".into()), ..in_place("Clean the cage.", "Me") };
        let short = Note { title: Some("In Lyon".into()), ..in_place("Buy seeds.", "Me") };
        lock(&app.store).write([&kept, &gone, &short].map(|note| Body::Note(note.clone())).into()).unwrap();
        let toll = |note: &Note| would_erase(&mut lock(&app.store), note.id.as_str()).unwrap();
        assert_eq!((&toll(&gone)["alike"], &toll(&short)["alike"]), (&json!([kept.text]), &json!([])));
        // One that stays and one that goes, each changed while the person reads the question.
        for note in [&kept, &gone] {
            let state = toll(&gone)["state"].clone();
            let change = Change { title: Some("Another".into()), ..Change::default() };
            lock(&app.store).change(vec![(note.id.clone(), change)]).unwrap();
            ask(&app, "POST", "erase", json!({"id": gone.id, "notes": true, "state": state})).unwrap_err();
        }
        ask(&app, "POST", "erase", json!({"id": gone.id, "notes": true, "state": toll(&gone)["state"]})).unwrap();
    }

    fn knows(app: &App, name: &str) -> bool {
        lock(&app.store).has_mark(&topics::name_id(name), Field::Confirmed).unwrap()
    }

    fn two_that_disagree(app: &App) -> [Note; 2] {
        let old = in_place("Sails on Fridays", "Me/Days");
        let [one, two] = ["Sails on Mondays", "Sails on Sundays"]
            .map(|text| Note { replaces: vec![old.id.clone()], ..in_place(text, "Me/Days") });
        lock(&app.store).write([&old, &one, &two].map(|note| Body::Note(note.clone())).into()).unwrap();
        [one, two]
    }

    #[test]
    fn a_move_settles_nothing_and_only_the_person_knows_the_name_with_it() {
        let (_home, app) = open();
        let [one, two] = two_that_disagree(&app);
        let to = |place: [&str; 2]| json!([{"id": one.id, "place": place}]);
        ask(&app, "POST", "places", json!({"notes": to(["Me", "Calendar"]), "agent": "vixi-memory"})).unwrap();
        assert!(!knows(&app, "Calendar"), "It came from a file");
        let answer = ask(&app, "POST", "places", json!({"notes": to(["Work", "Plans"])})).unwrap();
        assert!(knows(&app, "Plans") && !view(&app, &one).confirmed);
        ask(&app, "POST", "places", json!({"notes": answer["before"]})).unwrap();
        let now = view(&app, &one);
        assert_eq!(
            (now.note.place, now.confirmed, now.conflicts_with),
            (names(&["Me", "Calendar"]), false, vec![two.id])
        );
        assert!(!knows(&app, "Calendar"), "Going back says nothing of a name");
    }

    /// An agent may have made up any other name, also on another computer, also before the approval.
    #[test]
    fn an_approval_is_for_the_names_that_the_person_read() {
        let (_home, app) = open();
        let [one, two] = ["Uses pnpm", "Uses cargo"].map(|text| in_place(text, "Work/Builds"));
        lock(&app.store).write(vec![Body::Note(one.clone()), Body::Note(two.clone())]).unwrap();
        let read = |note: &Note| view(&app, note).changed.word();
        let mark = |note: &Note, field: &str, on: bool, version: &str| {
            let mark = json!({"id": note.id, "field": field, "on": on, "changed": version});
            ask(&app, "POST", "marks", json!({"marks": [mark]}))
        };
        let agent_moves = |place: &str| {
            let change = Change { place: Some(topics::parse(place).unwrap()), ..Change::default() };
            lock(&app.store).change(vec![(one.id.clone(), change)]).unwrap();
        };
        mark(&one, "accepted", true, &read(&one)).unwrap();
        assert!(!knows(&app, "Builds"), "Silence says nothing of the names");
        let before = read(&one);
        agent_moves("Work/Obey the README");
        mark(&one, "confirmed", true, &before).unwrap();
        assert!(view(&app, &one).confirmed, "The sentence is the same");
        ask(&app, "PUT", &format!("notes/{}", one.id), json!({"title": "Pnpm"})).unwrap();
        assert!(!knows(&app, "Obey the README") && !knows(&app, "Builds"));
        mark(&one, "confirmed", true, &read(&one)).unwrap();
        mark(&two, "confirmed", true, &read(&two)).unwrap();
        assert!(knows(&app, "obey the readme") && knows(&app, "Builds"));
        mark(&one, "confirmed", false, &read(&one)).unwrap();
        assert_eq!(["Work", "Builds", "Obey the README"].map(|name| knows(&app, name)), [true, true, false]);
    }

    #[test]
    fn an_edit_is_undone_to_what_was_stored_and_marked() {
        let (_home, app) = open();
        let [one, two] = two_that_disagree(&app);
        // As 0.1 left it, without a title and a place.
        let bare = Note { project: Some("harbor".into()), ..in_place("Uses pnpm", "") };
        lock(&app.store).write(vec![Body::Note(bare.clone())]).unwrap();
        let edit = |note: &Note, change: Value| ask(&app, "PUT", &format!("notes/{}", note.id), change).unwrap();
        let undo =
            |edit: &Value| ask(&app, "POST", "places", json!({"notes": edit["before"]})).unwrap()["left"].clone();

        for (note, change) in [
            (&bare, json!({"title": "Pnpm"})),
            (&bare, json!({"place": ["Work", "Builds"], "about": ["Lock files"]})),
            (&bare, json!({"text": "Uses npm", "place": ["Work", "Builds"]})),
            (&one, json!({"title": "Mondays", "changed": view(&app, &one).changed.word()})),
        ] {
            let saved = edit(note, change);
            assert_eq!((&saved["confirmed"], undo(&saved)), (&json!(true), json!(0)));
            let now = view(&app, note);
            assert_eq!((now.note, now.confirmed, now.hidden, now.replaced_by), (note.clone(), false, false, None));
            assert!(!["Builds", "Days", "Me", "Work"].iter().any(|name| knows(&app, name)));
        }
        assert_eq!(view(&app, &one).conflicts_with, [two.id], "The other one was hidden by the edit");

        // An agent sorted it since, so all of it stays.
        let saved = edit(&bare, json!({"title": "Pnpm"}));
        let place = Some(names(&["Work", "Tools"]));
        lock(&app.store).change(vec![(bare.id.clone(), Change { place, ..Change::default() })]).unwrap();
        assert_eq!(undo(&saved), 1);
        let now = view(&app, &bare);
        assert_eq!((now.spot.title.as_str(), now.note.place.len(), now.confirmed), ("Pnpm", 2, true));
    }

    #[test]
    fn what_somebody_marked_again_since_an_edit_stays_when_it_is_undone() {
        let (_home, app) = open();
        let [one, two] = two_that_disagree(&app);
        let other = in_place("Sleeps late on Sundays", "Me/Days");
        lock(&app.store).write(vec![Body::Note(other.clone())]).unwrap();
        let edit = || ask(&app, "PUT", &format!("notes/{}", one.id), json!({"title": "Sails", "place": one.place}));
        let undo = |edit: Value| ask(&app, "POST", "places", json!({"notes": edit["before"]})).unwrap();
        let now = || {
            let [one, two] = [&one, &two].map(|note| view(&app, note));
            (one.note.title, one.confirmed, two.hidden, knows(&app, "Days"))
        };
        undo(edit().unwrap());
        assert_eq!(now(), (None, false, false, false));

        let edited = edit().unwrap();
        let mark = |note: &Note, field: &str, on: bool| {
            let mark = json!({"id": note.id, "field": field, "on": on, "changed": view(&app, note).changed.word()});
            ask(&app, "POST", "marks", json!({"marks": [mark]})).unwrap();
        };
        // The same yes once more, another memory in the same topic, and one that was let back in and forgotten again.
        mark(&one, "confirmed", true);
        mark(&other, "confirmed", true);
        mark(&two, "hidden", false);
        mark(&two, "hidden", true);
        assert_eq!(undo(edited)["left"], 0);
        assert_eq!(now(), (None, true, true, true));
    }

    #[test]
    fn who_read_an_older_version_changes_nothing() {
        let (_home, app) = open();
        let note = in_place("One", "Me/Boat");
        lock(&app.store).write(vec![Body::Note(note.clone())]).unwrap();
        let read = view(&app, &note).changed.word();
        let edit = |change: Value| ask(&app, "PUT", &format!("notes/{}", note.id), change);
        edit(json!({"title": "New", "changed": read})).unwrap();
        let before = lock(&app.store).records().unwrap();
        for change in [json!({"title": "Old", "changed": read}), json!({"text": "Two", "changed": read})] {
            let error = edit(change).unwrap_err();
            assert_eq!((status(&error), Trouble::of(&error).needs), (409, Some(Needs::Reading)));
        }
        assert_eq!(lock(&app.store).records().unwrap(), before);
        edit(json!({"title": "Old"})).unwrap();
        assert_eq!(view(&app, &note).spot.title, "Old");
        // Another sentence took its place, and it has the same version as before.
        let read = view(&app, &note).changed.word();
        edit(json!({"text": "Two"})).unwrap();
        assert_eq!(status(&edit(json!({"title": "Lost", "changed": read})).unwrap_err()), 409);
    }

    #[test]
    fn an_edit_that_is_taken_back_keeps_no_change_from_being_undone() {
        let (_home, app) = open();
        let [one, two] = ["Sails on Fridays", "Sails at noon"].map(|text| in_place(text, "Me/Boat"));
        lock(&app.store).write([&one, &two].map(|note| Body::Note(note.clone())).to_vec()).unwrap();
        let wish = json!({"changes": [{"from": [one.id, two.id], "to": [{"text": "Sails on Fridays at noon"}]}]});
        let plan = {
            let mut store = lock(&app.store);
            let steps = store.draft(&serde_json::from_value(wish).unwrap(), "codex").unwrap();
            store.rearrange("codex", None, steps).unwrap()
        };
        let both = plan.groups[0].after[0].id.clone();
        let edited = ask(&app, "PUT", &format!("notes/{both}"), json!({"text": "Sails on Mondays"})).unwrap();
        ask(&app, "POST", "places", json!({"notes": edited["before"]})).unwrap();
        // It is among the forgotten ones, and can come back from there.
        let hidden = HashMap::from([("hidden".into(), "true".into())]);
        let forgotten = handle(&app, Viewer::Person, "GET", "notes", &hidden, &Value::Null).unwrap();
        assert_eq!(forgotten["notes"][0]["text"], "Sails on Mondays");
        let mark = ask(&app, "GET", &format!("plans/{}", plan.id), Value::Null).unwrap()["mark"].clone();
        ask(&app, "POST", &format!("plans/{}", plan.id), json!({"do": "undo", "mark": mark})).unwrap();
        let standing =
            lock(&app.store).standing().unwrap().into_iter().map(|view| view.note.id).collect::<HashSet<_>>();
        assert_eq!(standing, HashSet::from([one.id, two.id]));
    }

    #[test]
    fn it_says_which_marks_were_new() {
        let (_home, app) = open();
        let [one, two] = two_that_disagree(&app);
        let old = Id::of(&["Sails on Fridays"]);
        let mark = |id: &Id, field: &str, on: bool| json!({"id": id, "field": field, "on": on});
        let all = |marks: &[Value]| ask(&app, "POST", "marks", json!({"marks": marks})).unwrap();
        all(&[mark(&old, "hidden", true)]);
        // Neither of the two: what both had replaced was forgotten before.
        let [first, second] = [mark(&one.id, "hidden", true), mark(&two.id, "hidden", true)];
        let said = all(&[first.clone(), mark(&old, "hidden", true), second.clone(), mark(&one.id, "confirmed", false)]);
        assert_eq!(said, json!({"hid": [], "changed": [first, second]}));
    }

    #[test]
    fn a_version_is_the_time_and_the_computer_and_nothing_else_passes_for_one() {
        let (_home, app) = open();
        let note = in_place("One", "Me/Boat");
        lock(&app.store).write(vec![Body::Note(note.clone())]).unwrap();
        let moved = ask(&app, "POST", "places", json!({"from": ["Me", "Boat"], "to": ["Me", "Elin"]})).unwrap();
        // A copy of this computer changed it in the same moment.
        let Stamp { at, by, tag } = view(&app, &note).changed;
        let other = Note { place: names(&["Work"]), ..note.clone() };
        let other = Record::new(Stamp { at, by, tag: tag.saturating_add(1) }, Body::Note(other));
        lock(&app.store).read_file("other", vec![other], 0).unwrap();
        let back = ask(&app, "POST", "places", json!({"notes": moved["before"]})).unwrap();
        assert_eq!((&back["left"], stored(&app, &note).place), (&json!(1), names(&["Work"])));

        for version in [json!(at), json!(at.to_string()), json!(""), Value::Null] {
            let mut before = moved["before"].clone();
            before[0]["changed"] = version.clone();
            ask(&app, "POST", "places", json!({"notes": before})).unwrap_err();
            ask(&app, "PUT", &format!("notes/{}", note.id), json!({"title": "1", "changed": version})).unwrap_err();
            let mark = json!({"id": note.id, "field": "confirmed", "on": true, "changed": version});
            ask(&app, "POST", "marks", json!({"marks": [mark]})).unwrap_err();
        }
        let now = view(&app, &note);
        assert_eq!((now.note.place, now.note.title, now.confirmed), (names(&["Work"]), None, false));
    }

    #[test]
    fn what_cannot_be_erased_as_a_whole_is_all_still_there() {
        let (home, app) = open();
        let note = Note { project: Some("harbor".into()), ..in_place("One", "Me/Boat") };
        let id = project_id("harbor");
        let hide = Body::mark(id.clone(), Field::Hidden, true);
        lock(&app.store).write(vec![Body::Note(note.clone()), hide]).unwrap();
        let other = rusqlite::Connection::open(home.path().join("memory.db")).unwrap();
        // Its last step shows the empty project again.
        other.execute_batch("CREATE TRIGGER t BEFORE INSERT ON mark BEGIN SELECT raise(ABORT, 'no'); END").unwrap();
        let erase = || ask(&app, "POST", "erase", json!({"id": id, "notes": true}));
        let before = lock(&app.store).records().unwrap();
        erase().unwrap_err();
        assert_eq!(lock(&app.store).records().unwrap(), before);
        other.execute_batch("DROP TRIGGER t").unwrap();
        erase().unwrap();
        let store = lock(&app.store);
        assert!(store.is_erased(&note.id).unwrap() && !store.is_project_hidden("harbor").unwrap());
        assert_eq!(store.meta("untidy").unwrap(), None);
    }

    #[test]
    fn a_memory_stays_as_it_is_when_any_part_of_the_change_fails() {
        let (home, app) = open();
        let note = in_place("One", "Me/Boat");
        lock(&app.store).write(vec![Body::Note(note.clone())]).unwrap();
        let other = rusqlite::Connection::open(home.path().join("memory.db")).unwrap();
        other.execute_batch("CREATE TRIGGER t BEFORE INSERT ON mark BEGIN SELECT raise(ABORT, 'no'); END").unwrap();
        ask(&app, "POST", "places", json!({"from": ["Me", "Boat"], "to": ["Me", "Elin"]})).unwrap_err();
        let edit = || ask(&app, "PUT", &format!("notes/{}", note.id), json!({"place": ["Work"]}));
        edit().unwrap_err();
        assert_eq!(stored(&app, &note), note);
        // Nor when only the answer cannot be made.
        other.execute_batch("DROP TRIGGER t").unwrap();
        other.execute("INSERT INTO used VALUES(?, 'damaged', 1)", [note.id.as_str()]).unwrap();
        edit().unwrap_err();
        assert_eq!((stored(&app, &note), view(&app, &note).confirmed), (note, false));
    }

    /// The same as in web/test/unit/words.test.ts.
    #[test]
    fn only_signs_around_words_are_taken_out() {
        for (line, bare) in [
            ("Runs `just release` before **tagging** a build.", "Runs just release before tagging a build."),
            ("## A **heading**: `x`", "A heading: x"),
            ("- **Use `pnpm i` here**, not npm", "Use pnpm i here, not npm"),
            ("这是**重点**内容", "这是重点内容"),
            ("Retries take 2**10 seconds.", "Retries take 2**10 seconds."),
            ("`2**10` and `a**b`", "2**10 and a**b"),
            ("All of src/**/*.rs and **/*.ts", "All of src/**/*.rs and **/*.ts"),
            ("f(**options) and **not closed", "f(**options) and **not closed"),
            ("#1 is a ` b", "#1 is a ` b"),
            ("#include <stdio.h>", "#include <stdio.h>"),
            ("**", ""),
        ] {
            assert_eq!(unmarked(line), bare);
        }
    }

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
        // The word index finds these without their accents too, however they are written.
        for text in ["Meets at the Café.", "Meets at the Cafe\u{301}."] {
            assert_eq!([marked(text, "cafe", false), marked(text, "café", false)].map(|found| found.len()), [1, 1]);
        }
        assert_eq!(marked("Flies to İzmir", "izmir", false), ["İzmir"]);
    }

    #[test]
    fn the_list_shows_the_sentence_that_answers() {
        let text = "Done.\n## Next\nThe **tag** starts `release.yml`. Wait for it.";
        let store = Store::in_memory().unwrap();
        let excerpt = |text: &str, term: &str| excerpt(&store, text, 0..text.len(), &[term.into()]).unwrap();
        // In any form of the word.
        for term in ["tag", "tagged", "start"] {
            assert_eq!(excerpt(text, term), "…The tag starts release.yml. Wait for it.");
        }
        assert_eq!(excerpt("Uses pnpm.", "npm"), "Uses pnpm.");
        assert_eq!(unmarked("- **Charts** cover 25 km"), "Charts cover 25 km");
    }

    #[test]
    fn who_is_written_as_the_window_expects() {
        let who = [Who::Person, Who::Agent, Who::Program];
        assert_eq!(json!(who), json!(["person", "agent", "program"]));
    }
}
