# Nightbook 0.2: one map of what is remembered

This file is the brief for the rebuild. It is deleted before the release; `docs/DESIGN.md` and `docs/API.md` then say the same.

## Why

0.1 was built as an archive of chats with notes at its side. The person opened a card and saw five old chats and a note about
something unrelated. They want a **memory**: what is saved about them, on one map, the same on every computer and for every agent.

> "it's supposed to show memory and what's saved, not the chat" · "too much and too distributed"

So: **a person never sees a chat in Nightbook again**, except in Settings, where they can forget or erase them. Everything they do see
is a saved memory in its place on one map. When in doubt, leave it out.

## The idea

You are in the centre. From there grow **sections** (Projects, Work, Me…), from those **topics** (and topics in topics), and at the
tips are the **memories**: a title of a few words, and the sentence behind it. What is used and repeated is large and bright, what is
not becomes small and dim. Nothing is deleted for that.

The same branches are everywhere: on the big map, on the card in a chat, in the floating window. An agent gets the outline of the map
when it connects, so it knows what there is to ask for.

## Words

In everything a person or an agent reads: *memory* (one saved thing), *topic*, *section*, *past chats*. Not: note, session, passage,
subject, conversation, project (as a filter), record. Internal names may stay (`Note`, `Session`).

## The memory (engine)

### A memory has a title and a place

`Note` gets two optional fields; everything else of the record stays, so that 0.1 can still read the files of 0.2 and the other way round:

- `title`: at most 60 characters, about six words, no full stop. "Commits as AradHajari, never as AI" and not "Git preference".
- `place`: 1 to 3 names, each at most 40 characters. The first is a section. `["Projects", "Harbor", "Payments"]`.

The tree is made from the places. There is no record for a topic: it exists while something is in it.

