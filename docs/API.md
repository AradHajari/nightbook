# The local API

The window talks to the background process over HTTP on `127.0.0.1`. Agents do not use this; they use MCP. The
window in a chat reads the same addresses as MCP resources (`ui://nightbook/api/notes`). Because an agent can do that too,
nothing hidden is given there.

- `nightbook open` opens `http://127.0.0.1:<port>/#ticket=…`. A ticket works once, within a minute. The window sends it
  to `POST /api/session` `{ticket}`, gets `{token}`, keeps that in `sessionStorage` and clears the address bar. Every
  other request needs `Authorization: Bearer <token>`. On a 401 the window says: run `nightbook open`. The token is new
  each time the process starts, and so is the port: nothing else can be kept in the browser. While a window
  listens to `/api/changes`, the process stays.
- `GET /api/hello?nonce=…` needs no token. `{proof}` is the SHA-256 of `nightbook <token> <nonce>`, in hexadecimal. With
  it, a program that has read the token from `process.json` makes sure that it talks to Nightbook before it sends it.
- Requests whose `Host` is not `127.0.0.1:<port>` or `localhost:<port>`, or whose `Origin` is anything else, get 403.
- Bodies are JSON. Times are milliseconds since 1970. An error is `{"error": "One plain sentence.", "help": "What to
  do, or null"}` with a status: 404 where there is no such thing, or no longer, 500 where Nightbook could not read or
  write its own files, and otherwise 400. True and false must be said: a missing `on` is an error, not a guess. Sharing adds
  `needs`: `"folder"`, `"key"` or `"words"` when the person has to add or correct that, and otherwise null.

## Shapes

```ts
type Note = {
  id: string; text: string; about: string[]; project: string | null   // null: everywhere
  quote: string | null; source: string | null                         // the message the quote is in
  agent: string | null                                                // who saved it; null: the person
  computer: string; made: number
  confirmed: boolean; accepted: boolean                               // approved by the person; by itself
  hidden: boolean
  used: { times: number; at: number } | null                          // how often agents found it here, and when last
  replaces: { id: string; text: string; made: number }[]; replacedBy: string | null
  conflictsWith: string[]
}
// Without a title from its agent, `title` is how the session begins, with `…` where it was cut.
type Session = { id: string; agent: string; native: string; project: string; title: string; started: number;
                 last: number; messages: number; computer: string; hidden: boolean }
type Message = { id: string; session: string; who: "person" | "agent" | "program"; said: number; text: string;
                 hidden: boolean }   // by itself, or with its session or project
// What an agent did. It names what was found and does not repeat it: fetch the note or the session.
type Activity = { id: string; at: number; tool: "recall" | "remember" | "forget"; agent: string; project: string | null;
                  query: string | null; weak: boolean; notes: string[]; sessions: string[]   // the best first
                  passage: string | null                                                     // for `around`
                  process?: number }   // the agent's `nightbook mcp`, to find its app. Not in the chat's copy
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
| `GET /api/map` | `{ projects: Project[], notes: Note[] }`: every project with something to see and every hidden one, and every note that is not hidden or replaced |
| `GET /api/notes?project&hidden&before&limit` | `{ notes: Note[], more: boolean }`, newest first. A page can hold a few more than `limit`, so that it never ends between two of the same time. With `hidden=true`: what was forgotten by itself, or of a hidden `project` what comes back with it |
| `GET /api/sessions?project&hidden&before&limit` | `{ sessions: Session[], more: boolean }`, in the same way |
| `GET /api/messages?hidden=true&project&before&limit` | `{ messages: { message: Message, session: Session }[], more: boolean }`, in the same way: the messages that were forgotten by themselves. All others are read with their session. Only for the person |
| `GET /api/sessions/{id}?around&limit` | `{ session: Session, messages: Message[], before: boolean, after: boolean }` |
| `GET /api/notes/{id}` | `{ note: Note, newer: Note \| null, history: { note: Note, until: number }[], message: Message \| null, session: Session \| null }`. `history`: what it replaced, newest first, and until when each held: an approved note until an approved one came. An approved note that still stands is not in it but in `conflictsWith` |
| `GET /api/search?q&project&typing` | `{ hits: Hit[], nothing: boolean, weak: boolean, ms: number }`. `weak`: they may not answer it. With `typing=true`: what has all the words that tell something, the last one perhaps unfinished, in a few milliseconds |
| `GET /api/around?ids&passage&near` | `Around`, below: a small piece of the map for one call. `ids`, with commas, are of notes, sessions or messages (which give their session), whole or as agents see them. What is gone is left out. `near`: how many others at most, 12 if not given, up to 500 |
| `GET /api/changes` | Server-sent events, read with `fetch` because `EventSource` cannot send the token: `{"what": "memory" \| "activity" \| "sharing" \| "models" \| "agents" \| "settings" \| "all"}`. Fetch again. `"all"`: this window was too slow to hear everything |
| `GET /api/activity` | `{ activity: Activity[] }`: the last 50 calls of agents since the program started, newest first |

```ts
type Hit = { kind: "note" | "message"; id: string; text: string; marks: [number, number][]   // matched parts of text
             session: Session | null; note: Note | null; who: Message["who"] | null; at: number; project: string | null }
