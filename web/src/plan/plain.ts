// What changed, in the words of every day. The cards in a chat, the small window and the page beside the map all ask here.

import type { Group, Named, Note, Plan } from "../api/types"
import { leafOf, type Leaf } from "../branch/branch-of"
import { isInMustKnow } from "../panel/place"
import { count, unmarked } from "../words"
import { ALONE, isMoved, noteOf } from "./plan"

/** One thing that changed. */
export type Row = {
  key: string
  /** Of which group it is. */
  n: number
  /** Gives the colour. */
  section: string
  title: string
  isGone: boolean
  isUndone?: true
  /** In a few words, and perhaps a part of a place that ends them. */
  line: string
  place: string[]
  of?: string
  /** The words before and now. */
  old: string[]
  now: string[]
  /** What comes with every answer is not overlooked. */
  isOpen: boolean
}

type Names = Pick<Note, "title" | "place" | "about">

const WORDS = ["no", "one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"]
const inWords = (n: number) => WORDS[n] ?? n.toLocaleString("en")
const capital = (text: string) => text[0].toUpperCase() + text.slice(1)
const many = (n: number) => `${inWords(n)} ${n === 1 ? "memory" : "memories"}`

/** As much of a place as says where it is for somebody who knows the other one. */
export function placeFrom(place: string[], other: string[]) {
  const first = place.findIndex((name, i) => name !== other[i])
  return first < 0 ? place.slice(-1) : place.slice(first)
}

/** What a memory is also about now, or not any more. */
function about(old: string[], now: string[]) {
  const [more, less] = [now.filter((one) => !old.includes(one)), old.filter((one) => !now.includes(one))]
  if (more.length) return `Also about ${more.join(", ")}`
  return less.length ? `No longer about ${less.join(", ")}` : ""
}

/** "Was in Writing", under the title that it has now. */
export function wasOf(from: Names, now: Names): Pick<Row, "line" | "place" | "of"> {
  const isCalled = from.title && from.title !== now.title
  const isElsewhere = from.place.join("\n") !== now.place.join("\n")
  const called = isCalled ? `Was called “${unmarked(from.title)}”` : ""
  if (!isElsewhere) return { line: called || about(from.about, now.about), place: [] }
  return {
    line: called ? `${called}, in` : "Was in",
    place: placeFrom(from.place, now.place),
    of: from.place[0],
  }
}

/** The one change, if that is all there is: one memory, and nothing went along with it. */
export function oneOf({ groups }: Plan) {
  const [group, ...others] = groups
  const isOne = group && !others.length && !group.also.length && !group.from
  return isOne && group.before.length < 2 && group.after.length < 2 ? group : null
}

/** What saving one new memory did, said as a plan is. */
export function savedPlan({ id, title, place }: Named, text: string, agent: string | null, at: number): Plan {
  const after = [{ id, title, place, text, about: [] }]
  return {
    ...{ id, agent: agent ?? "", at, why: null, state: "applied", mark: "", counts: { before: 0, after: 1 } },
    groups: [{ n: 0, kind: "add", before: [], after, ...ALONE }],
  }
}

/** What of it can be taken back. What was changed since stays. */
export const undoable = ({ state, groups }: Plan) =>
  state === "applied" ? groups.filter(({ undone, outdated }) => !undone && !outdated) : []

/** What the only one on a card is known by. */
export const ONE = "one"

/** The only memory that changed, as the change left it. */
export function leafOfOne({ kind, before: [was], after: [is] }: Group): Leaf {
  const below = was && is ? wasOf(was, is) : null
  const leaf = leafOf(
    noteOf(is ?? was, ONE),
    below?.line ? { text: below.line, place: below.place, section: below.of } : null,
  )
  const gone = kind === "forget"
  return {
    ...leaf,
    gone,
    // Its sentence says nothing new.
    ...((gone || kind === "move") && { text: null }),
    old: was && is && was.text !== is.text ? unmarked(was.text) : null,
  }
}

const DONE: Partial<Record<Group["kind"], string>> = { forget: "removed", add: "saved" }

