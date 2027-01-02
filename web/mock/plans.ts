import { now } from "./clock.ts"
import { idOf, type StoredNote } from "./memory.ts"
import type { Checkpoint, Group, Note, Plan, Seen, WayBack } from "../src/api/types.ts"

const DAY = 86_400_000

type After = { text?: string; title?: string; place?: string; about?: string[] }
/** What an agent changes. */
export type Asked = {
  why?: string
  topics?: { from: string; to: string }[]
  changes?: { from?: string[]; to?: After[] }[]
}

type Saved = Checkpoint & { notes: StoredNote[] }

const topicId = (place: string[]) => place.join("/").toLowerCase()
const placeOf = (way: string) => way.split("/").map((name) => name.trim())
const isUnder = (place: string[], topic: string[]) => `${topicId(place)}/`.startsWith(`${topicId(topic)}/`)

const seen = ({ id, title, place, text, confirmed, accepted, about }: Note): Seen => {
  const state = confirmed ? "approved" : accepted ? "shown" : "waiting"
  return { id, title, place, text, state, about }
}

/** The memory as it stands: what the plans read, and what they change. */
type Ground = { live: () => Note[]; stored: StoredNote[] }

/** What agents changed, and how the map was before each larger change. */
export class Plans {
  private plans: Plan[] = []
  private saved: Saved[] = []
  /** What a plan found when it was done, and what it left, to undo it. */
  private found = new Map<string, { before: StoredNote[]; after: StoredNote[] }>()

  constructor(private ground: Ground) {}

  one(id: string) {
    const plan = this.plans.find((one) => one.id === id)
    return plan && this.now(plan)
  }

  /** One of these changes is done at once, and one undo takes it back. */
  make({ why, topics = [], changes = [] }: Asked, agent = "claude"): Plan {
    const live = this.ground.live()
    const id = idOf(`plan ${this.plans.length} ${why}`)
    const moved = topics.map(({ from, to }, i): Group => {
      return {
        ...{ n: i + 1, kind: "topic", before: [], after: [], ...ALONE },
        ...{ from: placeOf(from), to: placeOf(to) },
      }
    })
    const others = changes.map(({ from = [], to = [] }, i): Group => {
      const before = from.map((id) => seen(live.find((note) => note.id === id)!))
      const after = to.map((one) => {
        const [first] = before
        const own = one.place ? placeOf(one.place) : first.place
        const text = one.text ?? first.text
        const about = one.about ?? first?.about ?? []
        const isNew = before.length !== 1 || to.length !== 1 || one.text !== undefined
        return {
          id: isNew ? idOf(`${id} ${text}`) : first.id,
          title: one.title ?? first?.title ?? text,
          place: own,
          text,
          about,
        }
      })
      const n = moved.length + i + 1
      return { n, kind: kindOf(before, to), before, after, ...ALONE }
    })
    const named = new Set(others.flatMap(({ before }) => before.map(({ id }) => id)))
    const rest = live.filter(({ id }) => !named.has(id))
    const groups = [...moved, ...others].map((one): Group => {
      if (one.from) {
        const also = rest
          .filter((note) => isNamed(note, one))
          .map((note) => ({ ...seen(note), about: renamed(note.about, one.from!, one.to!), goes: false }))
        return { ...one, count: rest.filter(({ place }) => isUnder(place, one.from!)).length, also }
      }
      const behind = one.kind === "move" ? [] : this.behind(one)
      const also = rest.filter(({ id }) => behind.includes(id)).map((note) => ({ ...seen(note), goes: true }))
      return { ...one, also }
    })
    for (const [i, one] of [...groups.entries()].reverse()) {
      const near = groups.slice(i + 1).filter((later) => needs(later, one))
      one.with = [...new Set(near.flatMap(({ n, with: more }) => [n, ...more]))].sort((a, b) => a - b)
    }
    const plan: Plan = {
      ...{ id, agent, at: now(), why: why ?? null },
      ...{ state: "applied", mark: "", counts: countsOf(groups), groups },
    }
    this.plans.unshift(plan)
    this.apply(plan)
    return this.now(plan)
  }

