import type { Mark, Note } from "../api/types"
import { unmarked } from "../words"

/** Something the person can do right here. */
export type Act = { label: string; marks: Mark[] }

/** What there is to know about a memory, small, below it. */
export type Below = {
  text: string
  /** Where it was before. */
  place?: string[]
  acts?: Act[]
  /** It is said at once, and not only when the memory is open. */
  loud?: boolean
}

/** A memory at the tip of a branch. */
export type Leaf = {
  id: string
  title: string
  /** The sentence behind the title, unless that says all of it. */
  text: string | null
  /** The title is only how the sentence begins, so the sentence stands in its place. */
  isStart: boolean
  place: string[]
  strength: number
  /** Nobody said yes to it. */
  waits: boolean
  /** Forgotten. */
  gone: boolean
  below: Below | null
}

/** Another memory of the same topic. It only shows where this is. */
export type Neighbour = { id: string; title: string }

/** A topic, and what of it was used or saved. */
export type Branch = { place: string[]; leaves: Leaf[]; near: Neighbour[] }

/** So many neighbours say where something is. More would look like a result. */
const NEAR = 4

const plain = (text: string) =>
  text
    .trim()
    .replace(/[.。…]+$/, "")
    .toLowerCase()

export function leafOf(note: Note, below: Below | null = null): Leaf {
  const [title, text] = [unmarked(note.title), unmarked(note.text)]
  const isStart = title.endsWith("…") && plain(text).startsWith(plain(title))
  return {
    id: note.id,
    title,
    text: plain(title) === plain(text) ? null : text,
    isStart,
    place: note.place,
    strength: note.strength,
    waits: !(note.confirmed || note.accepted),
    gone: note.hidden,
    below,
  }
}

const key = (place: string[]) => place.map((name) => name.trim().toLowerCase()).join("\n")

/** One branch for each topic, that of the best memory first. */
export function branchesOf(leaves: Leaf[], near: Note[] = []): Branch[] {
  const topics = new Map<string, Branch>()
  for (const leaf of leaves) {
    const topic = topics.get(key(leaf.place)) ?? { place: leaf.place, leaves: [], near: [] }
    topic.leaves.push(leaf)
    topics.set(key(leaf.place), topic)
  }
  for (const { id, title, place } of near) {
    const topic = topics.get(key(place))
    if (topic && topic.near.length < NEAR) topic.near.push({ id, title: unmarked(title) })
  }
  return [...topics.values()]
}