type Around = {
  notes: { note: Note; newer: Note | null; from: Session | null }[]    // `from`: the conversation it came from
  sessions: Session[]
  place: { project: string | null; subject: string | null; notes: number }   // what most of it belongs to, and all notes there,
                                                                       // those too that belong elsewhere and are about it.
                                                                       // For a chat outside of any project it is what the
                                                                       // first note is about, if that is anything
  near: Note[]                                                         // others there: that disagree, about the same, new
  others: number                                                       // how many there are of these in all
  passage: { text: string; message: string; session: string; who: Message["who"] } | null   // the sentence that matched, until
                                                                       // it is forgotten
  messages: { id: string; text: string; hidden: boolean; session: Session }[]   // the messages of `ids`, and how they begin.
                                                                       // Of one that is hidden, by itself or with its session,
                                                                       // only the person hears, and `sessions` has nothing of it
  projects: { name: string; title: string; hidden: boolean }[]         // the projects of all above. `title`: how the window calls
                                                                       // it, longer where two would have the same
  mayChange: boolean                                                   // false for an agent, and so in most chats
}
type State = {
  version: string; computer: { id: string; name: string }
  revision: number                                                        // another one after every change of the memory
  counts: { projects: number; sessions: number; messages: number; notes: number; review: number }
                                                                          // what can be found, and so nothing forgotten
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
  read: boolean | null }                                                  // are its conversations read? null: it cannot be
```

## Changing

| Request | Does |
|---|---|
| `POST /api/notes` `{text, about, project, replaces?, agent?, made?}` | Saves a note of at most 1,000 characters as the person: confirmed. With `agent`, as that agent: not confirmed. The same note of that agent, project and `made` brought in again is not saved: the answer is the `Note` with `known: true`, or `{ id, erased: true }` if the person erased it. Answers with the `Note` |
| `POST /api/marks` `{marks: {id, field: "hidden" \| "confirmed" \| "accepted", on}[]}` | Marks notes, sessions, messages or projects: all of them, or none if one cannot be marked. `accepted`: the person was shown a note and said nothing. It has no effect on a note that disagrees with another. Confirming one that disagrees with others hides those and what they had replaced, but none that is confirmed with it. Answers `{ hid: string[] }`, all that was hidden that way, to undo it |
| `GET /api/erase?id` | `{ sessions, messages, notes, taken, alike, again, againWithNotes, state }`: how many an erasure would take, and what every other note says in which it can still be read, because a sentence of the one stands in the other. `taken` came from it; `alike` is not known to be from there, and stays. Older versions are among them, with "(replaced since)". `again`: older notes that count again, because what replaced them goes, and `againWithNotes`, if `taken` goes too. `state` stands for the conversations and notes that go or are named |
| `POST /api/erase` `{id, notes: boolean, state?}` | Erases for good, everywhere, a project with all its sessions and notes; `notes` includes the other notes taken from it. With the `state` of the question it is refused if that would be others by now |
| `POST /api/repair` | Makes a new file from what can still be read in a damaged one, and keeps that beside it. `{ saved: { sessions, messages, notes, incomplete, withoutLogs } \| null }`: null if nothing is wrong. `incomplete`: something could not be read. `withoutLogs`: it does not come back from the agents' logs, because the list of what was erased is not whole |
| `POST /api/agents/{id}` `{connected}` or `{read}` | Adds or removes Nightbook in that agent's settings, or says whether its conversations are read |
| `POST /api/models` `{on}` | Downloads the search models, or turns them off |
| `POST /api/settings` `{cards?, floating?, floatingAfter?, floatingInPictures?, autoApprove?, window?}` | Whether a chat that can show windows gets a card where an agent used the memory, whether a small window floats for some seconds when that happens, and whether a new note is approved when it was shown there and the person said nothing. The small window stays away until `floatingAfter`. Turning the last one on turns the small window on, and turning that off turns the last one off. Answers with the `Settings` |

## Sharing

```ts
type Sharing = {
  on: boolean; owner: boolean                                            // is this computer the owner?
  computers: { id: string; name: string; you: boolean; owner: boolean
               seen: number                                              // last heard of, once a day or more while it is on. It begins
                                                                         // when a computer is added
               waits: boolean }[]                                        // after a takeover: until the person agrees there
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
