import type { Note } from "../api/types"
import { needsYou } from "../needs-you"
import { unmarked } from "../words"

/** What there is to know about a memory, small, below it. */
export type Below = {
  text: string
  /** Where it was before. */
  place?: string[]
  /** The section of that place, if it does not begin with it. */
  section?: string
  /** What a press on it does, if it does something. */
  act?: string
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
  /** Nobody said yes to it, or it disagrees with another one. */
  waits: boolean
  /** What it said before. */
  old?: string | null
  /** Forgotten. */
  gone: boolean
  below: Below | null
}

/** A topic, and what of it was used or saved. */
export type Branch = { place: string[]; leaves: Leaf[] }

export const plain = (text: string) =>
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
    waits: needsYou(note),
    gone: note.hidden,
    below,
  }
}

const key = (place: string[]) => place.map((name) => name.trim().toLowerCase()).join("\n")

/** One branch for each topic, that of the best memory first. */
export function branchesOf(leaves: Leaf[]): Branch[] {
  const topics = new Map<string, Branch>()
  for (const leaf of leaves) {
    const topic = topics.get(key(leaf.place)) ?? { place: leaf.place, leaves: [] }
    topic.leaves.push(leaf)
    topics.set(key(leaf.place), topic)
  }
  return [...topics.values()]
}
