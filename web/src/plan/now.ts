// What a plan does as things are now. The window, the card in a chat and the small window all ask here, so what they
// count, what they list and what a yes does are always the same.

import type { AskedPlan, Group, Plan } from "../api/types"
import type { Kind } from "../map/look"
import { isOwnTitle, unmarked } from "../words"
import { goesWith, isUnder, lookOf, type Names } from "./plan"
import { woven, type Piece } from "./words"

/** How many memories there are before and after, and what happens to how many. */
export type Counts = Record<"before" | "after" | Kind, number>

export type Now = {
  /** What it is about: in the words of the agent, if it gave any. */
  title: string
  /** All of them. That of a topic counts all that would go with it now. */
  groups: Group[]
  /** Those that can be done. */
  can: ReadonlySet<number>
  /** Those that a yes does, or that were done or taken back. */
  chosen: Group[]
  /** How many the person turned off. */
  left: number
  counts: Counts
  /** A card has room for all of it: each group, and each new sentence from its beginning to its end. */
  isSmall: boolean
}

const NONE: ReadonlySet<number> = new Set()

/** `out`: what the person turned off. */
export function nowOf(plan: Plan & Partial<AskedPlan>, out = NONE): Now {
  const { state, why, rest = [] } = plan
  const waits = state === "waiting"
  const can = possible(plan.groups)
  const isOn = ({ n, outdated }: Group) => {
    if (waits) return can.has(n) && !out.has(n)
    return state === "undone" ? !outdated : state !== "outdated"
  }
  const groups = waits ? counted(plan.groups, isOn, can, rest) : plan.groups
  const chosen = groups.filter(isOn)
  const all = waits ? groups.filter(({ n }) => can.has(n)) : groups
  return {
    ...{ groups, can, chosen },
    title: why ?? titleOf(all),
    left: waits ? all.length - chosen.length : 0,
    counts: countsOf(chosen),
    isSmall: isSmall(chosen),
  }
}

/** What is left out, and what stands still of groups that are outdated, goes along with the topic that it is in. */
function counted(
  groups: Group[],
  isOn: (group: Group) => boolean,
  can: ReadonlySet<number>,
  rest: string[][],
) {
  const more = new Map<number, number>()
  const topics = groups.filter((one) => one.from && isOn(one))
  const add = (place: string[], count: number) => {
    const over = topics.filter(({ from }) => isUnder(place, from!))
    if (!over.length) return
    const nearest = over.reduce((a, b) => (b.from!.length > a.from!.length ? b : a))
    more.set(nearest.n, (more.get(nearest.n) ?? 0) + count)
  }
  const going = new Set(
    groups
      .filter(isOn)
      .flatMap(goesWith)
      .map(({ id }) => id),
  )
  for (const group of groups) {
    if (isOn(group) || !can.has(group.n)) continue
    const stays = goesWith(group).filter(({ id }) => !going.has(id))
    for (const { place } of [...group.before, ...stays]) add(place, 1)
    if (group.from) add(group.from, group.count!)
  }
  for (const place of rest) add(place, 1)
  return groups.map((one) => (more.has(one.n) ? { ...one, count: one.count! + more.get(one.n)! } : one))
}

function countsOf(chosen: Group[]) {
  const counts: Counts = {
    ...{ before: 0, after: 0, merge: 0, reword: 0, move: 0 },
    ...{ topic: 0, about: 0, split: 0, forget: 0, add: 0 },
  }
  for (const group of chosen) {
    const moved = group.from ? group.count! : 0
    const [before, after] = [group.before.length + moved, group.after.length + moved]
    counts.before += before
    counts.after += after
    // A topic with another name counts as what moves with it.
    counts[group.from ? "move" : lookOf(group)] += group.kind === "add" ? after : before
  }
  // Each memory counts once, whatever happens to it.
  const known = new Set(chosen.flatMap(({ before }) => before.map(({ id }) => id)))
  const isCounted = (place: string[]) => chosen.some(({ from }) => from && isUnder(place, from))
  for (const { id, place, goes } of chosen.flatMap(({ also }) => also)) {
    if (known.has(id) || (!goes && isCounted(place))) continue
    known.add(id)
    counts.before++
    counts[goes ? "forget" : "after"]++
  }
  return counts
}

const DID = [
  ["merge", "merged"],
  ["reword", "reworded"],
  ["move", "moved"],
  ["topic", "renamed"],
  ["about", "with other topics"],
  ["split", "split"],
  ["forget", "go"],
  ["add", "new"],
] as const

