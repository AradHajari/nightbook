import type { Memory, Session } from "../api/types"
import { needsYou } from "../needs-you"
import { alike, count, day, holds, nameOf, onDay, titleOf, titles, unmarked } from "../words"
import { starOf } from "./strength"

/** From so many notes on a subject is a star of its own. A project always is. */
const SUBJECT_FROM = 3
const HALF_YEAR = 180 * 86_400_000

export type Mark = {
  id: string
  /** Projects and subjects are the large stars. */
  kind: "project" | "subject" | "note" | "session"
  name: string
  /** So many letters another name begins with too. */
  shared: number
  /** What it says when it is pointed at. */
  hint: string
  size: number
  bright: number
  /** Waits for the person: the only marks that glow. */
  needs: boolean
  /** A note that says something else about the same thing. */
  twin: string | null
  /** The large stars it hangs on, the smallest first: that one says best what it is about. */
  on: string[]
  /** How many notes hang on it. */
  notes: number
}

/** The marks with the most important ones first. */
export type Graph = { large: Mark[]; small: Mark[] }

export const EMPTY: Graph = { large: [], small: [] }

export const isLarge = ({ kind }: Mark) => kind === "project" || kind === "subject"

const keyOf = (name: string) => name.trim().toLowerCase()
/** A subject goes by its name, however it is written. */
export const subjectId = (name: string) => `about ${keyOf(name)}`
/** Notes that hold everywhere belong to the person. */
export const YOU = subjectId("you")

const drawn = new WeakMap<Memory, Graph>()

/** The map of a memory, made once for everybody who asks. */
export function mapOf(memory: Memory) {
  if (!drawn.has(memory)) drawn.set(memory, graphOf(memory))
  return drawn.get(memory)!
}

/** The notes that hang on a large star, the newest first. */
export function notesOn(memory: Memory, star: string) {
  const ids = new Set(mapOf(memory).small.flatMap(({ id, on }) => (on.includes(star) ? [id] : [])))
  return memory.notes.filter(({ id }) => ids.has(id)).sort((a, b) => b.made - a.made)
}

/** What the notes are about, and which note hangs on what. A subject and a project of the same name are one star. */
export function graphOf({ projects, notes }: Memory, now = Date.now()): Graph {
  const title = titles(projects)
  const shown = projects.filter((project) => !project.hidden)
  const projectOf = new Map(shown.map(({ name }) => [subjectId(title(name)), name]))

  const starsOf = new Map<string, string[]>()
  const amount = new Map<string, number>()
  const spellings = new Map<string, Map<string, number>>()
  for (const note of notes) {
    const stars = new Set([note.project ?? YOU])
    for (const name of note.about) {
      const id = projectOf.get(subjectId(name)) ?? subjectId(name)
      stars.add(id)
      const ways = spellings.get(id) ?? new Map<string, number>()
      spellings.set(id, ways.set(name.trim(), (ways.get(name.trim()) ?? 0) + 1))
    }
    starsOf.set(note.id, [...stars])
    for (const id of stars) amount.set(id, (amount.get(id) ?? 0) + 1)
  }

  const blank = { shared: 0, needs: false, twin: null, on: [] }
  const large: Mark[] = shown.map(({ name, sessions, last }) => {
    const all = amount.get(name) ?? 0
    return {
      ...blank,
      id: name,
      kind: "project",
      name: title(name),
      notes: all,
      hint: `${holds(all, sessions)}${last > 0 ? `. Last used ${onDay(last, now)}` : ""}.`,
      size: Math.min(17, 4.5 + 1.5 * Math.sqrt(all) + 0.3 * Math.sqrt(sessions)),
      bright: 1 - 0.4 * Math.min(1, Math.max(0, now - last) / HALF_YEAR),
    }
  })
  const isProject = new Set(shown.map(({ name }) => name))
  for (const [id, all] of amount) {
    if (isProject.has(id) || !(id === YOU || (id.startsWith("about ") && all >= SUBJECT_FROM))) continue
    const [name] = [...(spellings.get(id) ?? [])].sort((a, b) => b[1] - a[1])[0] ?? []
    large.push({
      ...blank,
      id,
      kind: "subject",
      name: id === YOU ? "You" : name!,
      notes: all,
      hint: `${count(all, "note")}.`,
      size: Math.min(15, 4 + 1.5 * Math.sqrt(all)),
      bright: 0.92,
    })
  }
  // Where there is no room for all, a project says more than a subject of its size.
  const weight = ({ kind, size }: Mark) => size + (kind === "project" ? 4 : 0)
  large.sort((a, b) => weight(b) - weight(a) || a.id.localeCompare(b.id))

  const there = new Map(large.map((star) => [star.id, star]))
  const known = new Set(notes.map((note) => note.id))
  const names = notes.map((note) => nameOf(note.text))
  const shared = alike(names)
  const small = notes.flatMap((note, i): Mark[] => {
    const on = starsOf.get(note.id)!.flatMap((id) => there.get(id) ?? [])
    // A note whose project is not known has no place here. The list still has it.
    if (!on.length) return []
    const mark: Mark = {
      id: note.id,
      kind: "note",
      name: names[i],
      shared: shared[i],
      hint: unmarked(note.text),
      needs: needsYou(note),
      twin: note.conflictsWith.find((id) => known.has(id)) ?? null,
      on: on.sort((a, b) => a.notes - b.notes || a.id.localeCompare(b.id)).map((star) => star.id),
      notes: 0,
      ...starOf(note, now),
    }
    return [mark]
  })
  small.sort((a, b) => b.on.length - a.on.length || b.size - a.size || a.id.localeCompare(b.id))
  // Every star has its turn: first comes the best note of each, then the second one.
  const turns = new Map<string, number>()
  const turn = new Map<Mark, number>()
  for (const mark of small) {
    const at = mark.needs ? -1 : (turns.get(mark.on[0]) ?? 0)
    turn.set(mark, at)
    if (!mark.needs) turns.set(mark.on[0], at + 1)
  }
  small.sort((a, b) => turn.get(a)! - turn.get(b)!)
  return { large, small }
}

/** A conversation is only out while its project is open. */
export const talkOf = (session: Session): Mark => ({
  id: session.id,
  kind: "session",
  name: titleOf(session),
  shared: 0,
  needs: false,
  twin: null,
  notes: 0,
  hint: `${titleOf(session)}. ${day(session.started).replace(/^./, (first) => first.toUpperCase())}.`,
  on: [session.project],
  size: 3.2,
  bright: 1,
})
