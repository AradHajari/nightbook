import type { Around, Note, Session } from "../api/types"
import { needsYou } from "../needs-you"
import { starOf } from "../sky/strength"
import { alike, calledBy, count, nameOf, shortDay, titleOf, unmarked } from "../words"

/** Something in the memory, with its name. */
export type Star = {
  id: string
  kind: "note" | "conversation"
  name: string
  /** So many letters another name begins with too. */
  shared: number
  /** All of it, for those who hear it. */
  whole: string
  /** The day of a conversation, or where something belongs that is from elsewhere. */
  after: string | null
  /** The agent touched it. The others lie around it. */
  lit: boolean
  /** It waits for the person. */
  waits: boolean
  /** It belongs to another place, so no line leads to it. */
  away: boolean
  /** Forgotten a moment ago. Its place stays free until it is certain. */
  gone: boolean
  size: number
  bright: number
}

/** A project, a subject or the person, and what hangs on it. */
export type FanOf = {
  hub: string
  count: string | null
  /** What a call touched, the best first, and then what lies around that. */
  stars: Star[]
  /** How many there are. Of a large project only the first ones are there until somebody asks for all. */
  of: number
}

/** The program gives no more notes than this around one. */
export const MOST = 500

export function fanOf({ notes, sessions, projects, place, near, others, passage }: Around): FanOf {
  const called = calledBy(projects)
  const hub = place.subject ?? (place.project === null ? "You" : called(place.project))
  const isHub = (name: string) => name.trim().toLowerCase() === hub.toLowerCase()
  // Around a subject everything belongs, and it helps to know the project.
  const isElsewhere = (project: string | null) => place.subject === null && project !== place.project
  const after = (project: string | null) => {
    if (place.subject !== null) return project && called(project)
    return isElsewhere(project) ? called(project) : null
  }

  const ofNote = (note: Note, lit: boolean): Star => ({
    id: note.id,
    kind: "note",
    name: nameOf(note.text),
    whole: unmarked(note.text),
    lit,
    shared: 0,
    gone: note.hidden,
    after: after(note.project),
    waits: needsYou(note),
    away: isElsewhere(note.project) && !note.about.some(isHub),
    ...starOf(note),
  })
  const ofSession = (session: Session, lit: boolean): Star => ({
    id: session.id,
    kind: "conversation",
    name: titleOf(session),
    whole: titleOf(session),
    lit,
    shared: 0,
    after: after(session.project) ?? shortDay(session.started),
    gone: session.hidden,
    waits: false,
    away: isElsewhere(session.project),
    size: 3.2,
    bright: 1,
  })

  // The conversation with the sentence that was found is the first one.
  const talks = sessions.toSorted(
    (a, b) => Number(b.id === passage?.session) - Number(a.id === passage?.session),
  )
  const from = notes[0]?.from
  const all = [
    ...notes.map(({ note, newer }) => ofNote(newer ?? note, true)),
    ...talks.map((session) => ofSession(session, true)),
    ...(from ? [ofSession(from, false)] : []),
    ...near.map((note) => ofNote(note, false)),
  ]
  const there = new Set<string>()
  const each = all.filter(({ id }) => !there.has(id) && there.add(id))
  const shared = alike(each.map(({ name }) => name))
  const stars = each.map((star, i) => ({ ...star, shared: shared[i] }))
  return {
    hub,
    count: place.notes ? count(place.notes, "note") : null,
    stars,
    of: stars.length + (near.length < MOST ? Math.max(0, others - near.length) : 0),
  }
}
