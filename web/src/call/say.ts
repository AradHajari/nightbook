import type { Around, Mark, Note, Session } from "../api/types"
import { needsYou } from "../needs-you"
import type { Mark as Star } from "../sky/graph"
import { calledBy, count, day, messageOf, NO_PROJECT, titleOf, unmarked } from "../words"
import type { Call } from "./call"

/** Something the person can do in the card itself. */
export type Act = { label: string; marks: Mark[] }

export type Saying = {
  main: string
  /** Facts in a row, small. */
  facts: string[]
  /** What waits for the person, where they cannot settle it here. */
  needs: string | null
  acts: Act[]
  /** A sentence in the place of the facts, such as the question that nothing answers. */
  small?: string
  /** Nothing of the memory is shown: this is the window speaking. */
  own?: boolean
}

const NOT_THERE = ["Nightbook does not answer", "click to try again"]
const GONE = "Erased or forgotten since"

const plain = (main: string, ...facts: string[]): Saying => ({
  main: unmarked(main),
  facts,
  needs: null,
  acts: [],
})
const own = (main: string, ...facts: string[]): Saying => ({ ...plain(main, ...facts), own: true })

/** What of it can still be shown. The person's own card also gets what is hidden. */
export function stillThere({ notes, sessions, ...rest }: Around): Around {
  return {
    ...rest,
    notes: notes.filter(({ note, newer }) => !(newer ?? note).hidden),
    sessions: sessions.filter((session) => !session.hidden),
  }
}

/**
 * One call in plain words, as things are now. It is null as long as that is not known. `undo` takes back what the
 * person just did in this card.
 */
export function say(call: Call, around: Around | null, offline = false, undo: Act | null = null) {
  const { tool, state, words } = call
  if (state === "stopped") return plain(words || "Forget something", "Stopped")
  if (state === "running") {
    return tool === "forget" ? own("Forgetting") : plain(words, tool === "recall" ? "Searching" : "Saving")
  }
  if (tool === "recall") return sayFound(call, around, offline)
  if (tool === "forget") return sayForgotten(call, around, offline)
  return saySaved(call, around, offline, undo)
}

function sayFound({ state, words, ids, found, weak }: Call, around: Around | null, offline: boolean) {
  if (state === "failed") return { ...own("The search did not work"), small: words }
  if (!ids.length) return { ...own("Nothing relevant"), small: words }
  if (offline) return plain(words || "A search", ...NOT_THERE)
  if (!around) return null
  const { notes, sessions, passage } = stillThere(around)
  if (!notes.length && !sessions.length) return own("What it found is gone", GONE)

  const best = notes[0] && (notes[0].newer ?? notes[0].note)
  const all = found ?? { notes: notes.length, sessions: sessions.length }
  const parts = [all.notes && count(all.notes, "note"), all.sessions && count(all.sessions, "conversation")]
  const gone = all.notes + all.sessions - notes.length - sessions.length
  const facts = [parts.filter(Boolean).join(", "), ...(gone > 0 ? [`${gone} gone since`] : [])]
  return plain(best?.text ?? passage?.text ?? words, ...(weak ? ["Possible match"] : []), ...facts)
}

function sayForgotten({ state, ids }: Call, around: Around | null, offline: boolean) {
  const nothing = state === "failed" ? own("Nothing was forgotten") : own("Forgotten", "Undo in Nightbook")
  if (offline) return own("Forgotten", ...NOT_THERE)
  if (!around) return ids.length ? null : nothing
  const [message, note, session] = [around.messages[0], around.notes[0]?.note, around.sessions[0]]
  const thing: Hideable | undefined = message
    ? { ...message, text: messageOf(message), project: message.session.project, inside: message.session }
    : (note ?? (session && { ...session, text: titleOf(session) }))
  if (!thing) return nothing
  if (state === "failed") {
    return plain(thing.text, note?.confirmed ? "Not forgotten: you approved it" : "Not forgotten")
  }
  const isAway = thing.hidden || thing.inside?.hidden
  return isAway ? sayHidden(thing, around) : plain(thing.text, "Forgotten, then brought back")
}

type Hideable = {
  id: string
  text: string
  hidden: boolean
  project: string | null
  /** The conversation that a message is in. */
  inside?: Session
}

/** What went with its whole project, or with its conversation, comes back only with that, and not from here. */
function sayHidden({ id, text, project, inside }: Hideable, { projects }: Around, undo = undoOf(id)): Saying {
  const away = projects.find(({ name, hidden }) => hidden && name === project)
  if (away?.name === NO_PROJECT) return own(text, "Forgotten with all other chats")
  if (away) return own(text, `Forgotten with all of ${away.title}`)
  if (inside?.hidden) return own(text, "Forgotten with its conversation")
  return { ...own(text, "Forgotten"), acts: [undo] }
}

function saySaved({ state, words, known }: Call, around: Around | null, offline: boolean, undo: Act | null) {
  if (state === "failed") return plain(words, "Not saved")
  if (offline) return own("A note was remembered", ...NOT_THERE)
  // Words of the memory are only shown once it said that they are still there.
  if (!around) return null
  const [entry] = around.notes
  if (!entry) return own("This note is gone", GONE)
  const note = entry.newer ?? entry.note
  if (note.hidden) return sayHidden(note, around, undo ?? undefined)
  const how = entry.newer ? "Replaced by this newer note" : known ? "Already remembered" : "Remembered"
  const saying = { ...about(note, around.mayChange), facts: [how, calledBy(around.projects)(note.project)] }
  if (!note.confirmed) return saying
  return { ...saying, facts: [...saying.facts, "approved"], acts: undo ? [undo] : [] }
}

const undoOf = (id: string): Act => ({ label: "Undo", marks: [{ id, field: "hidden", on: false }] })

/** The star whose words the card shows. */
export function mainOf({ notes, sessions, passage }: Around) {
  const [entry] = notes
  if (entry) return (entry.newer ?? entry.note).id
  return passage?.session ?? sessions[0]?.id ?? null
}

/** What stands beside the words, once somebody points at it. */
export function sayStar({ notes, near, sessions, projects }: Around, id: string) {
  const called = calledBy(projects)
  const note = [...notes.map(({ note, newer }) => newer ?? note), ...near].find((one) => one.id === id)
  if (note) return sayNote(note, called)
  const from = notes.flatMap(({ from }) => from ?? [])
  const session = [...sessions, ...from].find((one) => one.id === id)
  return session ? saySession(session, called) : null
}

/** What a project is called where the words are shown. */
type Called = (project: string | null) => string

export function sayNote(note: Note, called: Called): Saying {
  return { ...about(note, false), facts: ["Note", called(note.project)] }
}

export function saySession(session: Session, called: Called): Saying {
  return plain(titleOf(session), "Conversation", called(session.project), day(session.started))
}

export function sayProject({ name, notes }: Star, sessions: number): Saying {
  const facts = [notes && count(notes, "note"), sessions && count(sessions, "conversation")]
  return plain(name, ...facts.filter((fact) => fact !== 0))
}

export const saySubject = ({ name, notes }: Star): Saying => plain(name, count(notes, "note"))

function about(note: Note, mayChange: boolean): Saying {
  const saying = plain(note.text)
  if (!needsYou(note)) return saying
  if (note.conflictsWith.length) return { ...saying, needs: "another note disagrees" }
  if (!mayChange) return { ...saying, needs: "not approved yet" }
  const { id } = note
  const acts: Act[] = [
    { label: "Approve", marks: [{ id, field: "confirmed", on: true }] },
    { label: "Forget", marks: [{ id, field: "hidden", on: true }] },
  ]
  return { ...saying, acts }
}
