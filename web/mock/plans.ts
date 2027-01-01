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
  /** What a plan found when it was done, to undo it. */
  private found = new Map<string, StoredNote[]>()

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
    const moved = topics.map(({ from, to }, i): Group => {
      const count = live.filter(({ place }) => isUnder(place, placeOf(from))).length
      return {
        ...{ n: i, kind: "topic", before: [], after: [], with: [], outdated: false },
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
      const n = moved.length + i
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
      ...{ state: "waiting", next: null, counts: countsOf(groups, live), groups },
    }
    const ids = new Set(groups.flatMap(({ before }) => before.map(({ id }) => id)))
    for (const old of this.plans) {
      const isSame = old.groups.some(({ before }) => before.some(({ id }) => ids.has(id)))
      if (isWaiting(old) && isSame) Object.assign(old, { state: "withdrawn", next: plan.id })
    }
    this.plans.unshift(plan)
    return plan
  }

  /** Does these groups. `false`: something is not as the person saw it. */
  apply(id: string, chosen: number[]) {
    const plan = this.one(id)!
    const groups = plan.groups.filter(({ n }) => chosen.includes(n))
    const isWhole = groups.every((one) => !one.outdated && one.with.every((n) => chosen.includes(n)))
    if (!isWaiting(plan) || !groups.length || !isWhole) return false
    this.found.set(id, structuredClone(this.ground.stored))
    this.save(plan.why)
    const counts = countsOf(groups, this.ground.live())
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
      after.forEach((one, i) => {
        const like = old[0] ?? stored[0]
        const replaces = i === 0 && old.length ? [old[0].id] : []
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
    this.end(id, { state: "applied", groups, counts })
    return true
  }

  refuse = (id: string) => this.end(id, { state: "refused" })

  undo(id: string) {
    this.ground.stored = this.found.get(id)!
    this.end(id, { state: "undone" })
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

  private save(why: string | null, at = now(), notes = structuredClone(this.ground.stored)) {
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
      this.save(why, at, notes)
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
    const found: WayBack = { back: [], change: [], since: [], stays: [] }
    const known = new Set(was.map(({ id }) => id))
    for (const note of was) {
      const now = places.get(note.id)
      const newer = live.find(({ replaces }) => replaces.some((old) => old.id === note.id))
      if (newer) known.add(newer.id)
      if (newer && newer.agent === null) found.stays.push(seen(newer))
      else if (newer) found.change.push({ now: seen(newer), then: seen(note) })
      else if (!now) found.back.push(seen(note))
      else if (now.title !== note.title || topicId(now.place) !== topicId(note.place))
        found.change.push({ now: seen(now), then: seen(note) })
    }
    found.since = live.filter(({ id }) => !known.has(id)).map(seen)
    return found
  }

  goBack(id: string, without: string[]) {
    const { change, since, stays } = this.wayBack(id)!
    const { notes } = this.saved.find((one) => one.id === id)!
    const before = this.save("Going back")
    const kept = new Set([...since.filter((one) => !without.includes(one.id)), ...stays].map(({ id }) => id))
    const gone = new Set([...without, ...change.map(({ now }) => now.id)])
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

function countsOf(groups: Group[], live: Note[]): Plan["counts"] {
  const of = (kind: Group["kind"]) => groups.filter((one) => one.kind === kind)
  const ids = new Set(groups.flatMap(({ before }) => before.map(({ id }) => id)))
  for (const { from } of of("topic")) for (const { id, place } of live) if (isUnder(place, from!)) ids.add(id)
  const less = groups.reduce((sum, { before, after }) => sum + before.length - after.length, 0)
  return {
    before: ids.size,
    after: ids.size - less,
    merged: of("merge").reduce((sum, { before }) => sum + before.length, 0),
    reworded: of("reword").length,
    moved: of("move").length,
    split: of("split").length,
    forgotten: of("forget").length,
    added: of("add").length,
  }
}
