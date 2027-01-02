// What changed, in the words of every day. The cards in a chat, the small window and the page beside the map all ask here.

import type { Group, Named, Note, Plan } from "../api/types"
import { leafOf, plain, type Leaf } from "../branch/branch-of"
import { topicId } from "../map/tree"
import { isInMustKnow, MUST_KNOW } from "../panel/place"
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
  /** How many memories it stands for. */
  many: number
  /** What was there before, and what is there now. */
  old: Words[]
  now: Words[]
  /** What comes with every answer is not overlooked. */
  isOpen: boolean
}

/** A sentence, and what it is called and where it is if that is another one than on the other side. */
export type Words = { text?: string; title?: string; place?: string[] }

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
  const old = was && is && was.text !== is.text ? unmarked(was.text) : null
  // The old sentence says enough, unless it was somewhere else too.
  const below = was && is ? wasOf(old ? { ...is, place: was.place } : was, is) : null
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
    old,
  }
}

const DONE: Partial<Record<Group["kind"], string>> = { forget: "removed", add: "saved" }

/** "Claude changed 5 memories", the new ones too, or what it did with the only one. */
export function headOf(plan: Plan, agent: string) {
  const one = oneOf(plan)
  const [kind, ...others] = new Set(plan.groups.map((group) => group.kind))
  const did = (one ? isMoved(one) && "moved" : null) || (!others.length && DONE[kind]) || "changed"
  return `${agent} ${did} ${memories(sumOf(rowsOf(plan.groups)))}`
}

export const sumOf = (rows: Row[]) => rows.reduce((sum, { many }) => sum + many, 0)

/** "58 became 32", if there are fewer and nothing was added. */
export function becameOf({ counts: { before, after }, groups }: Plan) {
  const isFewer = after > 0 && after < before && !groups.some(({ kind }) => kind === "add")
  return isFewer ? `${before.toLocaleString("en")} became ${after.toLocaleString("en")}` : ""
}

/** What an undo leaves as it is, or left. */
export function staysOf(plan: Plan) {
  if (!plan.groups.some(({ outdated, undone }) => outdated && !undone)) return null
  if (undoable(plan).length) return "Some of it was changed since, and that stays."
  const isPart = plan.groups.some(({ undone }) => undone)
  return isPart ? "What was changed since stays." : "It was changed since, and that stays."
}

/** The rows of a change. What comes with every answer from now on is first, and each says if it is not so any more. */
export const rowsOfPlan = ({ state, groups }: Plan): Row[] =>
  groups
    .flatMap((group) => {
      const isUndone = group.undone || (state === "undone" && !group.outdated)
      return rowsOf([group]).map((row) => ({ ...row, ...(isUndone ? UNDONE : group.outdated && STAYS) }))
    })
    .sort((a, b) => Number(b.isOpen) - Number(a.isOpen))
const STAYS = { line: "Changed since, stays", place: [], isGone: false }
const UNDONE = {
  isUndone: true as const,
  isGone: false,
  line: "Undone",
  place: [],
  old: [],
  now: [],
  isOpen: false,
}

/** A row for each thing that changed, also for what went along without being asked for. */
export function rowsOf(groups: Group[]): Row[] {
  return groups.flatMap((group) => {
    const { n, before, after, count = 0, also } = group
    const isOpen = isIntoMustKnow(group)
    const isNews = isOpen && !before.some(({ place }) => isInMustKnow(place))
    return [
      {
        ...{ key: String(n), n, many: (before.length || after.length) + count },
        ...{ place: [], isGone: false, isOpen, ...rowOf(group), ...wordsOf(group) },
        ...(isNews && { line: before.length ? "Now in" : "New in", place: MUST_KNOW.slice(1) }),
      },
      ...also.map((one) => ({
        key: `${n} ${one.id}`,
        n,
        many: 1,
        section: one.place[0],
        title: unmarked(one.title),
        isGone: one.goes,
        line: one.goes
          ? "Removed"
          : one.about.length
            ? `Now about ${one.about.join(", ")}`
            : "Changed with it",
        place: [],
        old: one.goes ? [{ text: unmarked(one.text) }] : [],
        now: one.goes ? [] : [{ text: unmarked(one.text) }],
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

const isSamePlace = (a: string[], b: string[]) => topicId(a) === topicId(b)

/** What stands in an opened row. Of one memory only what its line does not say already. */
function wordsOf({ before, after, from, to }: Group): Pick<Row, "old" | "now"> {
  if (from && to) {
    const isBoth = from.at(-1) !== to.at(-1) && !isSamePlace(from.slice(0, -1), to.slice(0, -1))
    return isBoth ? { old: [{ place: from }], now: [{ place: to }] } : { old: [], now: [] }
  }
  if (before.length === 1 && after.length === 1) {
    const [was, is] = [before[0], after[0]]
    const [isRenamed, isReworded] = [was.title !== is.title, was.text !== is.text]
    const isMore = (isRenamed || isReworded) && !isSamePlace(was.place, is.place)
    const old = {
      ...(isMore && { place: was.place, ...(isRenamed && { title: unmarked(was.title) }) }),
      ...(isReworded && { text: unmarked(was.text) }),
    }
    const now = { ...(isMore && { place: is.place }), text: unmarked(is.text) }
    return { old: isMore || isReworded ? [old] : [], now: [now] }
  }
  return {
    old: before.map(({ text }) => ({ text: unmarked(text) })),
    now: after.map(({ title, place, text }) => ({
      ...(after.length > 1 && !plain(text).startsWith(plain(title)) && { title: unmarked(title) }),
      ...(before.length > 0 && !before.some((was) => isSamePlace(was.place, place)) && { place }),
      text: unmarked(text),
    })),
  }
}

function rowOf(group: Group): Pick<Row, "section" | "title" | "line"> & Partial<Row> {
  const { kind, before, after, from, to } = group
  const [was] = before
  const [is] = after
  if (from && to) {
    const isRenamed = from.at(-1) !== to.at(-1)
    return {
      section: to[0],
      title: from.at(-1)!,
      ...(isRenamed
        ? { line: `Now called ${to.at(-1)}` }
        : { line: "Now under", place: placeFrom(to.slice(0, -1), from.slice(0, -1)) }),
    }
  }
  const title = unmarked((is ?? was).title)
  const row = { section: (is ?? was).place[0], title }
  const instead = `${capital(many(after.length))} instead of ${inWords(before.length)}`
  if (kind === "forget") return { ...row, line: "Removed", isGone: true }
  if (kind === "add") return { ...row, line: "New in", place: is.place.slice(-1) }
  if (kind === "merge") return { ...row, line: instead }
  if (kind === "split") return { ...row, title: unmarked(was.title), line: instead }
  if (kind === "reword")
    return { ...row, line: was.title === is.title ? "Changed" : `Was called “${unmarked(was.title)}”` }
  if (isMoved(group)) return { ...row, line: "Now under", place: placeFrom(is.place, was.place) }
  if (was.title !== is.title) return { ...row, title: unmarked(was.title), line: `Now called ${title}` }
  return { ...row, line: about(was.about, is.about) || "Changed" }
}

export const memories = (n: number) => (n === 1 ? "a memory" : count(n, "memory", "memories"))
