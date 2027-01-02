# The local API

The window of Vixi Memory talks to the background process over HTTP on `127.0.0.1`. AI apps do not use this; they use MCP. The
window in a chat reads the same addresses as MCP resources (`ui://vixi-memory/api/map`). Because an AI can do that too,
there is only `state`, `map`, `notes`, `search` and `around`, all without past chats and without anything that was
forgotten.

- `vixi-memory open` opens `http://127.0.0.1:<port>/#ticket=…`. A ticket works once, within a minute. The window sends it
  to `POST /api/session` `{ticket}`, gets `{token}`, keeps that in `sessionStorage` and clears the address bar. Every
  other request needs `Authorization: Bearer <token>`. On a 401 the window says: run `vixi-memory open`. The token is new
  each time the process starts, and so is the port: nothing else can be kept in the browser. While a window
  listens to `/api/changes`, the process stays.
- `GET /api/hello?nonce=…` needs no token. `{proof}` is the SHA-256 of `nightbook <token> <nonce>`, in hexadecimal. That
  word is from before 0.3, and it stays, so that an old program and a new one know each other. With it, a program that
  has read the token from `process.json` makes sure that it talks to Vixi Memory before it sends it.
- Requests whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>`, or whose `Origin` is anything else, get 403.
- Bodies are JSON. Times are milliseconds since 1970. An error is `{"error": "One plain sentence.", "help": "What to do,
  or null"}` with a status: 404 where there is no such thing, or no longer, 409 where it was changed since it was read,
  500 where Vixi Memory could not read or write its own files, and otherwise 400. True and false must be said: a missing
  `on` is an error, not a guess. `needs` is null, or says what is missing. With the 409 it is `"reading"`, for apps that
  pass on the error and not its status. In sharing it is `"folder"`, `"key"` or `"words"` when the person has to add or
  correct that.

## Shapes

```ts
type Note = {                                                         // one memory
  id: string; text: string
  title: string                                                       // never empty: without one, how the sentence begins, with "…"
  place: string[]                                                     // its section, topic and subtopic: one to three names
  placed: boolean                                                     // false: nobody put it there. It is with its project, or in "Unsorted"
  was: string[] | null                                                // where it was before its last change, if that moved it
  changed: string                                                     // its version, only to compare: another one after
                                                                      // every change of its title, place or about
  strength: number                                                    // 0 to 1: how much it is used, and how lately. DESIGN.md, section 1
  about: string[]                                                     // other topics that it also concerns
  project: string | null                                              // from 0.1: where it holds
  quote: string | null; source: string | null                         // the message the quote is in
  agent: string | null                                                // who saved it; null: the person
  computer: string; made: number
  confirmed: boolean; accepted: boolean                               // approved by the person; automatically
  hidden: boolean
  used: { times: number; at: number } | null                          // how often agents used it or what it corrects, on all
                                                                      // computers, and when last
  replaces: { id: string; text: string; made: number }[]; replacedBy: string | null
  conflictsWith: string[]
}
// How a memory was before a change, to be sent back as it is. `title` is empty if it had none of its own. `changed` is its
// version after the change. `marks` take back what the change marked, each with the version that this mark has after it, or
// null where nobody has made it yet. One that somebody made again since stays as it is.
type Before = { id: string; title: string; place: string[]; about: string[]; was: string[]; changed: string
                marks?: [id: string, field: string, on: boolean, changed: string | null][] }
// Without a title from its agent, `title` is how the session begins, with `…` where it was cut.
type Session = { id: string; agent: string; native: string; project: string; title: string; started: number;
                 last: number; messages: number; computer: string; hidden: boolean }
type Message = { id: string; session: string; who: "person" | "agent" | "program"; said: number; text: string;
                 hidden: boolean }   // by itself, or with its session or project
// What an agent did, and with which memories: what it saved, moved or forgot, or what it found, the best first and without
// those that may be about something else. Each is called as it was after the call, and a forgotten one as it was before.
// Their sentences come from `around`.
type Activity = { id: string; at: number; tool: "recall" | "remember" | "move" | "forget" | "rearrange"; agent: string
                  notes: { id: string; title: string; place: string[] }[]
                  known?: true                              // with "remember": it was there already
                  plan?: Plan                               // what it changed, as it is now. Only a new memory has none
                  near?: true                               // with "recall": nothing answers directly, and these probably
                                                            // matter. Without it no `notes` means that nothing was found
                  process?: number }                        // the agent's `vixi-memory mcp`, to find its app. Not in the chat's copy
// What an agent changed with one call. It is done at once.
type Plan = { id: string; agent: string; at: number; why: string | null
              state: "applied" | "undone"
              mark: string                                  // another one as soon as undo would do something else
              counts: { before: number; after: number        // "12 memories become 7"
                        merged: number; reworded: number; moved: number; renamed: number; split: number; forgotten: number   // of those before
                        added: number }                                                                    // of those after
              groups: Group[] }
type Group = { n: number                                     // its name in the plan
               kind: "topic" | "merge" | "reword" | "move" | "split" | "forget" | "add"
                                                             // A "move" whose place is the same before and after is a
                                                             // renaming, and counts as `renamed`
               before: Seen[]; after: { id: string; title: string; place: string[]; text: string; about: string[] }[]
               from?: string[]; to?: string[]; count?: number   // only of a topic, which has no `before` and `after`: how many
                                                             // memories move with it that are in no other group
               also: (Seen & { goes: boolean })[]            // others that it changed: `goes`, or are about the topic that
                                                             // has another name
               with: number[]                                // the later groups that are undone together with this one
               undone: boolean
               outdated: boolean }                           // something in it was changed since, so undo leaves it as it is
type Seen = { id: string; title: string; place: string[]; text: string; state: "approved" | "shown" | "waiting"
              about: string[] }
// All numbers are of what a list shows, and `last` too: nothing forgotten, no older version of a note, no session without
// words. Of a hidden project they are what comes back with it: nothing that was forgotten by itself. A hidden project of
// which nothing is left is hidden no more. "no project" is the name of all chats outside of a project.
type Project = { id: string; name: string; sessions: number; messages: number; notes: number; last: number;
                 hidden: boolean }
```

## Reading

| Request | Answer |
|---|---|
| `GET /api/state` | `State`, below |
| `GET /api/map` | `{ notes: Note[] }`: every memory that is not hidden or replaced. The map is made from their places |
| `GET /api/chats` | `{ projects: Project[] }`: where past chats took place, every project with something to see and every hidden one. Only for the person, as all with sessions or messages |
| `GET /api/notes?project&hidden&before&limit` | `{ notes: Note[], more: boolean }`, newest first. A page can hold a few more than `limit`, so that it never ends between two of the same time. With `hidden=true`: what was forgotten by itself, or of a hidden `project` what comes back with it |
| `GET /api/sessions?project&hidden&before&limit` | `{ sessions: Session[], more: boolean }`, in the same way |
| `GET /api/messages?hidden=true&project&before&limit` | `{ messages: { message: Message, session: Session }[], more: boolean }`, in the same way: the messages that were forgotten by themselves. All others are read with their session. Only for the person |
| `GET /api/sessions/{id}?around&limit` | `{ session: Session, messages: Message[], before: boolean, after: boolean }` |
| `GET /api/notes/{id}` | `{ note: Note, newer: Note \| null, history: { note: Note, until: number }[], message: { text: string, said: number } \| null }`. `message`: the whole sentences that the person typed and that it quotes, and when. Only for the person. `history`: what it replaced, newest first, and until when each held: an approved note until an approved one came. An approved note that still stands is not in it but in `conflictsWith` |
| `GET /api/search?q&project&typing&chats&near` | `{ hits: Hit[], nothing: boolean, weak: boolean, ms: number }`, memories only, or with `chats=true` passages of past chats only, for the person. `weak`: they may not answer it. With `typing=true`: what has all the words that tell something, the last one perhaps unfinished, in a few milliseconds. With `near=true` also `near: Hit[]`: what AI apps get besides the hits, because it may matter or is in Me › Must know |
| `GET /api/around?ids&near` | `Around`, below: a small piece of the map for one call. `ids`, with commas, are of notes, whole or as agents see them. What is gone is left out. `near`: how many others at most, 12 if not given, up to 500 |
| `GET /api/changes` | Server-sent events, read with `fetch` because `EventSource` cannot send the token: `{"what": "memory" \| "activity" \| "sharing" \| "models" \| "agents" \| "settings" \| "all"}`. Fetch again. `"all"`: this window was too slow to hear everything |
| `GET /api/activity` | `{ activity: Activity[] }`: the last 50 calls of agents since the program started, newest first. The memories are called as they are now, and erased ones are left out. A `plan` is as it is now |
| `GET /api/plans/{id}` | `Plan`. Only for the person |
| `GET /api/checkpoints` | `{ checkpoints: { id, at, why, memories: number }[] }`, newest first, the last 50: the map as it was before every change on this computer of memories that do not belong together, an undo too. A correction or a merge alone keeps none. Of an agent's, `why` has the `why` of its plan: `Before “…”`. `memories`: how many there were. Only for the person |
| `GET /api/checkpoints/{id}` | What going back would do: `{ back: Seen[], change: { now: Seen, then: Seen }[], goes: Seen[], since: Seen[], stays: Seen[], mark: string }`. `mark` stands for all of this. `back` stands again, `goes` does not any more, `change` gets its title, place or `about` back. `since` was saved after that and stays, unless it is named in `without`. `stays`: the person corrected it since, so neither its older version nor what belongs to that comes back |

```ts
type Hit = { kind: "note" | "message"; id: string; text: string; marks: [number, number][]   // matched parts of text
             session: Session | null; note: Note | null; who: Message["who"] | null; at: number; project: string | null }
type Around = {
  notes: { note: Note; newer: Note | null }[]                          // `newer`: what replaced it
  near: Note[]                                                         // the strongest others of the topic that most of them are
                                                                       // in, and of the one above it if there are fewer than three.
                                                                       // What disagrees with one of them comes first
  others: number                                                       // how many there are of these in all
  mayChange: boolean                                                   // false for an agent, and so in most chats
}
type State = {
  version: string; computer: { id: string; name: string }
  revision: number                                                        // another one after every change of the memory
  counts: { projects: number; sessions: number; messages: number        // what can be found, and so nothing forgotten
            notes: number; memories: number                               // the same: what the map shows
            unsorted: number; review: number }                            // of them: in no topic yet, and waiting for a yes
  forgotten: { notes: boolean; sessions: boolean; messages: boolean }     // whether any were, by themselves or with their
                                                                          // project, and can come back
  indexing: { reading: boolean; done: number; total: number }           // sessions of the agents' logs. A database counts as one until it is read
  models: { state: "missing" | "downloading" | "ready" | "off"; done: number; total: number; waiting: number
            error: { text: string; help: string | null } | null           // "missing" because the last download failed
            next: number | null }                                         // and when the next try is
  damage: { text: string; help: string | null } | null                    // the file is damaged, and what to do
  agents: Agent[]; sharing: Sharing; pairing: Pairing["stage"]; folder: string; bytes: number
  settings: Settings
}
// `floating` is null where there is no such window, and it stays away until `floatingAfter`. Screenshots and shared screens
// show it unless `floatingInPictures` is off. `window` is what the window keeps for itself, at most 4 KB.
type Settings = { cards: boolean; floating: boolean | null; floatingAfter: number
                  floatingInPictures: boolean; autoApprove: boolean; window: object }
type Agent = { id: string; name: string; installed: boolean; connected: boolean; sessions: number; note: string | null
  off: boolean                                                            // connected, but switched off in its own settings
  read: boolean | null }                                                  // are its chats read? null: they cannot be
```

## Changing

| Request | Does |
|---|---|
| `POST /api/notes` `{text, title?, place?, about?, project?, replaces?, agent?, made?}` | Saves a memory of at most 1,000 characters as the person, and approved. `place` is a list of names. What it replaces gives it its title, place and `about`, if they are left out. With `agent`, as that agent: not approved, and only in a section that is there. The same note of that agent, project and `made` brought in again is not saved: the answer is the `Note` with `known: true`, or `{ id, erased: true }` if the person erased it. Answers with the `Note` |
| `PUT /api/notes/{id}` `{text?, title?, place?, about?, changed?}` | Changes a memory as the person, who approves it with that. Another sentence makes a new memory that replaces this one, with a new `id`. An empty `title` or `place` takes it away. `changed` is the version that the person read. If it is another one by now, or another memory has replaced this one, nothing is written and the status is 409. Answers with the `Note` and its `before: Before[]`, which undoes the edit |
| `POST /api/places` `{from: string[], to: string[]}` | Renames or moves a topic or section with everything in it, in one step. If `to` is there already they become one. What is about this topic names it as it is called now, unless another one has the same name, also one that only holds what was forgotten or replaced. No memory is approved by that, only the new name. `{ moved: number, left: 0, long: number, before: Before[] }`: `moved` is how many the person sees in another place, and `long` how many are in Me › Must know and too long to come whole with every answer. `before` has all that changed, with what was forgotten or replaced. Of that, what would get too deep stays where it was |
| `POST /api/places` `{notes: {id, place, title?, about?}[], agent?, unplaced?}` | Puts single memories into places, all or none. Answers the same. The same memory twice is an error. No memory is approved by that, only the names of the places. With `agent`, as that agent: no name is approved, and it goes only into a section that is there. With `unplaced: true`, those that somebody has put in a place by now stay there, and `left` says how many |
| `POST /api/places` `{notes: Before[]}` | Undoes what answered with these, in one step: every memory gets back what was stored and marked. One that was changed since stays as it is, and `left` says how many did |
| `POST /api/marks` `{marks: {id, field: "hidden" \| "confirmed" \| "accepted", on, changed?}[]}` | Marks notes, sessions, messages or projects: all of them, or none if one cannot be marked. `accepted`: the person was shown a note and said nothing. It has no effect on a note that disagrees with another. Who confirms one also approves the names of its place, but only with `changed`, the version they read, and if it is still that one. Confirming one that disagrees with others hides those and what they had replaced, but none that is confirmed with it; what had been merged into one of those comes back, unless the confirmed one corrects it. Hiding one also hides its older versions, so that none comes back in its place. Answers `{ hid: string[], changed: {id, field, on}[] }`, to undo it: all that was hidden that way, and which marks were not so before |
| `POST /api/plans/{id}` `{do: "undo", mark, groups?: number[]}` | Takes back what the plan did, or these groups of it, and nothing else. If that changes memories that do not belong together, it saves a checkpoint before. A group in which something was changed since stays as a whole, and is `outdated`; of a topic, only the memories that were changed stay. If `mark` is another one by now, or nothing can be taken back, nothing is done and the status is 409: the error has the `plan` as it is now. Answers with the `Plan` as `GET` does |
| `POST /api/checkpoints/{id}` `{mark, without?: string[]}` | Goes back, and hides of what was saved since those in `without`. If `mark` is another one by now, nothing is done and the status is 409: the error has the `checkpoint` as it is now. A plan that was done since is "undone" with that, and one that was done then is "applied" again. `{ checkpoint: string }`: the map as it was until now, to undo it in the same way |
| `GET /api/erase?id` | `{ sessions, messages, forgotten, notes, goes, taken, alike, again, againWithNotes, state }`: how many an erasure would take, with `forgotten` of the `sessions` under Forgotten, what each of the `notes` says besides the one asked about (`goes`), and what every other note says in which it can still be read, because a sentence of the one stands in the other, or the title of what goes if it has more than three words. `taken` came from it; `alike` is not known to be from there, and stays. Older versions are among them, with "(replaced since)", and what is under Forgotten, with "(forgotten)". `again`: older notes that count again, because what replaced them goes, and `againWithNotes`, if `taken` goes too. `state` stands for the chats and memories that go or are named, each note in the version that was read |
| `POST /api/erase` `{id, notes: boolean, state?}` | Erases for good, everywhere, a project with all its sessions and notes; `notes` includes the other notes taken from it. With the `state` of the question it is refused if that would be others by now, or if one of these notes was changed |
| `POST /api/repair` | Makes a new file from what can still be read in a damaged one, and keeps that beside it. `{ saved: { sessions, messages, notes, incomplete, withoutLogs } \| null }`: null if nothing is wrong. `incomplete`: something could not be read. `withoutLogs`: it does not come back from the agents' logs, because the list of what was erased is not whole |
| `POST /api/agents/{id}` `{connected}` or `{read}` | Adds or removes Vixi Memory in that agent's settings, or says whether its chats are read |
| `POST /api/models` `{on}` | Downloads the search models, or turns them off |
| `POST /api/settings` `{cards?, floating?, floatingAfter?, floatingInPictures?, autoApprove?, window?}` | Whether a chat that can show windows gets a card where an agent used the memory, whether a small window floats for some seconds when that happens, and whether a new memory is approved automatically when it was shown there and the person said nothing. The small window stays away until `floatingAfter`. Turning the last one on turns the small window on, and turning that off turns the last one off. Answers with the `Settings` |

## Sharing

```ts
type Sharing = {
  on: boolean; owner: boolean                                            // is this computer the owner?
  computers: { id: string; name: string; you: boolean; owner: boolean
               seen: number                                              // last heard of, once a day or more while it is on. It begins
                                                                         // when a computer is added
               waits: boolean                                            // after a takeover: until the person agrees there
               old: boolean }[]                                          // it had an older version when it last shared
  routes: { id: string; kind: "git" | "tailscale" | "folder" | "s3"; label: string
            ok: number | null                                            // when all last went well there. Null: never yet
            error: { text: string; help: string | null; needs: Needs | null } | null; busy: boolean
            by: string | null                                            // the computer that this one has it from
            only: string[] }[]                                           // the computers that share with this one only there
  known: { kind: "s3"; label: string; computer: string                   // a bucket that this other computer uses
           endpoint: string; region: string; bucket: string }[]          // all it needs here is a key
  hasWords: boolean                                                      // recovery words that open the memory are here:
                                                                         // on the owner, if its folder is not older than them,
                                                                         // and after `restored`, where they may be old
  recoverySaved: boolean                                                 // the person has them on paper
  wordsWait: boolean                                                     // they are new, and nothing is shared before that
  newOwner: { name: string; known: boolean } | null                      // another computer took over: was that you? Until the
                                                                         // answer nothing goes out from here. Not `known`: it is
                                                                         // new to this one, and `name` is what it calls itself
  former: { id: string; name: string; had: boolean; files: number        // a removed computer left what is not here
            notes: number; sessions: number; erasures: number }[]        // `had`: the person still had it then
  removed: { id: string; name: string }[]                                // all that were removed: what they wrote is still here
  stopped: "twoOwners" | "removed" | "leftOut" | "declined"              // why this computer stopped by itself, if it did. The
           | "copied" | "restored" | null                                // words for it are in `problems`. After `restored` it is
                                                                         // not `on`, and `owner` says whether it was the owner
  problems: string[]                                                     // what the person must know, also when it is off.
}                                                                        // Not what has a field of its own above
type Needs = "folder" | "key" | "words" | "anyway"                       // what the person has to add, then try again.
                                                                         // `anyway`: something cannot be read. They try again,
                                                                         // or the same request goes with `anyway: true`
type Offer = {                                                           // what this computer can use right now
  kind: "git" | "tailscale" | "folder" | "s3"; ready: boolean
  label: string; detail: string                                          // "GitHub, signed in as …"
  help: string | null                                                    // what to do when not ready
  choices: { label: string; value: string }[]                            // folders found, computers on the tailnet
}
type Pairing = { stage: "none" | "waiting" | "compare" | "finishing" | "done" | "failed"
                 role: "owner" | "new" | ""; code: string | null; numbers: [string, string, string] | null
                 other: string | null; expires: number | null; error: string | null
                 replaces: string | null                                 // on the owner: whose place in its list the new one
                                                                         // takes. To be said before the yes
                 stays: string[] }                                       // where this computer's files from before are
```

| Request | Does |
|---|---|
| `GET /api/sharing` | `{ sharing: Sharing, offers: Offer[], pairing: Pairing }` |
| `POST /api/sharing/routes` `{kind, value?, s3?: {endpoint, region, bucket, key, secret}, anyway?}` | Checks the route by writing, reading and deleting a test file, then adds it. The first route turns sharing on. Where sharing had stopped, it begins a new memory with everything in it, also where another one is. `{ stays: string[] }`: where the files of the ones before are. An error if this computer uses the same place already, also under another address |
| `DELETE /api/sharing/routes/{id}?anyway=true` | Reads what is new there, then stops using it on this computer, and deletes nothing there. `{ stays: string \| null }`: where the files are, for "delete it yourself: …". Null if nothing stays. A place that does not answer hears of it later, and after a week without an answer it is in `problems` |
| `POST /api/sharing/now` | Shares now |
| `POST /api/sharing/recovery` | `{ words: string }`: shows the recovery words. Only where `hasWords`, which is on the owner, also after `twoOwners`, `copied` and `restored` |
| `POST /api/sharing/recovery/saved` | The person wrote them down. Sharing goes on, if it waited for that |
| `POST /api/sharing/invite` | Starts adding a computer. Answers with a `Pairing` |
| `POST /api/sharing/join` `{code, value?, s3?, anyway?}` | Starts joining, on the new computer. If the code names a folder that is not found here, or a bucket, the error `needs` it: ask for the folder (`value`) or the key (`s3`, of which only `key` and `secret` count) and send the code again |
| `POST /api/sharing/check` `{words}` | Whether these are 24 recovery words, before asking where the memory is |
| `POST /api/sharing/recover` `{words, kind?, value?, s3?}` | Looks what the 24 words open in one place, chosen as for a route, and changes nothing. Without `kind`, a computer that shares looks in its own places, to take over. `{ found: { vault: string, computers: Sharing["computers"], sessions: number, notes: number, missing: string[] }[] }`. `you` is this computer, if it is in that memory. Here `seen` is always when a computer last wrote, or was added. `missing` says what could not be read |
| `POST /api/sharing/recover` `{…, sure: true, vault, keep: string[], anyway?}` | Brings that memory back. This computer is then the owner, and of the others only those in `keep` stay. `{ words: string, stays: string[] }`: the new words, and where the files are that this computer shared before. The old words open nothing any more. See `wordsWait` |
| `POST /api/sharing/owner` `{accept: boolean}` | The answer to `newOwner`. `false` stops sharing here |
| `POST /api/sharing/former` `{id, add: boolean}` | Adds what a removed computer left, or deletes it on every way of this computer. Whichever computer has it in `former` can answer, not only the owner |
| `POST /api/sharing/answer` `{same: boolean}` | The numbers are the same, or not. `false` also gives up before and after that, and the next `Pairing` is `failed`. If the numbers differ, its `error` warns that somebody may have changed the code. Once the new computer is added, `false` is an error |
| `DELETE /api/sharing/computers/{id}?have=true` | Removes a computer, owner only. `have` must be said: whether the person still has it. If so, what it wrote last is read first. Another computer has to answer, or a way that keeps files, so over Tailscale alone one has to be on. `{ signOut: string[] }`: if the person does not have it, the ways it used, where it should be signed out |

## For the cards in a chat

A card asks the background process itself, because the program of its chat may have ended. That is another address, also
on `127.0.0.1`, which stays the same after a restart. The result of a call has it in its `_meta`, for the card alone:
`"vixi-memory/card": { at: "http://127.0.0.1:<port>", key: string }`. Every request needs the header `X-Card: <key>`. It can come
from any page. Whatever is wrong with the key, the status is 403 and the error says "This is not for you".
[The design](DESIGN.md#5-processes) says what a key can do and what not.

| Request | |
|---|---|
| `GET /card/this` | What the card shows, as it is now: the `Plan`, or for a new memory `{ state: "done" \| "undone" \| "changed", note: Note }`. `"changed"`: the person approved, renamed, moved, edited or brought it back since, so it stays. `null` for a card that only shows memories |
| `POST /card/undo` `{mark, groups?: number[]}` | Takes that back, or only these groups of a plan, and answers as `this`. Of a plan only if `mark` is still the one that `this` gave. A new memory is forgotten, if it is still as it was saved and nobody brought it back since. Otherwise nothing is done, and the status is 409 |
| `GET /card/{state, map, notes, search, around}` | What an agent can read at `/api/` |