  private apply({ id, why, agent, groups }: Plan) {
    const before = structuredClone(this.ground.stored)
    if (isSeveral(groups)) this.save(why ? `Before “${why}”` : "Before a change")
    const { stored } = this.ground
    const places = new Map(this.ground.live().map(({ id, place }) => [id, place]))
    for (const { from, to } of groups)
      for (const note of stored) {
        const place = note.place ?? places.get(note.id)
        if (!from || !to) continue
        if (place && isUnder(place, from)) note.place = [...to, ...place.slice(from.length)]
        note.about = renamed(note.about, from, to)
      }
    for (const { kind, before, after } of groups) {
      if (kind === "topic") continue
      const old = before.map(({ id }) => stored.find((note) => note.id === id)!)
      if (kind === "move") {
        const { title, place, about } = after[0]
        Object.assign(old[0], { title, place, about, changed: String(now()) })
        continue
      }
      after.forEach((one) => {
        const like = old[0] ?? stored[0]
        const replaces = old.slice(0, 1).map(({ id }) => id)
        const made = { made: now(), agent, replaces }
        stored.push({ ...like, ...one, ...made, confirmed: true, hidden: false, quote: null, source: null })
      })
      const gone = after.length && kind !== "split" ? old.slice(1) : old
      // With each goes what it had replaced, or that would count again.
      for (const one of gone) {
        one.hidden = true
        gone.push(...stored.filter(({ id }) => one.replaces.includes(id)))
      }
    }
    this.found.set(id, { before, after: structuredClone(stored) })
  }

  /** What would be taken back of a plan that was done, and what was changed since and stays. */
  private left(id: string, groups: Group[]) {
    const [before, after, now] = [...Object.values(this.found.get(id)!), this.ground.stored].map(
      (notes) => new Map(notes.map((note) => [note.id, note])),
    )
    const isSame = (id: string) => JSON.stringify(now.get(id)) === JSON.stringify(after.get(id))
    const all = groups.map((group) => {
      const ids = [...group.before, ...group.after].map(({ id }) => id)
      return { group: { ...group, outdated: !group.undone && !ids.every(isSame) }, ids }
    })
    return { before, after, now, isSame, groups: all }
  }

  /** Takes back all that is left, or these groups and what needs them. What was changed since stays. */
  undo(id: string, wanted?: number[]) {
    const { before, after, now, isSame, groups } = this.left(id, this.one(id)!.groups)
    const named = groups
      .filter(({ group }) => wanted?.includes(group.n))
      .flatMap(({ group: one }) => [one.n, ...one.with])
    const isMeant = ({ n, undone }: Group) => !undone && (!wanted || named.includes(n))
    const stays = new Set(groups.flatMap(({ group, ids }) => (!isMeant(group) || group.outdated ? ids : [])))
    const topics = groups.flatMap(({ group }) => (isMeant(group) && group.to ? [group.to] : []))
    if (isSeveral(groups.flatMap(({ group }) => (isMeant(group) && !group.outdated ? [group] : []))))
      this.save("Before an undo")
    const mine = new Set(
      groups.flatMap(({ group, ids }) => (isMeant(group) ? [...ids, ...this.behind(group)] : [])),
    )
    const isMine = ({ id, place }: StoredNote) =>
      !wanted || mine.has(id) || (place && topics.some((topic) => isUnder(place, topic)))
    this.ground.stored = [...now.values()].flatMap((note) => {
      if (stays.has(note.id) || !after.has(note.id) || !isSame(note.id) || !isMine(note)) return [note]
      return before.get(note.id) ?? []
    })
    const all = groups.map(({ group }) => ({
      ...group,
      undone: group.undone || (isMeant(group) && !group.outdated),
    }))
    const isOver = all.every(({ undone, outdated }) => undone || outdated)
    const plan = this.plans.find((one) => one.id === id)!
    Object.assign(plan, { state: isOver ? "undone" : "applied", groups: all })
  }

  /** What was changed since is outdated. */
  private now(plan: Plan): Plan {
    const { id, state } = plan
    if (state === "undone") return plan
    const groups = this.left(id, plan.groups).groups.map(({ group }) => group)
    return { ...plan, groups, mark: markOf([id, groups]) }
  }

  /** What these had replaced. Of that an approved one can still stand, until something approved takes its place. */
  private behind({ before }: Group) {
    const oldOf = (id: string) => this.ground.stored.find((note) => note.id === id)?.replaces ?? []
    const line = before.flatMap(({ id }) => oldOf(id))
    for (const id of line) line.push(...oldOf(id).filter((old) => !line.includes(old)))
    return line
  }

  // Checkpoints

  get checkpoints(): Checkpoint[] {
    return this.saved.map(({ notes: _, ...one }) => one)
  }

  private save(why: string, at = now(), notes = structuredClone(this.ground.stored)) {
    const id = idOf(`checkpoint ${this.saved.length} ${at}`)
    const gone = new Set(notes.flatMap(({ replaces }) => replaces))
    const memories = notes.filter((note) => !note.hidden && !gone.has(note.id)).length
    this.saved.unshift({ id, at, why, memories, notes })
    return id
  }

