import type { Tree, Topic } from "../map/tree"
import { SECTIONS, UNSORTED } from "../map/colours"
import { topicId } from "../map/tree"
import { matchWords, wordsOf } from "../search/words"
import { wayOf } from "../words"

export const DEEPEST = 3
export const LONGEST_NAME = 40
/** What is in this topic, or in one in it, comes with every answer that an AI app gets, up to `MOST_KNOWN` of them. */
export const MUST_KNOW = ["Me", "Must know"]
export const MOST_KNOWN = 12

export type Option = { id: string; text: string; place: string[]; isNew: boolean }

const same = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()

const namesIn = (text: string) =>
  text
    .split(/[/›]/)
    .map((name) => name.trim().slice(0, LONGEST_NAME))
    .filter(Boolean)

/** What somebody wrote, as names: "Projects / Harbor" and "Projects › Harbor" are the same. */
export const readPlace = (text: string) => namesIn(text).slice(0, DEEPEST)

/** Its name alone is enough: nobody means another section with it. */
const isMustKnow = (place: string[]) =>
  place.length === 1 ? same(place[0], MUST_KNOW[1]) : topicId(place) === topicId(MUST_KNOW)

export const isInMustKnow = (place: string[]) =>
  topicId(place.slice(0, MUST_KNOW.length)) === topicId(MUST_KNOW)

/** The same names as they are written already. */
export function asWritten(place: string[], tree: Tree): string[] {
  if (isMustKnow(place)) return MUST_KNOW
  const known = tree.byId.get(topicId(place)) as Topic | undefined
  if (known) return known.place
  const section = SECTIONS.find((name) => same(name, place[0]))
  const above: string[] = place.length > 1 ? asWritten(place.slice(0, -1), tree) : []
  return above.length ? [...above, place.at(-1)!] : [section ?? place[0]]
}

/** How many levels are in a topic, itself too. */
export const heightOf = (topic: Topic): number => 1 + Math.max(0, ...topic.topics.map(heightOf))

const MOST = 8

/** What goes somewhere: where it is now, how many names its new place may have, and itself if it is a topic. */
export type Going = { here: string[]; room: number; topic: Topic | null }

/** Neither where it is already, nor too far down, nor into itself. And nothing is put away as unsorted. */
export function mayGoTo(place: string[], { here, room, topic }: Going) {
  const id = topicId(place)
  const isInside = topic !== null && `${id}/`.startsWith(`${topic.id}/`)
  return place.length <= room && id !== topicId(here) && !same(place[0], UNSORTED) && !isInside
}

/** Where something can go, for what was written so far. */
export function placesFor(text: string, tree: Tree, going: Going): Option[] {
  const { here, topic } = going
  const words = wordsOf(text)
  const typed = namesIn(text)
  const known = new Map([[topicId(MUST_KNOW), MUST_KNOW]])
  for (const { id, place, depth } of tree.topics) if (depth) known.set(id, place)
  for (const name of SECTIONS) if (!known.has(topicId([name]))) known.set(topicId([name]), [name])
  const there = [...known]
    .filter(([, place]) => mayGoTo(place, going))
    .filter(([, place]) => !words.length || matchWords(wayOf(place), words))
    .map(([id, place]) => ({ id, text: wayOf(place), place, isNew: false }))
  // One whose own name was written comes before those that only lie in it.
  const own = ({ place }: Option) => Number(words.length > 0 && !matchWords(place.at(-1)!, words))
  const found = there.sort((a, b) => own(a) - own(b)).slice(0, MOST)
  if (!typed.length || known.has(topicId(typed)) || isMustKnow(typed)) return found
  // Who writes the name of the topic itself does not want another one around it.
  if (topic && same(topic.name, typed.at(-1)!)) return found
  const add = (place: string[]) => {
    const id = topicId(place)
    if (!mayGoTo(place, going) || known.has(id) || found.some((one) => one.id === id)) return
    found.push({ id, text: wayOf(place), place, isNew: true })
  }
  if (typed.length === 1 && here[0] && !same(here[0], UNSORTED)) add([here[0], typed[0]])
  add(asWritten(typed, tree))
  return found
}
