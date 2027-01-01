import { now } from "./clock.ts"
import { idOf, type StoredNote } from "./memory.ts"
import type { Checkpoint, Group, Note, Plan, Seen, WayBack } from "../src/api/types.ts"

const DAY = 86_400_000

type After = { text?: string; title?: string; place?: string; about?: string[] }
/** What an agent asks for. */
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

/** The plans of agents, and how the map was before each larger change. */
export class Plans {
  private plans: Plan[] = []
  private saved: Saved[] = []
  /** What a plan found when it was done, and what it left, to undo it. */
  private found = new Map<string, { before: StoredNote[]; after: StoredNote[] }>()

  private single: { id: string; changes: NonNullable<Asked["changes"]> } | null = null

  constructor(private ground: Ground) {}

  /** The newest first, and those that wait before all others. */
  list() {
    const all = this.plans.map((plan) => this.now(plan))
    return [...all.filter(isWaiting), ...all.filter((plan) => !isWaiting(plan))]
  }

  one(id: string) {
    const plan = this.plans.find((one) => one.id === id)
    return plan && this.now(plan)
  }

  get waiting() {
    return this.list().filter(isWaiting).length
  }

  make({ why, topics = [], changes = [] }: Asked, agent = "claude"): Plan {
    const live = this.ground.live()
    const named = new Set(changes.flatMap(({ from = [] }) => from))
    const moved = topics.map(({ from, to }, i): Group => {
      const count = live.filter(({ id, place }) => !named.has(id) && isUnder(place, placeOf(from))).length
      return {
        ...{ n: i + 1, kind: "topic", before: [], after: [], with: [], outdated: false },
        ...{ from: placeOf(from), to: placeOf(to), count },
      }
    })
    const others = changes.map(({ from = [], to = [] }, i): Group => {
      const before = from.map((id) => seen(live.find((note) => note.id === id)!))
      const after = to.map((one) => {
        const [first] = before
        const own = one.place ? placeOf(one.place) : first.place
        const text = one.text ?? first.text
        return { title: one.title ?? first?.title ?? text, place: own, text, about: one.about ?? [] }
      })
      // What goes into a topic with a new name goes only with that name.
      const needs = moved.filter(({ to }) => after.some(({ place }) => isUnder(place, to!)))
      const n = moved.length + i + 1
      return {
        n,
        kind: kindOf(before, to),
        before,
        after,
        with: needs.map((topic) => topic.n),
        outdated: false,
      }
    })
    const groups = [...moved, ...others]
    const plan: Plan = {
      ...{ id: idOf(`plan ${this.plans.length} ${why}`), agent, at: now(), why: why ?? null },
      ...{ state: "waiting", next: null, counts: countsOf(groups), groups },
    }
    const ids = new Set(groups.flatMap(({ before }) => before.map(({ id }) => id)))
    for (const old of this.plans) {
      const isSame = old.groups.some(({ before }) => before.some(({ id }) => ids.has(id)))
      if (isWaiting(old) && isSame) Object.assign(old, { state: "withdrawn", next: plan.id })
    }
    this.plans.unshift(plan)
    return plan
  }

  /** One change too many of a chat waits with those before it. */
  add(change: NonNullable<Asked["changes"]>[0]) {
    const before = this.single && this.one(this.single.id)
    const changes = [...(before && isWaiting(before) ? this.single!.changes : []), change]
    const plan = this.make({ changes })
    this.single = { id: plan.id, changes }
    return plan
  }