  /** Two from before this window was opened. */
  addOld() {
    for (const [why, days] of [
      ["The shop has one place for shipping", 41],
      ["Watch app goes into Tidemark", 12],
    ] as const) {
      const at = now() - days * DAY
      const notes = structuredClone(this.ground.stored.filter(({ made }) => made < at))
      for (const note of notes) {
        if (note.place?.[2] === "Watch app") note.place = ["Projects", "Watch app"]
        if (days > 40 && note.place?.[2] === "Shipping") note.place = ["Projects", "Fernleaf shop"]
      }
      this.save(`Before “${why}”`, at, notes)
    }
  }

  wayBack(id: string): WayBack | undefined {
    const then = this.saved.find((one) => one.id === id)
    if (!then) return
    const live = this.ground.live()
    const gone = new Set(then.notes.flatMap(({ replaces }) => replaces))
    const places = new Map(live.map((note) => [note.id, note]))
    const was = then.notes
      .filter((note) => !note.hidden && !gone.has(note.id))
      .map((note): Note => {
        const now = places.get(note.id)
        const title = note.title ?? now?.title ?? note.text
        return { ...(note as unknown as Note), title, place: note.place ?? now?.place ?? ["Unsorted"] }
      })
    const found: WayBack = { back: [], change: [], goes: [], since: [], stays: [], mark: "" }
    const known = new Set(was.map(({ id }) => id))
    for (const note of was) {
      const now = places.get(note.id)
      const newer = live.filter(({ replaces }) => replaces.some((old) => old.id === note.id))
      for (const { id } of newer) known.add(id)
      const isOwn = newer.some(({ agent }) => agent === null)
      found[isOwn ? "stays" : "goes"].push(...newer.map(seen))
      if (isOwn) continue
      if (!now) found.back.push(seen(note))
      else if (differs(seen(now), seen(note))) found.change.push({ now: seen(now), then: seen(note) })
    }
    found.since = live.filter(({ id }) => !known.has(id)).map(seen)
    found.mark = markOf(found)
    return found
  }

  goBack(id: string, without: string[]) {
    const { goes, since, stays } = this.wayBack(id)!
    const { notes } = this.saved.find((one) => one.id === id)!
    const before = this.save("Before going back")
    const kept = new Set([...since.filter((one) => !without.includes(one.id)), ...stays].map(({ id }) => id))
    const gone = new Set([...without, ...goes.map(({ id }) => id)])
    const had = new Set(notes.map((note) => note.id))
    this.ground.stored = [
      ...structuredClone(notes),
      ...this.ground.stored
        .filter((note) => !had.has(note.id))
        .map((note) => ({ ...note, hidden: kept.has(note.id) ? false : gone.has(note.id) || note.hidden })),
    ]
    return before
  }
}

const ALONE = { also: [], with: [], undone: false, outdated: false }

/** One change has its own way back. The map is kept before several. */
const isSeveral = (groups: Group[]) =>
  groups.length > 1 ||
  groups.some(({ count = 0, also }) => count + also.filter(({ goes }) => !goes).length > 1)

/** Whether it changed the same memories after that one, or is in the topic that got its name with that one. */
function needs({ before, after }: Group, one: Group) {
  const ids = [...one.before, ...one.after, ...one.also].map(({ id }) => id)
  return (
    [...before, ...after].some(({ id }) => ids.includes(id)) ||
    (one.kind === "topic" &&
      (before.some(({ place }) => isUnder(place, one.from!)) ||
        after.some(({ place }) => isUnder(place, one.to!))))
  )
}

/** Another one as soon as anything in it is something else. */
const markOf = (what: unknown) => idOf(JSON.stringify(what)).slice(0, 12)
const differs = (a: Seen, b: Seen) =>
  a.title !== b.title || topicId(a.place) !== topicId(b.place) || String(a.about) !== String(b.about)

const isName = (a: string, b: string) => a.toLowerCase() === b.toLowerCase()
/** What is about a topic names it as it is called then. */
const renamed = (about: string[], from: string[], to: string[]) =>
  about.map((name) => (isName(name, from.at(-1)!) ? to.at(-1)! : name))
/** Whether a memory from elsewhere gets another name in what it is about. */
const isNamed = ({ about, place }: Note, { from, to }: Group) =>
  !isUnder(place, from!) && String(renamed(about, from!, to!)) !== String(about)

function kindOf(before: Seen[], to: After[]): Group["kind"] {
  if (!before.length) return "add"
  if (!to.length) return "forget"
  if (before.length > 1) return "merge"
  if (to.length > 1) return "split"
  return to[0].text === undefined ? "move" : "reword"
}

function countsOf(groups: Group[]): Plan["counts"] {
  const also = groups.flatMap(({ also }) => also)
  const sum = (of: (group: Group) => number) => groups.reduce((sum, group) => sum + of(group), also.length)
  return {
    before: sum(({ before, count = 0 }) => before.length + count),
    after: sum(({ after, count = 0 }) => after.length + count) - also.filter(({ goes }) => goes).length,
  }
}