/** What it does, in a few words: "12 memories become 7", and then only what is not zero, such as "3 merged". */
export function sumOf({ counts, chosen }: Now): { kind: Kind | null; text: string }[] {
  const { before, after } = counts
  const did = DID.flatMap(([kind, said]) => {
    const n = counts[kind]
    return n ? [{ kind, n, said: n === 1 && kind === "forget" ? "goes" : said }] : []
  })
  if (!did.length) return [{ kind: null, text: chosen.length ? "Only names change" : "Nothing changes" }]
  const all = did.map(({ kind, n, said }) => ({ kind, text: `${n.toLocaleString("en")} ${said}` }))
  const memories = (n: number) => (n === 1 ? "memory" : "memories")
  if (before !== after && before && after) {
    const become = before === 1 ? "becomes" : "become"
    const text = `${before.toLocaleString("en")} ${memories(before)} ${become} ${after.toLocaleString("en")}`
    return [{ kind: null, text }, ...all]
  }
  // The same number, or none of them, says nothing. So the first part says what it is about.
  const [{ kind, n, said }] = did
  const words = kind === "add" ? [said, memories(n)] : [memories(n), said]
  return [{ kind, text: [n.toLocaleString("en"), ...words].join(" ") }, ...all.slice(1)]
}

function titleOf([first, ...others]: Group[]) {
  if (!first) return "All of this was erased"
  return others.length ? `${nameOf(first)} and ${others.length.toLocaleString("en")} more` : nameOf(first)
}

/** What one group is about. */
export const nameOf = ({ before, after, to = [] }: Group) =>
  unmarked((after[0] ?? before[0])?.title ?? to.at(-1)!)

/** What became of a plan that was taken back. */
export const undoneOf = ({ groups }: Plan) =>
  groups.some(({ outdated }) => outdated)
    ? "Undone, except for what was changed since."
    : "Undone. Everything is as it was before."

/** So many changes have room on a card, with so many letters in all sentences, and so many that change with each. */
const MOST = { groups: 4, letters: 320, also: 3 }

function isSmall(chosen: Group[]) {
  if (chosen.length > MOST.groups || chosen.some(({ also }) => also.length > MOST.also)) return false
  const said = chosen.flatMap((group) => group.after.map((_, i) => sentenceOf(group, i)))
  const letters = said.flatMap((one) => (one ? [one.old ?? "", ...one.pieces.map(([text]) => text)] : []))
  return letters.join("").length <= MOST.letters
}

/**
 * What a card says of a new memory below its title: all of its sentence, and the old one too where only the sentence
 * is another one. `null` if the title says it all.
 */
export function sentenceOf({ kind, before, after }: Group, i: number) {
  const next = after[i]
  const old = kind === "reword" && before[0].title === next.title ? unmarked(before[0].text) : null
  const text = unmarked(next.text)
  if (kind === "move" || (isOwnTitle({ ...next, text }) && !old)) return null
  const pieces = kind === "reword" ? woven(unmarked(before[0].text), text) : null
  return { old: pieces ? null : old, pieces: pieces ?? [[text, null] as Piece] }
}

// Which can be done, and which only together

/** A group, and all that `next` leads to from there. */
function following(n: number, next: (n: number) => number[]) {
  const all = new Set([n])
  for (const one of all) next(one).forEach((other) => all.add(other))
  return [...all]
}
/** What only goes with this one, such as a move into a topic that gets its name here. */
export const leaning = (groups: Group[], n: number) =>
  following(n, (n) => groups.filter((one) => one.with.includes(n)).map((one) => one.n))
/** What this one only goes with. */
export const needed = (groups: Group[], n: number) =>
  following(n, (n) => groups.find((one) => one.n === n)?.with ?? [])

/** Those that can be done: one that is outdated takes along what goes only with it. */
function possible(groups: Group[]) {
  const old = new Set(groups.flatMap(({ n, outdated }) => (outdated ? leaning(groups, n) : [])))
  return new Set(groups.flatMap(({ n }) => (old.has(n) ? [] : [n])))
}

// In which order

export const isApproved = ({ before }: Group) => before.some(({ state }) => state === "approved")

/** New names of topics say where everything is, and then comes what the person has to look at most. */
export function inOrder(groups: Group[]) {
  const ORDER: Group["kind"][] = ["topic", "forget", "reword", "merge", "split", "add"]
  const rank = (group: Group) => (group.kind === "topic" ? 0 : isApproved(group) ? 1 : 2)
  const order = (a: Group, b: Group) =>
    rank(a) - rank(b) || ORDER.indexOf(a.kind) - ORDER.indexOf(b.kind) || a.n - b.n
  return {
    first: groups.filter(({ kind }) => kind !== "move").sort(order),
    moves: groups.filter(({ kind }) => kind === "move").sort(order),
  }
}

/** What a memory is also about, where that is something else than before. */
export function aboutSaid({ kind, before, after }: Group, { calls }: Pick<Names, "calls">) {
  const same = (name: string) => name.trim().toLowerCase()
  const [had, has] = [before, after].map((some) => some.flatMap(({ about }) => about.map(calls)))
  const missing = (from: string[], all: string[]) => {
    const known = new Set(all.map(same))
    return [...new Set(from)].filter((name) => !known.has(same(name)))
  }
  const [more, less] = [missing(has, had), missing(had, has)]
  // What several have in common is not lost by only one of them having it.
  const isOne = kind === "move" || kind === "reword"
  const said = [
    more.length && `also about ${more.join(", ")}`,
    isOne && less.length && `no longer about ${less.join(", ")}`,
  ].filter((part) => typeof part === "string")
  const text = said.join(", ")
  return text ? text[0].toUpperCase() + text.slice(1) : null
}