Seven sections are known from the start, in this order: **Me** (facts, home, people close to them, background), **How I work** (rules for agents, tools' habits, writing, reviews),
**Taste** (what they like), **People**, **Work** (the job), **Projects** (what they build), **Devices & tools**. Only sections with something in them
are shown. The person can make other ones by moving a memory there; an agent can only use one that is known or exists.

A name is compared without case and spaces around it. The spelling that is there already wins ("projects/harbor" goes to `Projects/Harbor`).

A memory without a place (from 0.1): `["Projects", <title of its project>]` if it has a project, else `["Unsorted"]`. Without a title: the start
of its sentence, cut at a word, with "…". The API says `placed: false` for such a one. They are never written back by themselves.

**Changing title, place or `about` writes the same record again with a new stamp** (the later one stays: the merge rule there is). Changing
the *sentence* makes a new memory that replaces the old one, as today, and it takes over title, place and `about`.

An older 0.1 computer that writes a note again would drop the new fields. Check whether anything there does that, and say so in the answer.

### Strength

`strength`, 0 to 1, computed when asked, from: uses by agents (found with certainty, or saved again: "Already known"), how long ago the last
one was (half-life 60 days), whether the person approved it, and its age if never used. Something used often a year ago is dim but larger
than something never used. One function with tests, the numbers explained in one sentence each.

Uses have to be the same on every computer, or the two maps would differ. Today `used` is a local table. Add it to what is shared: one
record per memory *and computer* (times, last time), the later one stays, the sum counts. Write at most one per memory and hour. Look at
what a 0.1 computer does with a kind of record it does not know. If that breaks it, find a way that does not (for example a field on an
existing record), or say plainly that all computers have to be updated.

### What agents see

`tools/list` (keep it as short as this; every word costs tokens in every chat):

- `recall {query, chats?, since?}`: "Look in the user's memory. …" `chats: true`: "Also search the words of past chats". `project` and `budget` still work when
  given but are not in the list.
  `recall unsorted` lists the memories that nobody has put into a topic, so that an agent can do what the grey section tells the person to ask for.
- `read {id}`: as today.
- `remember {text, title, place, about?, quote?, replaces?, id?}`.
  - `place`: one string, "Section/Topic" or "Section/Topic/Subtopic", with the sections named in its description.
  - `about`: other topics it also concerns, for the cross-links.
  - `id`: change title, place or about of a memory that is there; then only those are needed.
  - `scope` is gone from the list. If an old chat still sends `scope: "project"`, use the project as today. New memories hold everywhere; the place says what they are about.
  - Never fail for a missing title or place (chats that started before the update do not know them): save it, and ask in the answer for `remember` with `id` and `place`.
  - A section that is not known and does not exist is an error that lists the ones there are.
  - The answer names the place, and if the topic is new, the other topics of that section (at most 12), so that the agent moves it when one of them fits:
    `Saved as [k3ts8x2m] in Projects › Harbor (new topic). Others in Projects: Kettle, Portfolio. To move it: remember with id and place.`
- `forget {id}`: as today, but for memories, and for a passage of a past chat when the user asks.
- `show {query?}`: opens the map.

**Text at connection** (`initialize`), at most 400 tokens in all, and nothing about chats:

1. `USE`, rewritten for this idea, about 70 tokens: recall before assuming, remember what lasts, with title and place.
2. The outline, at most 120 tokens: `Map: Projects (Harbor, Portfolio, …) · How I work (Testing, Writing) · …`, the strongest topics first. Only topics that hold something the
   person approved or typed, because an agent must not be able to write into what every chat starts with. The same rule as for `standing` today.
3. The memories that matter most: those of the topic that has the name of the folder the agent runs in ("Projects/Harbor" in `…/harbor`), then *How I work* and *Me*, each by strength.
   All the safety rules of `standing` stay (approved, or the typed words).

### Recall

1. **Memories first.** Search only them. What clearly matches is returned, best first, one line each: `[id] Projects › Harbor · Title: sentence (said by the user / unconfirmed, date)`. Without
   filler: a memory that does not clearly match is not shown, except when it is nearly as good as the best. Then past chats are searched too. If two disagree, say so as today.
2. **Past chats only when they are needed**: when no memory clearly matches, or with `chats: true`. Then the excerpts as today, under the heading `From past chats (not saved as a memory):`.
   If memories matched and chats were not searched, one short line at the end says that `chats: true` looks there too.
3. **Never the asker's own chat.** The agent has it in its context already, and today it gets its own question back. Leave out the asker's session, wherever it is known:
   - Claude Code gives `CLAUDE_CODE_SESSION_ID` to what it starts; T3 Code gives `T3CODE_THREAD_ID`, which its database (`src/sources/t3.rs`, tables `orchestration_v2_projection_threads` /
     `orchestration_v2_projection_provider_threads`, `payload_json.$.nativeThreadRef.nativeId`) maps to the agent's own session id. `nightbook mcp` sends them with the headers it sends already. Look what Codex and OpenCode give.
   - Where nothing is known: leave out a passage that says the question itself (the same words) and was said in the last hours.
4. **Nothing twice.** The same text in several chats (a brief sent to four helpers, a fork, a pasted message) is shown once, the oldest or the one the person typed.
5. The retrieval itself (words, meaning, fusion, reading, gates) stays: it was measured. `bench/` must give the same numbers with `chats: true` as before; a test that shows it for a small set is enough here.

### Activity, and the card's data

`Activity = { id, at, tool: "recall" | "remember" | "move" | "forget", agent, query, notes: string[], process? }`. `notes`: for a recall only the memories that were returned (they clearly
matched). No sessions, no passage, no `weak`, no `project`. `"move"`: `remember` with an `id`. For "Already known", `tool` is `"remember"` and `known: true`.

### The local API

As in `docs/API.md`, with these changes. What is not named here stays.

```ts
type Note = { …as today…, title: string; place: string[]; placed: boolean; strength: number }   // title and place are never empty
                                                                       // and `was: string[] | null`, below
```

| Request | Answer |
|---|---|
| `GET /api/map` | `{ notes: Note[] }`: all that is not hidden or replaced. No projects |
| `GET /api/around?ids&near` | `{ notes: { note: Note, newer: Note \| null }[], near: Note[], others: number, mayChange: boolean }`. `near`: the strongest others of the same topic, and if there are fewer than three, of the topic above it. 12 at most if not given. `others`: how many there are in all. Nothing of chats |
| `GET /api/search?q&typing&chats` | Memories only. With `chats=true` only passages of past chats, for the person only (Settings) |
| `PUT /api/notes/{id}` `{text?, title?, place?, about?}` | Changes it, as the person, and so approves it. Answers with the `Note`; a new `id` if the sentence changed |
| `POST /api/places` `{from: string[], to: string[]}` | Renames or moves a topic or section with all in it, in one step. If `to` exists they become one. Answers `{ moved: number }`. The same call the other way round undoes it only if `to` did not exist, so it also answers `{ before: {id, place}[] }`, and `POST /api/places {notes: {id, place, title?}[]}` puts those back. With `agent` beside `notes` it is what `nightbook place` does: nothing is approved, and only a section that is there |
| `GET /api/chats` | `{ projects: Project[] }`, what `/api/map` gave before. For Settings, only for the person |
| `GET /api/state` | `counts` gets `memories` (what the map shows) and `unsorted` (those in the grey section); `review` and `notes` (the same number as `memories`) stay |

`was`: the place a memory had until its last change, if that moved it, and otherwise null. It is a field of the record, written
with the change. The card needs it for "from where to where", and takes no words from what an `Activity` says, because a
card never shows text that did not come from the memory itself.

`was`: the place a memory had until its last change, if that moved it, and otherwise null. It is a field of the record, written
with the change. The card needs it for "from where to where", and takes no words from what an `Activity` says, because a
card never shows text that did not come from the memory itself.

Agents (`ui://nightbook/api/…`) may read `state`, `map`, `notes`, `search` (memories only) and `around`. Sessions are no longer among them.

A memory of `GET /api/notes/{id}` still says the message it came from, but only the sentence that was quoted and its date, for "You said: …": `message: { text: string; said: number } | null`.
There is no `session` any more. `history` and `newer` stay.

`nightbook` on the command line: whatever lists notes shows place and title too. Add `nightbook place <id> <place> [title]`, so that a list of them can be sorted in one go (`nightbook place --file list.txt`, lines `id | place | title`).
That command acts as the program, not as the person: it does **not** approve anything. Without arguments it lists what is not sorted.

## The window (web)

`plan/prototype.html` shows it with made-up memories. Open it: it is the design that was chosen. Its drawing, layout and movement are the starting point; write
it anew as clean modules (tree, layout, camera, painter, labels, picking), with tests, and make it better. It must feel calm, fast and obvious.

One screen, one map. **Removed**: the tabs and lists (Review / Notes / Conversations / Results), the night sky and its projects as stars, `web/src/fan`, `web/src/call/call-map.tsx`, sessions and their
view, everything that shows a chat outside of Settings. Delete the code; do not leave it unused.

- **The map** fills the window. Sections each have their own colour (six in the prototype; add one for People, one for Unsorted (grey) and a few for sections the person makes; checked for both themes and for the usual kinds of colour blindness,
  and never the only sign: names are always there). Zooming in shows more: sections and topics from afar, titles of memories nearer. Every dot is a memory and gets its title when there is room, on pointing at it and when its topic is open.
  Pressing a topic opens it: its memories stand in rows with readable titles. Pressing a memory opens the panel on the right.
  Lines between topics that share memories (`about`) are seen when one of them is pointed at or open, thicker the more they share.
- **The panel of a memory**: place in its colour, title, the sentence, who saved it and on which computer and when, "Used 4 times, last yesterday", what it is also about (press to go there), what it replaced (folded), **Edit** (title, sentence, place with suggestions, also about), **Move** (pick a
  topic on the map or type one), **Forget** (with Undo). If it disagrees with another one: both, and which is right. If an agent saved it and nobody looked yet: "Is this right?" Yes / Edit / Forget.
- **The panel of a topic or section**: its name, rename, move, how many. Nothing more.
- **Search**: as one types, what matches stays bright and the rest fades, Enter goes to the best, arrows go through them. A list of the results is under the field (place and title), for the keyboard and for screen readers.
- **Unapproved memories** have a quiet mark (a ring, not filled). At the top one quiet button "72 to check" (only if there are any) goes through them one after the other on the map: Yes / Edit / Forget / Later, and "All of these in *Projects › Harbor* are right".
- **Unsorted memories**: a grey section. Its panel says: "Ask any agent: *Sort my unsorted memories*" with a copy button.
- **Empty**: You in the middle and faint sections. "Tell any of your agents something it should remember." and one example. If no agent is connected, the first step is that.
- **As a list**: one button turns the map into the same tree as an indented list (also what a screen reader and a very narrow window get). It is one component and it is the same data.
- **Settings** (gear): agents, computers (sharing), the card and the floating window, approval by itself, search models, *Past chats* (how many are read, from where; search, forget, erase), forgotten memories (bring back, erase). Keep what works; make it short.
- Light and dark, reduced motion, 320 px to 4K, 1 to 5,000 memories (60 frames a second with 1,000, laid out in under 100 ms, in a stable place: a new memory must not turn the whole map around).

**The card in a chat** and **the floating window** are one component, the *branch*: the place in its colour, a small branch, the titles at its tips, the sentence under the title. See the prototype.

- `recall` with matches: "Claude used 2 memories" and the branch or branches with only these. Pointing at a title or pressing it shows the sentence. "Open map".
- `recall` without: one line, no frame: "Claude looked in the memory. Nothing saved about this yet." The floating window does not appear for that.
- `remember`: "Claude saved a memory", the branch, title and sentence, and in the floating window Approve / Forget as today (with automatic approval the time that is left). In the chat, where nothing can be changed, a link to the map instead.
  "Already known": "Claude already knew this".
- `move`: "Claude moved a memory", from where to where.
- `forget`: "Claude forgot a memory" with its title struck through, and Undo where that is possible.
- An old chat whose card has only sessions in its data: one line "Claude looked in past chats." and nothing else.
- Around the found ones up to four neighbours of the same topic as dim small dots with names only when pointed at: they say where this sits, and never look like an answer.
- The floating window keeps everything it learned (place, time, arrows, focus, draft): see DESIGN.md, section 8. Only its content is new. It stays compact: as high as its content, never cut off.

## How to work

- Branch from `staging/map`. Small commits as `AradHajari <144291223+AradHajari@users.noreply.github.com>`, no mention of an AI anywhere. Never push to `origin` (public) or to `main`.
- The person's real memory must not be touched: `NIGHTBOOK_HOME` in a temporary folder and `NIGHTBOOK_NO_BROWSER=1` for everything that you run. Never read or copy `~/.nightbook`. Never start a real app of the person (Chrome, T3 Code) from a test. No made-up facts into a memory tool you may have.
- Simple code, few words in comments, no leftovers, nothing copied from other memory projects. The docs that your part changes are changed in the same commit.
- Less is better. If something here can be left out without the person missing it, say so rather than building it.