  /** Does these groups. `false`: something is not as the person saw it. */
  apply(id: string, chosen: number[]) {
    const plan = this.one(id)!
    const groups = structuredClone(plan.groups.filter(({ n }) => chosen.includes(n)))
    if (!isWaiting(plan) || groups.some(({ outdated }) => outdated)) return false
    const before = structuredClone(this.ground.stored)
    this.save(plan.why ? `Before “${plan.why}”` : "Before a rearrangement")
    const named = new Set(groups.flatMap(({ before }) => before.map(({ id }) => id)))
    for (const one of groups)
      if (one.from)
        one.count = this.ground
          .live()
          .filter(({ id, place }) => !named.has(id) && isUnder(place, one.from!)).length
    const { stored } = this.ground
    const places = new Map(this.ground.live().map(({ id, place }) => [id, place]))
    for (const { from, to } of groups)
      for (const note of stored) {
        const place = note.place ?? places.get(note.id)
        if (from && to && place && isUnder(place, from)) note.place = [...to, ...place.slice(from.length)]
      }
    for (const { kind, before, after } of groups) {
      if (kind === "topic") continue
      const old = before.map(({ id }) => stored.find((note) => note.id === id)!)
      if (kind === "move") {
        const { title, place } = after[0]
        Object.assign(old[0], { title, place, changed: String(now()) })
        continue
      }
      after.forEach((one) => {
        const like = old[0] ?? stored[0]
        const replaces = old.slice(0, 1).map(({ id }) => id)
        const made = { id: idOf(`${id} ${one.text}`), made: now(), agent: plan.agent, replaces }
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
    this.end(id, { state: "applied", groups, counts: countsOf(groups) })
    return true
  }

  refuse = (id: string) => this.end(id, { state: "refused" })

  /** What was changed since stays. */
  undo(id: string) {
    const [before, after, now] = [...Object.values(this.found.get(id)!), this.ground.stored].map(
      (notes) => new Map(notes.map((note) => [note.id, note])),
    )
    const isSame = (id: string) => JSON.stringify(now.get(id)) === JSON.stringify(after.get(id))
    const groups = this.one(id)!.groups.map((group) => {
      const made = group.after.map(({ text }) => idOf(`${id} ${text}`))
      const ids = [...group.before.map(({ id }) => id), ...made.filter((id) => after.has(id))]
      return { ...group, outdated: !ids.every(isSame), ids }
    })
    const stays = new Set(groups.flatMap(({ outdated, ids }) => (outdated ? ids : [])))
    this.ground.stored = [...now.values()].flatMap((note) => {
      if (stays.has(note.id) || !after.has(note.id) || !isSame(note.id)) return [note]
      return before.get(note.id) ?? []
    })
    this.end(id, { state: "undone", groups: groups.map(({ ids: _, ...group }) => group) })
  }

  private end(id: string, how: Partial<Plan>) {
    Object.assign(
      this.plans.find((one) => one.id === id)!,
      how,
    )
  }

  /** What was changed since is outdated, with all that only goes with it. */
  private now(plan: Plan): Plan {
    if (!isWaiting(plan)) return plan
    const live = new Map(this.ground.live().map((note) => [note.id, JSON.stringify(seen(note))]))
    const old = new Set(
      plan.groups.flatMap(({ n, before }) =>
        before.some((one) => live.get(one.id) !== JSON.stringify(one)) ? [n] : [],
      ),
    )
    const groups = plan.groups.map((one) => ({ ...one, outdated: old.has(one.n) }))
    return { ...plan, groups, state: groups.every(({ outdated }) => outdated) ? "outdated" : "waiting" }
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
    const found: WayBack = { back: [], change: [], goes: [], since: [], stays: [] }
    const known = new Set(was.map(({ id }) => id))
    for (const note of was) {
      const now = places.get(note.id)
      const newer = live.filter(({ replaces }) => replaces.some((old) => old.id === note.id))
      for (const { id } of newer) known.add(id)
      const isOwn = newer.some(({ agent }) => agent === null)
      found[isOwn ? "stays" : "goes"].push(...newer.map(seen))
      if (isOwn) continue
      if (!now) found.back.push(seen(note))
      else if (now.title !== note.title || topicId(now.place) !== topicId(note.place))
        found.change.push({ now: seen(now), then: seen(note) })
    }
    found.since = live.filter(({ id }) => !known.has(id)).map(seen)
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

const isWaiting = ({ state }: Plan) => state === "waiting"

function kindOf(before: Seen[], to: After[]): Group["kind"] {
  if (!before.length) return "add"
  if (!to.length) return "forget"
  if (before.length > 1) return "merge"
  if (to.length > 1) return "split"
  return to[0].text === undefined ? "move" : "reword"
}

function countsOf(groups: Group[]): Plan["counts"] {
  const sum = (kinds: Group["kind"][], of: (group: Group) => number) =>
    groups.filter(({ kind }) => kinds.includes(kind)).reduce((sum, group) => sum + of(group), 0)
  const before = ({ before, count = 0 }: Group) => before.length + count
  const after = ({ after, count = 0 }: Group) => after.length + count
  const all = groups.map(({ kind }) => kind)
  const places = groups
    .filter(({ kind }) => kind === "move")
    .map(({ before: [old], after: [next] }) => topicId(old.place) === topicId(next.place))
  return {
    before: sum(all, before),
    after: sum(all, after),
    merged: sum(["merge"], before),
    reworded: sum(["reword"], before),
    moved: sum(["topic"], before) + places.filter((isSame) => !isSame).length,
    renamed: places.filter((isSame) => isSame).length,
    split: sum(["split"], before),
    forgotten: sum(["forget"], before),
    added: sum(["add"], after),
  }
}
