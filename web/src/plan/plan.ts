import type { Group, Note, Plan, Seen } from "../api/types"
import type { Kind, Look } from "../map/look"
import { topicId, treeOf, type Ground, type Tree } from "../map/tree"

export type Changes = NonNullable<Look["changes"]>

export const isMoved = ({ before: [old], after: [next] }: Group) => topicId(old.place) !== topicId(next.place)

/** As what it is shown: a memory that stays where it is only has another name, or is about something else too. */
export function lookOf(group: Group): Kind {
  const { kind, before, after } = group
  if (kind !== "move" || isMoved(group)) return kind
  return before[0].title === after[0].title ? "about" : "topic"
}

export type Names = { placeOf: (place: string[]) => string[]; calls: (name: string) => string }

/** What the places and the names of topics are once these are done. */
export function namesWith(chosen: Group[]): Names {
  const topics = chosen.filter(({ from }) => from)
  const isName = (a: string, b: string) => a.trim().toLowerCase() === b.trim().toLowerCase()
  return {
    placeOf: (place: string[]) => {
      const topic = topics.find(({ from }) => isUnder(place, from!))
      return topic ? [...topic.to!, ...place.slice(topic.from!.length)] : place
    },
    calls: (name: string) => topics.find(({ from }) => isName(from!.at(-1)!, name))?.to!.at(-1)! ?? name,
  }
}

/** What stops standing with a group, without being one of those that it is about. */
export const goesWith = ({ also }: Group) => also.filter(({ goes }) => goes)

// The map before and after

export const isUnder = (place: string[], topic: string[]) =>
  `${topicId(place)}/`.startsWith(`${topicId(topic)}/`)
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
  const old = new Map(groups.flatMap((one) => [...one.before, ...goesWith(one)].map((was) => [was.id, was])))
  const made = groups.flatMap(({ kind, after }) => (kind === "move" ? [] : after))
  let rest = notes.filter((note) => !old.has(note.id) && !made.some((one) => isSame(one, note)))
  for (const { from, to } of groups) if (from && to) rest = renamed(rest, to, from)
  return [...rest, ...[...old.values()].map(noteOfSeen)]
}

/** The memories as they are after these groups. */
function withAll(notes: Note[], groups: Group[]) {
  const byId = new Map(notes.map((note) => [note.id, note]))
  const gone = new Set(groups.flatMap((one) => [...one.before, ...goesWith(one)].map(({ id }) => id)))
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

/** One of two maps, and what is different on the other one. Or the only one. */
export type Side = { tree: Tree; changes: Changes | null }

/**
 * The topics that a plan touches, as the map was and as it will be with the groups that are chosen. The rest of the memory
 * is not there.
 */
export function sidesOf({ state, groups }: Pick<Plan, "state" | "groups">, notes: Note[]) {
  const places = groups.flatMap((one) => [
    ...[...one.before, ...goesWith(one), ...one.after].map(({ place }) => place),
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
    const isChosen = ({ n }: Group) => chosen.some((one) => one.n === n)
    const topic = renames.find((one) => !isChosen(one) && isUnder(place, one.from!))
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
  const marks = (idsOf: (group: Group) => string[]) =>
    new Map(groups.flatMap((group) => idsOf(group).map((id) => [id, lookOf(group)] as const)))
  const idsBefore = (one: Group) => [
    ...one.before.map(({ id }) => id),
    ...(one.from ? [topicId(one.from)] : []),
  ]
  const idsAfter = (one: Group) => [
    ...(one.kind === "move" ? one.before.map(({ id }) => id) : one.after.map((_, i) => newId(one.n, i))),
    ...(one.to ? [topicId(one.to)] : []),
  ]
  const gone = groups.flatMap(goesWith).map(({ id }) => [id, "forget"] as const)
  return [new Map([...gone, ...marks(idsBefore)]), marks(idsAfter)]
}