/** "Claude changed 5 memories", or what it did with the only one. */
export function headOf(plan: Plan, agent: string) {
  const one = oneOf(plan)
  const did = (one && (isMoved(one) ? "moved" : DONE[one.kind])) || "changed"
  return `${agent} ${did} ${memories(plan.counts.before || plan.counts.after)}`
}

/** "58 became 32", if the number is another one. */
export function becameOf({ counts: { before, after } }: Plan) {
  const isOther = before !== after && before > 0 && after > 0
  return isOther ? `${before.toLocaleString("en")} became ${after.toLocaleString("en")}` : ""
}

/** The rows of a change. What was undone alone says so. */
export const rowsOfPlan = ({ state, groups }: Plan) =>
  groups.flatMap((group) => {
    const rows = rowsOf([group])
    if (state === "undone" || !group.undone) return rows
    return rows.map((row) => ({ ...row, ...UNDONE }))
  })
const UNDONE: Partial<Row> = { isUndone: true, isGone: false, line: "Undone", place: [], old: [], now: [] }

/** A row for each thing that changed, also for what went along without being asked for. */
export function rowsOf(groups: Group[]): Row[] {
  return groups.flatMap((group) => {
    const { n, also } = group
    const row = { key: String(n), n, place: [], isGone: false, ...rowOf(group) }
    return [
      // Words that stayed are there once.
      { ...row, ...(String(row.old) === String(row.now) && { old: [] }), isOpen: isIntoMustKnow(group) },
      ...also.map((one) => ({
        key: `${n} ${one.id}`,
        n,
        section: one.place[0],
        title: unmarked(one.title),
        isGone: one.goes,
        line: one.goes
          ? "Removed"
          : one.about.length
            ? `Now about ${one.about.join(", ")}`
            : "Changed with it",
        place: [],
        old: one.goes ? [unmarked(one.text)] : [],
        now: one.goes ? [] : [unmarked(one.text)],
        isOpen: false,
      })),
    ]
  })
}

const isIntoMustKnow = ({ before, after, to }: Group) => {
  const places = [...after.map(({ place }) => place), ...(to ? [to] : [])]
  return places.some(isInMustKnow) && !(before.length === 1 && isSameThere(before[0], after[0]))
}
const isSameThere = (old: Group["before"][0], next?: Group["after"][0]) =>
  isInMustKnow(old.place) && old.text === next?.text

function rowOf(group: Group): Pick<Row, "section" | "title" | "line" | "old" | "now"> & Partial<Row> {
  const { kind, before, after, from, to } = group
  const [was] = before
  const [is] = after
  const words = {
    old: before.map(({ text }) => unmarked(text)),
    now: after.map(({ text }) => unmarked(text)),
  }
  if (from && to) {
    const isRenamed = from.at(-1) !== to.at(-1)
    return {
      ...words,
      section: to[0],
      title: from.at(-1)!,
      ...(isRenamed
        ? { line: `Now called ${to.at(-1)}` }
        : { line: "Now under", place: placeFrom(to.slice(0, -1), from.slice(0, -1)) }),
    }
  }
  const title = unmarked((is ?? was).title)
  const row = { ...words, section: (is ?? was).place[0], title }
  if (kind === "forget") return { ...row, line: "Removed", isGone: true }
  if (kind === "add") return { ...row, line: "New" }
  if (kind === "merge")
    return { ...row, line: `${capital(many(after.length))} instead of ${inWords(before.length)}` }
  if (kind === "split")
    return {
      ...row,
      title: unmarked(was.title),
      line: `${capital(many(after.length))} instead of ${inWords(before.length)}`,
    }
  if (kind === "reword") return { ...row, line: "Clearer words" }
  if (isMoved(group)) return { ...row, line: "Now under", place: placeFrom(is.place, was.place) }
  if (was.title !== is.title) return { ...row, title: unmarked(was.title), line: `Now called ${title}` }
  return { ...row, line: about(was.about, is.about) || "Changed" }
}

export const memories = (n: number) => (n === 1 ? "a memory" : count(n, "memory", "memories"))
