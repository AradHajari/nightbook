import type { Group, Note, Plan, Seen } from "../api/types"
import type { Look } from "../map/look"
import { topicId, treeOf, type Ground, type Tree } from "../map/tree"
import { unmarked } from "../words"

export type Changes = NonNullable<Look["changes"]>

const DID = [
  ["merge", "merged", "merged"],
  ["reword", "reworded", "reworded"],
  ["move", "moved", "moved"],
  ["topic", "renamed", "renamed"],
  ["split", "split", "split"],
  ["forget", "forgotten", "go"],
  ["add", "added", "new"],
] as const

export const isMoved = ({ before: [old], after: [next] }: Group) => topicId(old.place) !== topicId(next.place)

/** As what it is shown. A memory that only has another name does not move. */
export const lookOf = (group: Group) => (group.kind === "move" && !isMoved(group) ? "topic" : group.kind)

/** What a plan does, in a few words: "12 memories become 7", and then only what is not zero, such as "3 merged". */
export function sumOf(counts: Plan["counts"]): { kind: Group["kind"] | null; text: string }[] {
  const { before, after } = counts
  const did = DID.flatMap(([kind, name, said]) => {
    const n = counts[name]
    return n ? [{ kind, n, said: n === 1 && kind === "forget" ? "goes" : said }] : []
  })
  if (!did.length) return [{ kind: null, text: "Only names change" }]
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

/** What it is about: in the words of the agent, if it gave any. */
export function titleOf({ why, groups: [first, ...others] }: Pick<Plan, "why" | "groups">) {
  if (why !== null) return why
  if (!first) return "All of this was erased"
  return others.length ? `${nameOf(first)} and ${others.length.toLocaleString("en")} more` : nameOf(first)
}

/** What one group is about. */
export const nameOf = ({ before, after, to = [] }: Group) =>
  unmarked((after[0] ?? before[0])?.title ?? to.at(-1)!)

/** The counts of a plan with only these groups. */
export function countsWith(groups: Group[], chosen: Group[]): Plan["counts"] {
  const counts = {
    ...{ before: 0, after: 0, merged: 0, reworded: 0, moved: 0 },
    ...{ renamed: 0, split: 0, forgotten: 0, added: 0 },
  }
  const count = (kind: Group["kind"], before: number, after: number) => {
    counts.before += before
    counts.after += after
    const [, name] = DID.find(([one]) => one === kind)!
    counts[name] += kind === "add" ? after : before
  }
  for (const group of chosen)
    if (group.kind === "topic") count("move", group.count!, group.count!)
    else count(lookOf(group), group.before.length, group.after.length)
  // What is left out still goes along with its topic.
  for (const { before } of groups.filter((one) => !chosen.includes(one)))
    for (const { place } of before)
      if (chosen.some(({ from }) => from && isUnder(place, from))) count("move", 1, 1)
  return counts
}

/** What became of a plan that was taken back. */
export const undoneOf = ({ groups }: Plan) =>
  groups.some(({ outdated }) => outdated)
    ? "Undone, except for what was changed since."
    : "Undone. Everything is as it was before."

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
export function possible(groups: Group[]) {
  const old = new Set(groups.flatMap(({ n, outdated }) => (outdated ? leaning(groups, n) : [])))
  return new Set(groups.flatMap(({ n }) => (old.has(n) ? [] : [n])))
}

const isApproved = ({ before }: Group) => before.some(({ state }) => state === "approved")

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

// The map before and after

const isUnder = (place: string[], topic: string[]) => `${topicId(place)}/`.startsWith(`${topicId(topic)}/`)
const isSame = (a: Pick<Seen, "title" | "text" | "place">, b: Pick<Seen, "title" | "text" | "place">) =>
  a.title === b.title && a.text === b.text && topicId(a.place) === topicId(b.place)

/** One that the map does not have: it is gone by now, or not there yet. */
export const noteOf = (one: Omit<Seen, "id" | "state">, id: string, more: Partial<Note> = {}): Note => ({
  ...one,
  placed: true,
  was: null,
  changed: "",
  strength: 0.5,
  project: null,
  quote: null,
  heard: null,
  source: null,
  agent: null,
  computer: "",
  made: 0,
  confirmed: true,
  accepted: false,
  hidden: false,
  used: null,
  replaces: [],
  replacedBy: null,
  conflictsWith: [],
  ...more,
  id,
})

const noteOfSeen = ({ state, ...one }: Seen) =>
  noteOf(one, one.id, { confirmed: state === "approved", accepted: state === "shown" })

/** Gives what is in a topic its other name. */
const renamed = (notes: Note[], from: string[], to: string[]) =>
  notes.map((note) =>
    isUnder(note.place, from) ? { ...note, place: [...to, ...note.place.slice(from.length)] } : note,
  )

/** The memories as they were before a plan that is done. */
function without(notes: Note[], groups: Group[]) {
  const old = new Map(groups.flatMap(({ before }) => before.map((one) => [one.id, one])))
  const made = groups.flatMap(({ kind, after }) => (kind === "move" ? [] : after))
  let rest = notes.filter((note) => !old.has(note.id) && !made.some((one) => isSame(one, note)))
  for (const { from, to } of groups) if (from && to) rest = renamed(rest, to, from)
  return [...rest, ...[...old.values()].map(noteOfSeen)]
}

/** The memories as they are after these groups. */
function withAll(notes: Note[], groups: Group[]) {
  const byId = new Map(notes.map((note) => [note.id, note]))
  const gone = new Set(groups.flatMap(({ before }) => before.map(({ id }) => id)))
  let all = notes.filter(({ id }) => !gone.has(id))
  for (const { from, to } of groups) if (from && to) all = renamed(all, from, to)
  for (const { n, kind, before, after } of groups)
    after.forEach((one, i) => {
      const old = before.flatMap(({ id }) => byId.get(id) ?? [])
      // So its dot stays the same one, or grows out of that of the old one.
      const like = kind === "move" ? old[0] : undefined
      const replaces = like?.replaces ?? old.map(({ id, text, made }) => ({ id, text, made }))
      const made = Math.min(...old.map(({ made }) => made), Date.now())
      all.push(noteOf(one, like?.id ?? newId(n, i), { strength: 0.5, made, ...like, ...one, replaces }))
    })
  return all
}

const newId = (n: number, i: number) => `plan ${n} ${i}`

/** One of two maps, and what is different on the other one. */
export type Side = { tree: Tree; changes: Changes }

/**
 * The topics that a plan touches, as the map was and as it will be with the groups that are chosen. The rest of the memory
 * is not there.
 */
export function sidesOf({ state, groups }: Pick<Plan, "state" | "groups">, notes: Note[]) {
  const places = groups.flatMap((one) => [
    ...[...one.before, ...one.after].map(({ place }) => place),
    ...(one.from && one.to ? [one.from, one.to] : []),
  ])
  const topics = new Map(places.map((place) => [topicId(place.slice(0, 2)), place.slice(0, 2)]))
  const isNear = ({ place }: Note) => [...topics.values()].some((topic) => isUnder(place, topic))
  const before = (state === "applied" ? without(notes, groups) : notes).filter(isNear)
  const ground = groundOf(before, groups)
  const was = { ...treeOf(before), ground: ground([]) }
  return (chosen: Group[]): [Side, Side] => {
    const marks = marksOf(chosen)
    const after = { ...treeOf(withAll(before, chosen)), ground: ground(chosen) }
    return [
      { tree: was, changes: marks[0] },
      { tree: after, changes: marks[1] },
    ]
  }
}

/** Both maps stand on the same ground, whatever is chosen, so only what changes moves. */
function groundOf(before: Note[], groups: Group[]) {
  const had = treeOf(before).byId
  // A topic with a new name stays where it is. One that goes into another one that is there moves.
  const renames = groups.filter(({ to }, i) => {
    const isFirst = () => groups.findIndex((one) => one.to && topicId(one.to) === topicId(to!)) === i
    return to && !had.has(topicId(to)) && isFirst()
  })
  const later = (place: string[], chosen: Group[]) => {
    const topic = renames.find((one) => !chosen.includes(one) && isUnder(place, one.from!))
    return topic ? [...topic.to!, ...place.slice(topic.from!.length)] : place
  }
  // What takes the place of a memory in the same topic stands where that one was.
  const heirs = new Map<string, string>()
  for (const { n, before, after } of groups) {
    const free = [...before]
    after.forEach((one, i) => {
      const at = free.findIndex(({ place }) => topicId(later(place, [])) === topicId(one.place))
      if (at >= 0) heirs.set(newId(n, i), free.splice(at, 1)[0].id)
    })
  }
  const seatOf = (id: string, place: string[], chosen: Group[]) =>
    `${heirs.get(id) ?? id} ${topicId(later(place, chosen))}`

  const all = new Map<string, Note>()
  for (const [notes, chosen] of [
    [before, []],
    [withAll(before, groups), groups],
  ] as const)
    for (const note of notes) {
      const id = seatOf(note.id, note.place, [...chosen])
      if (!all.has(id)) all.set(id, { ...note, id, place: later(note.place, [...chosen]) })
    }
  const tree = treeOf([...all.values()])
  return (chosen: Group[]): Ground => ({
    tree,
    seatOf: (node) =>
      node.kind === "topic" ? topicId(later(node.place, chosen)) : seatOf(node.id, node.note.place, chosen),
  })
}

/** What these groups touch, on both maps. */
export function marksOf(groups: Group[]): [Changes, Changes] {
  const marks = (idsOf: (group: Group) => string[]): Changes =>
    new Map(groups.flatMap((group) => idsOf(group).map((id) => [id, lookOf(group)] as const)))
  const idsBefore = (one: Group) => [
    ...one.before.map(({ id }) => id),
    ...(one.from ? [topicId(one.from)] : []),
  ]
  const idsAfter = (one: Group) => [
    ...(one.kind === "move" ? one.before.map(({ id }) => id) : one.after.map((_, i) => newId(one.n, i))),
    ...(one.to ? [topicId(one.to)] : []),
  ]
  return [marks(idsBefore), marks(idsAfter)]
}
