import { now } from "./clock.ts"
import { SECTIONS, UNSORTED } from "../src/map/colours.ts"
import { NO_PROJECT, short, titles } from "../src/words.ts"
import { randomBytes } from "node:crypto"
import type {
  Activity,
  Agent,
  Around,
  Before,
  Edited,
  Bucket,
  Former,
  Hit,
  KnownWay,
  Lost,
  Note,
  Plan,
  WayBack,
  Offer,
  Pairing,
  Project,
  RouteKind,
  Session,
  Settings,
  Sharing,
  SharingRoute,
  State,
  Topic,
  Mark,
  Marked,
  Moved,
  Named,
  NoteStory,
} from "../src/api/types.ts"
import type { Needs } from "../src/api/problem.ts"
import { needsYou } from "../src/needs-you.ts"
import { matchWords, wordsOf } from "../src/search/words.ts"
import {
  AIR,
  idOf,
  madeUpMemory,
  memoryOf,
  MINI,
  PRO,
  projectId,
  strengthOf,
  STRANGER,
  type Memory,
  type StoredNote,
  type StoredSession,
} from "./memory.ts"
import { alike } from "./alike.ts"
import { askedOf } from "./ask.ts"
import { Plans, type Asked } from "./plans.ts"
import { fewWays, manyTroubles, restored, STOPPED, twoMemories } from "./apart.ts"
import { addOdd, THINKPAD } from "./odd.ts"

const MINUTE = 60_000
const MODEL_BYTES = 325_044_860
/** The program takes nothing longer. */
const LONGEST = 1000
const TITLE = 60
const NAME = 40

/** What the ticket in the address asks for: `/#ticket=demo`. A number gives so many memories. */
export type Scenario =
  | `${number}`
  | "demo"
  | "fresh"
  | "pair"
  | "new"
  | "empty"
  | "alone"
  | "huge"
  | "brought"
  | "trouble"
  | "broken"
  | "member"
  | "stranger"
  | "odd"
  | "stopped"
  | "restored"
  | "restored-member"
  | "troubles"
  | "plan"
  | "small-plan"
  | "large-plan"

const DAMAGE = {
  text: "The file with your memory is damaged.",
  help: "`vixi-memory repair` saves what can still be read, and keeps a copy of the damaged file.",
}

export class Refusal extends Error {
  readonly status: number
  readonly help: string | null
  readonly needs: Needs | null
  /** What it was about, as it is by now. */
  readonly now: { plan?: Plan; checkpoint?: WayBack }

  constructor(
    message: string,
    help: string | null = null,
    status = 400,
    needs: Needs | null = null,
    now: Refusal["now"] = {},
  ) {
    super(message)
    this.help = help
    this.status = status
    this.needs = needs
    this.now = now
  }
}

const CHANGED = "Something in it changed since you read it, so nothing was done"
const changedSince = (now: Refusal["now"], text = CHANGED) => new Refusal(text, null, 409, "reading", now)

type Query = { get: (name: string) => string | null }
type Body = Record<string, unknown>

/** A note as `vixi-memory import` leaves it: it waits, whoever wrote it. */
function bringIn(note: StoredNote) {
  Object.assign(note, {
    agent: "import",
    quote: null,
    source: null,
    confirmed: false,
    accepted: false,
    used: null,
  })
}

const NO_PAIRING: Pairing = {
  stage: "none",
  role: "",
  code: null,
  numbers: null,
  other: null,
  replaces: null,
  expires: null,
  error: null,
  stays: [],
}

/** One computer with Vixi Memory on it. Every window that signs in gets its own, so tests never meet. */
export class World {
  readonly scenario: Scenario
  private isBroken: boolean
  readonly computer: typeof PRO
  private memory: Memory
  private plans: Plans
  private listeners = new Set<(topic: Topic) => void>()
  private revision = 1
  private seen: number
  private agents: Agent[]
  private models: State["models"]
  private sharing: Sharing
  private pairing = NO_PAIRING
  private partner: World | null = null
  private agreed = false
  private activity: Activity[] = []
  private words = WORDS
  /** Counts the changes of memories. */
  private version = 0
  /** The version of each mark that somebody made. */
  private marked = new Map<string, string>()

  constructor(scenario: Scenario) {
    this.scenario = scenario
    this.isBroken = scenario === "broken"
    const isNew = scenario === "new"
    this.computer = isNew ? MINI : ["member", "stranger", "restored-member"].includes(scenario) ? AIR : PRO
    const number = scenario === "huge" ? 5000 : Number(scenario)
    this.memory =
      isNew || scenario === "empty" || scenario === "alone"
        ? { sessions: [], notes: [] }
        : Number.isNaN(number)
          ? madeUpMemory()
          : memoryOf(number)
    if (scenario === "brought") this.memory.notes.forEach(bringIn)
    if (scenario === "odd") addOdd(this.memory, now())
    const world = this
    this.plans = new Plans({
      live: () => this.live(),
      get stored() {
        return world.memory.notes
      },
      set stored(notes) {
        world.memory.notes = notes
      },
    })
    const connected = !["fresh", "new", "empty", "alone"].includes(scenario)
    this.seen = scenario === "fresh" ? 0 : this.memory.sessions.length
    this.agents = makeAgents(connected, scenario === "empty")
    if (scenario === "alone") for (const agent of this.agents) agent.installed = false
    if (["demo", "plan", "small-plan", "large-plan"].includes(scenario)) this.plans.addOld()
    const asks = { plan: "some", "small-plan": "one", "large-plan": "many" } as const
    if (scenario in asks) this.plans.make(askedOf(this.live(), asks[scenario as keyof typeof asks]))
    this.models = {
      state: "ready",
      done: MODEL_BYTES,
      total: MODEL_BYTES,
      waiting: 0,
      error: null,
      next: null,
    }
    // They are wanted from the beginning, so they come by themselves.
    if (!connected) this.changeModels(true)
    if (scenario === "trouble") {
      const error = {
        text: "The search models did not arrive.",
        help: "Check that this computer is online, and that there are 400 MB free.",
      }
      this.models = { ...this.models, state: "missing", done: 0, error, next: now() + 5 * MINUTE }
    }
    this.sharing = !connected || scenario === "pair" ? notShared() : sharedWithAir(scenario === "trouble")
    if (scenario === "member") this.sharing = takenOver(this.sharing, { name: MINI.name, known: true })
    if (scenario === "stranger") this.sharing = takenOver(this.sharing, { name: STRANGER.name, known: false })
    if (scenario === "fresh") this.readSessions()
    if (scenario === "stopped") {
      this.settings.floating = null
      this.sharing = { ...this.sharing, ...STOPPED }
    }
    if (scenario.startsWith("restored")) this.sharing = restored(scenario === "restored")
    if (scenario === "troubles") this.sharing = { ...this.sharing, ...manyTroubles() }
    if (scenario === "odd") {
      this.models = { ...this.models, waiting: 1240 }
      this.settings = {
        ...this.settings,
        floating: true,
        autoApprove: true,
        floatingAfter: now() + 38 * MINUTE,
      }
      this.sharing = { ...this.sharing, removed: [THINKPAD], recoverySaved: true }
    }
  }

  // Changes

  listen(listener: (topic: Topic) => void) {
    this.listeners.add(listener)
    return () => this.listeners.delete(listener)
  }

  private tell(...topics: Topic[]) {
    if (topics.includes("memory")) this.revision++
    for (const topic of topics) for (const listener of this.listeners) listener(topic)
  }

  private later(ms: number, work: () => void) {
    // A server that is asked to stop does not wait for it.
    setTimeout(work, ms).unref()
  }

  /** The sessions come in newest first, a few at a time, as they do when a log is read. */
  private readSessions() {
    this.memory.sessions.sort((a, b) => b.started - a.started)
    this.later(400, () => {
      this.seen = Math.min(this.memory.sessions.length, this.seen + 9)
      this.tell("memory")
      if (this.seen < this.memory.sessions.length) this.readSessions()
    })
  }

  // Answers

  handle(method: string, path: string, query: Query, body: Body): unknown {
    const parts = path.split("/").filter(Boolean).map(decodeURIComponent)
    const at = `${method} ${parts[0]}`
    // One page is damaged, and with it the newest conversation. Everything else can still be read.
    if (this.isBroken && at === "GET sessions" && parts[1] === this.memory.sessions[0].id) {
      throw new Refusal(DAMAGE.text, DAMAGE.help, 500)
    }
    if (parts[0] === "sharing") return this.share(method, parts.slice(1), query, body)
    if (at === "GET state") return this.state()
    // What agents may read is said in docs/API.md, and past chats are not in it.
    const isForAll =
      ["state", "map", "notes", "search", "around"].includes(parts[0]) || (parts[0] === "plans" && parts[1])
    if (method === "GET" && query.get("viewer") === "agent" && !isForAll)
      throw new Refusal(`There is nothing at ${path}`, null, 404)
    if (at === "GET map") return { notes: this.live() }
    if (at === "GET chats") return { projects: this.projects() }
    if (at === "GET notes") return parts[1] ? this.noteStory(parts[1], query) : this.notePage(query)
    if (at === "GET sessions") return parts[1] ? this.conversation(parts[1], query) : this.sessionPage(query)
    if (at === "GET messages") return this.messagePage(query)
    if (at === "GET search") return this.search(query)
    if (at === "GET around") return this.around(query)
    if (at === "GET plans" && parts[1])
      return { ...this.plan(parts[1]), mayChange: query.get("viewer") !== "agent" }
    if (at === "GET plans") return { plans: this.plans.list() }
    if (at === "POST plans") return this.changePlan(parts[1], body)
    if (at === "GET checkpoints")
      return parts[1] ? this.wayBack(parts[1]) : { checkpoints: this.plans.checkpoints }
    if (at === "POST checkpoints") {
      const now = this.wayBack(parts[1])
      if (body.mark !== now.mark) throw changedSince({ checkpoint: now })
      const checkpoint = this.plans.goBack(parts[1], (body.without ?? []) as string[])
      this.tell("memory")
      return { checkpoint }
    }
    if (at === "POST tool") return this.tool(String(body.name), body.arguments as Body)
    if (at === "POST settings") return this.changeSettings(body)
    if (at === "POST notes") return this.save(body)
    if (at === "PUT notes") return this.change(parts[1], body)
    if (at === "POST places") return this.movePlaces(body)
    if (at === "POST marks") return this.mark(body.marks as Mark[])
    if (at === "GET erase") return this.toll(String(query.get("id")))
    if (at === "POST repair") return this.repair()
    if (at === "POST erase") return this.erase(String(body.id), yesOrNo(body, "notes"), body.state)
    if (at === "POST agents" && "read" in body) return this.readAgent(parts[1], yesOrNo(body, "read"))
    if (at === "POST agents") return this.connect(parts[1], yesOrNo(body, "connected"))
    if (at === "GET activity") return { activity: this.activity }
    if (at === "POST ticket") return { url: "http://127.0.0.1/#ticket=demo" }
    if (at === "POST pretend") return this.pretend(body)
    if (at === "POST models") return this.changeModels(yesOrNo(body, "on"))
    throw new Refusal(`There is nothing at ${path}`, null, 404)
  }

  private get sessions() {
    return this.memory.sessions.slice(0, this.seen)
  }

  /** What is counted: neither what is forgotten nor a conversation without a word. */
  private talks(sessions = this.sessions) {
    return sessions.filter((session) => session.messages > 0 && !this.isForgotten(session))
  }

  private live() {
    return this.notes().filter((note) => !note.hidden && !note.replacedBy)
  }

  /** By itself or with its project. */
  private isForgotten({ hidden, project }: { hidden: boolean; project: string | null }) {
    return hidden || (project !== null && this.hiddenProjects.has(project))
  }

  private state(): State {
    const [notes, talks] = [this.live(), this.talks()]
    const said = talks.flatMap(({ talk }) => talk)
    return {
      version: "0.2.0",
      computer: this.computer,
      counts: {
        projects: this.projects().filter(({ hidden }) => !hidden).length,
        sessions: talks.length,
        messages: said.filter(({ hidden }) => !hidden).length,
        notes: notes.length,
        memories: notes.length,
        unsorted: notes.filter(({ place }) => place[0] === UNSORTED).length,
        review: notes.filter(needsYou).length,
        plans: this.plans.waiting,
      },
      revision: this.revision,
      forgotten: this.forgotten(),
      indexing: {
        reading: this.seen < this.memory.sessions.length,
        done: this.seen,
        total: this.memory.sessions.length,
      },
      models: this.models,
      damage: this.isBroken ? DAMAGE : null,
      agents: this.agents.map((agent) => ({
        ...agent,
        sessions: talks.filter((session) => session.agent === agent.id).length,
      })),
      sharing: this.sharing,
      pairing: this.pairing.stage,
      settings: { ...this.settings },
      folder: "~/.vixi/memory",
      bytes: 24_000 + this.sessions.length * 296_000,
    }
  }

  /** Whether there is anything to bring back, by itself or with its project. */
  private forgotten() {
    const isAny = (all: { hidden: boolean; project: string | null }[]) =>
      all.some((one) => this.isForgotten(one))
    return {
      notes: isAny(this.memory.notes),
      sessions: isAny(this.sessions),
      messages: this.forgottenMessages().length > 0,
    }
  }

  /** Which of these a list of forgotten ones has: of a forgotten project what comes back with it, and else what was
   * forgotten by itself. */
  private forgottenOf<T extends { hidden: boolean; project: string | null }>(
    all: T[],
    project: string | null,
  ) {
    const isAway = project !== null && this.hiddenProjects.has(project)
    return all.filter((one) => one.hidden !== isAway && (project === null || one.project === project))
  }

  private forgottenMessages() {
    return this.sessions
      .filter((session) => !this.isForgotten(session))
      .flatMap((session) => session.talk.map((message) => ({ message, session: plain(session) })))
      .filter(({ message }) => message.hidden)
      .sort((a, b) => b.message.said - a.message.said)
  }

  private settings: Settings = {
    cards: true,
    floating: false,
    floatingAfter: 0,
    floatingInPictures: true,
    autoApprove: false,
    window: {},
  }

  /** Only what the small window showed can be approved by itself. */
  private changeSettings(body: Body) {
    for (const name of ["cards", "floating", "floatingInPictures", "autoApprove"] as const) {
      if (name in body) this.settings[name] = yesOrNo(body, name)
    }
    if (body.autoApprove) this.settings.floating = true
    if (body.floating === false) this.settings.autoApprove = false
    if (body.floating) this.settings.floatingAfter = 0
    if ("floatingAfter" in body) this.settings.floatingAfter = Number(body.floatingAfter)
    if (body.window) {
      if (JSON.stringify(body.window).length > 4096)
        throw new Refusal("window must be an object of at most 4 KB")
      this.settings.window = body.window as Settings["window"]
    }
    this.tell("settings")
    return this.settings
  }

  private hiddenProjects = new Set<string>()

  private names() {
    const all = [...this.sessions, ...this.memory.notes].flatMap(({ project }) => project ?? [])
    return [...new Set(all)]
  }

  private projects(): Project[] {
    const alone = new Set(this.memory.notes.flatMap((note) => (note.hidden ? note.id : [])))
    const all = this.names().map((name) => {
      const sessions = this.sessions.filter(
        ({ project, hidden, messages }) => project === name && !hidden && messages > 0,
      )
      const isListed = ({ id, project, replacedBy }: Note) =>
        project === name && !replacedBy && !alone.has(id)
      return {
        id: projectId(name),
        name,
        sessions: sessions.length,
        messages: sessions.reduce((sum, session) => sum + session.messages, 0),
        notes: this.notes().filter(isListed).length,
        last: Math.max(0, ...sessions.map((session) => session.last)),
        hidden: this.hiddenProjects.has(name),
      }
    })
    return all.filter(({ hidden, sessions, notes }) => hidden || sessions + notes > 0)
  }

  private notes(): Note[] {
    const all = this.seen < this.memory.sessions.length ? [] : this.memory.notes
    const byId = new Map(all.map((note) => [note.id, note]))
    const newer = new Map<string, StoredNote[]>()
    for (const note of all.toSorted((a, b) => b.made - a.made)) {
      for (const old of note.replaces) newer.set(old, [...(newer.get(old) ?? []), note])
    }
    const newerThan = ({ id }: StoredNote) => newer.get(id) ?? []

    /** What was approved gives way only to what was approved too. A forgotten one passes its place on. */
    const successor = (note: StoredNote) => {
      const line = new Set(newerThan(note))
      for (const next of line) {
        // One that went with the project of both still comes after it.
        const isWithIt = !next.hidden && next.project === note.project
        if ((!this.isForgotten(next) || isWithIt) && (!note.confirmed || next.confirmed)) return next
        newerThan(next).forEach((one) => line.add(one))
      }
    }
    const lastOf = (note: StoredNote): StoredNote | undefined => {
      const next = successor(note)
      return next && (lastOf(next) ?? next)
    }
    /** All that claim the same place, and that nothing replaced since. */
    const rivals = (note: StoredNote) => {
      const family = new Set([note])
      for (const one of family) {
        for (const old of one.replaces) if (byId.has(old)) family.add(byId.get(old)!)
        newerThan(one).forEach((next) => family.add(next))
      }
      return [...family].filter((one) => one !== note && !this.isForgotten(one) && !successor(one))
    }

    const project = titles(this.names().map((name) => ({ name })))
    const guessed = (name: string | null) =>
      name === null || name === NO_PROJECT ? [UNSORTED] : ["Projects", project(name)]
    return all.map((note) => {
      const hidden = this.isForgotten(note)
      const replacedBy = lastOf(note)?.id ?? null
      const conflictsWith = hidden || replacedBy ? [] : rivals(note).map(({ id }) => id)
      return {
        ...note,
        title: note.title ?? short(unmarked(note.text), TITLE - 1),
        place: note.place ?? guessed(note.project),
        placed: note.place !== null,
        was: note.was ?? null,
        changed: note.changed ?? "0",
        strength: strengthOf(note),
        // One that was approved and still stands is no past.
        replaces: note.replaces.flatMap((id) => {
          const old = byId.get(id)
          return old && !conflictsWith.includes(id) ? { id, text: old.text, made: old.made } : []
        }),
        replacedBy,
        hidden,
        conflictsWith,
        heard: !note.confirmed && note.place?.[1] === "Must know" ? note.quote : null,
        accepted: note.accepted && !note.confirmed && !conflictsWith.length,
      }
    })
  }

  private findNote(id: string) {
    const note = this.notes().find((one) => one.id === id)
    if (!note) throw new Refusal("This memory no longer exists", null, 404)
    return note
  }

  private named(id: string): Named {
    const { title, place } = this.findNote(id)
    return { id, title, place }
  }

  private noteStory(id: string, query: Query): NoteStory {
    const note = this.findNote(id)
    if (!maySee(query)(note)) throw new Refusal("This memory no longer exists", null, 404)
    const replaced = (one: Note) => this.memory.notes.find(({ id }) => id === one.id)!.replaces
    const line = new Set([note])
    for (const one of line)
      for (const id of replaced(one)) if (![...line].some((old) => old.id === id)) line.add(this.findNote(id))
    // One that still stands is not past: it disagrees.
    const past = [...line].filter((old) => old !== note && (old.hidden || old.replacedBy))
    // By the first one that could do that: only an approved one replaces what was approved.
    const until = (old: Note) => {
      const after = new Set([old])
      for (const one of after)
        for (const newer of line) if (replaced(newer).includes(one.id)) after.add(newer)
      after.delete(old)
      const able = [...after].filter(({ confirmed }) => confirmed || !old.confirmed)
      return Math.min(...(able.length ? able : [...after]).map(({ made }) => made))
    }
    const history = past
      .filter(maySee(query))
      .sort((a, b) => b.made - a.made)
      .map((old) => ({ note: old, until: until(old) }))
    const source = this.messages().find((one) => one.id === note.source && !one.hidden)
    const message = source ? { text: note.quote ?? source.text, said: source.said } : null
    const newer = note.replacedBy ? this.findNote(note.replacedBy) : null
    return { note, newer, history, message }
  }

  private around(query: Query): Around {
    const ids = (query.get("ids") ?? "").split(",").filter((id) => id.length >= 8)
    const isAsked = ({ id }: Note) => ids.some((one) => id.startsWith(one))
    const order = ({ id }: Note) => ids.findIndex((one) => id.startsWith(one))
    const notes = this.notes()
      .filter((note) => isAsked(note) && maySee(query)(note))
      .sort((a, b) => order(a) - order(b))
      .map((note) => ({ note, newer: note.replacedBy ? this.findNote(note.replacedBy) : null }))
    const lit = notes.map(({ note, newer }) => newer ?? note)
    const isUnder = ({ place }: Note, topic: string[]) => topic.every((name, i) => place[i] === name)
    const others = this.live()
      .filter((note) => !lit.some(({ id }) => id === note.id))
      .sort((a, b) => b.strength - a.strength)
    const at = lit[0]?.place ?? []
    const here = at.length ? others.filter((note) => isUnder(note, at)) : []
    const wider = at.length > 1 ? others.filter((note) => isUnder(note, at.slice(0, -1))) : []
    const near = here.length < 3 ? [...new Set([...here, ...wider])] : here
    return {
      notes,
      near: near.slice(0, Number(query.get("near") ?? 12)),
      others: near.length,
      mayChange: query.get("viewer") !== "agent",
    }
  }

  private messages() {
    return this.sessions.flatMap((session) => session.talk)
  }

  // Plans

  private plan(id: string) {
    const plan = this.plans.one(id)
    if (!plan) throw new Refusal("This plan no longer exists", null, 404)
    return plan
  }

  private changePlan(id: string, { do: what, groups, mark }: Body) {
    const plan = this.plan(id)
    const chosen = groups as number[]
    for (const one of plan.groups)
      for (const n of one.with)
        if (what === "apply" && chosen.includes(one.n) && !chosen.includes(n))
          throw new Refusal(`Group ${one.n} needs group ${n}. Choose both, or neither`)
    const isRight =
      what === "apply"
        ? mark === plan.mark && this.plans.apply(id, chosen)
        : what === "refuse"
          ? plan.state === "waiting"
          : plan.state === "applied" && mark === plan.mark
    if (!isRight) {
      const isTaken = plan.state === "withdrawn" && plan.next
      const text = isTaken ? "A newer plan took the place of this one, so nothing was done" : undefined
      throw changedSince({ plan }, text)
    }
    if (what === "refuse") this.plans.refuse(id)
    if (what === "undo") this.plans.undo(id)
    this.tell("memory", "activity")
    return { ...this.plan(id), mayChange: true }
  }

  private wayBack(id: string) {
    const way = this.plans.wayBack(id)
    if (!way) throw new Refusal(`There is no checkpoint ${id} any more`, null, 404)
    return way
  }

  /** What the program answers an agent, with what it adds for the card. */
  private tool(name: string, asks: Body) {
    const did: Activity = {
      id: randomBytes(13).toString("hex"),
      at: now(),
      tool: name as Activity["tool"],
      agent: "claude",
      notes: [],
    }
    const answer = (text: string) => ({
      content: [{ type: "text", text }],
      isError: false,
      _meta: { "vixi-memory/activity": { ...did } },
    })
    const said = (note: Note) => `[${note.id.slice(0, 8)}] in ${note.place.join(" › ")}`
    const wait = (plan: Plan) => {
      did.plan = plan
      this.activity.unshift(did)
      this.tell("memory", "activity")
      return answer("It waits for the user's yes. Nothing changed yet.")
    }
    if (name === "rearrange") {
      // Mara's own plan is asked for by its size.
      const { size, ...given } = asks as { size?: "one" | "some" | "many" } & Asked
      return wait(this.plans.make(size ? askedOf(this.live(), size) : given))
    }
    // One change too many of a chat is not done at once either.
    if (asks.waits) {
      const { id, text, title, place } = asks as Record<string, string | undefined>
      did.tool = name === "forget" ? "forget" : "move"
      return wait(this.plans.add({ from: [id!], to: name === "forget" ? [] : [{ text, title, place }] }))
    }
    if (name === "recall") {
      const { hits } = this.search({ get: (key) => (key === "q" ? String(asks.query) : null) })
      const best = hits.filter((hit) => hit.marks.length > 1).slice(0, 4)
      did.notes = best.map(({ id }) => this.named(id))
      for (const note of this.memory.notes) {
        if (best.some(({ id }) => id === note.id))
          note.used = { times: (note.used?.times ?? 0) + 1, at: did.at }
      }
      // Nothing answers it, so the card names what only may matter.
      if (!best.length && hits.length) {
        did.near = true
        did.notes = hits.slice(0, 4).map(({ id }) => this.named(id))
      }
      const lines = best.map(({ note }) => {
        const { id, place, title, text } = note!
        return `[${id.slice(0, 8)}] ${place.join(" › ")} · ${title}: ${text}`
      })
      return answer(lines.length ? lines.join("\n") : "Nothing is saved about this.")
    }
    const place = asks.place ? this.settled(String(asks.place).split("/")) : undefined
    if (name === "remember" && asks.id) {
      const note = this.stored(String(asks.id))
      const was = place && this.findNote(note.id).place
      Object.assign(note, {
        was,
        title: asks.title ?? note.title,
        place: place ?? note.place,
        about: asks.about ?? note.about,
        changed: this.nextVersion(),
      })
      did.tool = "move"
      did.notes = [this.named(note.id)]
      this.tell("memory")
      return answer(`Moved: ${said(this.findNote(note.id))}.`)
    }
    if (name === "remember") {
      const known = this.live().find(({ text }) => text === asks.text)
      if (known) {
        did.known = true
        did.notes = [this.named(known.id)]
        return answer(`Already known: ${said(known)}`)
      }
      const saved = this.save({ ...asks, place, project: null, agent: "claude" })
      did.notes = [this.named(saved.id)]
      return answer(`Saved as ${said(saved)}.`)
    }
    const id = String(asks.id)
    const note = this.stored(id)
    if (note.confirmed) {
      const text =
        "The user approved this memory, so only they can forget it. Tell them that it is in Vixi Memory"
      return { content: [{ type: "text", text }], isError: true }
    }
    did.notes = [this.named(id)]
    this.mark([{ id, field: "hidden", on: true }])
    return answer("Forgotten. The user can bring it back in Vixi Memory.")
  }

  private notePage(query: Query) {
    const project = query.get("project") || null
    const away = new Set(this.forgottenOf(this.memory.notes, project).map(({ id }) => id))
    const { items, more } = page(
      this.notes()
        .filter((note) => !note.replacedBy)
        .filter((note) => (isHiddenAsked(query) ? away.has(note.id) : !note.hidden))
        .filter((note) => project === null || note.project === project)
        .sort((a, b) => b.made - a.made),
      query,
      (note) => note.made,
    )
    return { notes: items, more }
  }

  private sessionPage(query: Query) {
    const project = query.get("project") || null
    const listed = isHiddenAsked(query)
      ? this.forgottenOf(this.sessions, project)
      : this.sessions.filter((one) => !this.isForgotten(one) && (project === null || one.project === project))
    const { items, more } = page(
      listed
        .filter(({ messages }) => messages > 0)
        .map((session) => ({ ...session, hidden: this.isForgotten(session) }))
        .sort((a, b) => b.started - a.started),
      query,
      (session) => session.started,
    )
    return { sessions: items.map(plain), more }
  }

  /** Those that were forgotten by themselves. */
  private messagePage(query: Query) {
    if (!isHiddenAsked(query)) throw new Refusal("Messages are read with their conversation.")
    const project = query.get("project") || null
    const { items, more } = page(
      this.forgottenMessages().filter(({ session }) => project === null || session.project === project),
      query,
      ({ message }) => message.said,
    )
    return { messages: items, more }
  }

  private conversation(id: string, query: Query) {
    const session = this.sessions.find((one) => one.id === id)
    const hidden = session !== undefined && this.isForgotten(session)
    if (!session || !maySee(query)({ hidden })) {
      throw new Refusal("This session no longer exists", null, 404)
    }
    const talk = session.talk
      .map((message) => ({ ...message, hidden: message.hidden || hidden }))
      .filter(maySee(query))
    const limit = Number(query.get("limit") ?? 50)
    const at = talk.findIndex((message) => message.id === query.get("around"))
    const from = Math.max(0, at - Math.floor((limit - 1) / 2))
    return {
      session: { ...plain(session), hidden },
      messages: talk.slice(from, from + limit),
      before: from > 0,
      after: from + limit < talk.length,
    }
  }

  private search(query: Query) {
    const start = performance.now()
    const typing = query.get("typing") === "true"
    const inChats = query.get("chats") === "true"
    if (inChats && query.get("viewer") === "agent") throw new Refusal("Only the person can search past chats")
    const words = typing ? wordsOf(query.get("q") ?? "") : alike(wordsOf(query.get("q") ?? ""))
    const hits: (Hit & { score: number })[] = []
    const look = (
      text: string,
      more: Pick<Hit, "kind" | "id" | "note" | "session" | "who" | "at" | "project">,
    ) => {
      const all = matchWords(text, words)
      const some = all ?? words.flatMap((word) => matchWords(text, [word]) ?? [])
      if (typing ? !all : !some.length) return
      const from = text.length > 200 ? Math.max(0, Math.min(...some.map(([at]) => at)) - 60) : 0
      const cut = `${from ? "…" : ""}${text
        .slice(from, from + 200)
        .split("\n")
        .map(unmarked)
        .join("\n")}`
      const marked = words.flatMap((word) => matchWords(cut, [word]) ?? [])
      const marks = [...new Map(marked.map((mark) => [mark[0], mark])).values()].sort((a, b) => a[0] - b[0])
      const score =
        marks.length * 10 + (more.kind === "note" ? 25 : 0) + (more.who === "person" ? 4 : 0) + more.at / 1e13
      hits.push({ ...more, text: cut, marks, score })
    }
    if (words.length && !inChats) {
      for (const note of this.live()) {
        look([note.title, note.text, note.place.join(" › "), ...note.about].join("\n"), {
          kind: "note",
          id: note.id,
          note,
          session: null,
          who: null,
          at: note.made,
          project: note.project,
        })
      }
    }
    if (words.length && inChats) {
      const said = new Set<string>()
      for (const session of this.sessions) {
        for (const message of session.talk) {
          // Made-up conversations repeat themselves. Real ones do not.
          if (said.has(message.text)) continue
          said.add(message.text)
          const { id, who, said: at, text } = message
          look(text, {
            kind: "message",
            id,
            note: null,
            session: plain(session),
            who,
            at,
            project: session.project,
          })
        }
      }
    }
    hits.sort((a, b) => b.score - a.score)
    const best = hits.slice(0, typing ? 30 : 12).map(({ score: _, ...hit }) => hit)
    const nothing = best.length === 0
    // Nothing has every word of the question.
    const weak = !nothing && !best.some((hit) => matchWords(hit.text, wordsOf(query.get("q") ?? "")))
    return { hits: best, nothing, weak, ms: Math.round(performance.now() - start) }
  }

  /** Only for tests: an agent did this. With `text` it saves a note first. */
  private pretend({ text, title = null, place = null, replaces = [], notes = [], ...did }: Body) {
    const id = randomBytes(13).toString("hex")
    if (text) {
      const quoted = {
        about: [],
        quote: null,
        source: null,
        confirmed: false,
        accepted: false,
        hidden: false,
        used: null,
      }
      this.memory.notes.push({
        ...quoted,
        id,
        text: String(text),
        title: title as string | null,
        place: place as string[] | null,
        project: null,
        agent: "claude",
        computer: this.computer.id,
        made: now(),
        replaces: replaces as string[],
      })
    }
    this.activity.unshift({
      agent: "claude",
      notes: (text ? [id] : (notes as string[])).map((one) => this.named(one)),
      tool: text ? "remember" : "recall",
      at: now(),
      ...did,
      id: randomBytes(13).toString("hex"),
    })
    this.tell("activity", ...(text ? (["memory"] as const) : []))
    return { id }
  }

  // Changes the person makes

  private save(body: Body) {
    const text = String(body.text ?? "").trim()
    if (!text) throw new Refusal("Write a sentence first")
    if ([...text].length > LONGEST) throw new Refusal(`A memory has at most ${LONGEST} characters`)
    const old = body.replaces ? this.memory.notes.find((note) => note.id === body.replaces) : undefined
    const note: StoredNote = {
      // What an agent saves gets the same place in each picture.
      id: body.agent ? idOf(`${body.project} ${text}`) : randomBytes(13).toString("hex"),
      text,
      title: body.title ? titleOf(String(body.title)) : (old?.title ?? null),
      place: body.place ? this.settled(body.place as string[]) : (old?.place ?? null),
      about: (body.about ?? old?.about ?? []) as string[],
      project: (body.project ?? null) as string | null,
      quote: body.quote ? String(body.quote) : (old?.quote ?? null),
      source: old?.source ?? null,
      agent: body.agent ? String(body.agent) : null,
      computer: this.computer.id,
      made: now(),
      confirmed: !body.agent,
      accepted: false,
      hidden: false,
      used: null,
      replaces: old ? [old.id] : [],
    }
    this.memory.notes.push(note)
    this.tell("memory")
    return this.findNote(note.id)
  }

  private stored(id: string) {
    const note = this.memory.notes.find((one) => one.id === id)
    if (!note) throw new Refusal("This memory no longer exists", null, 404)
    return note
  }

  private nextVersion() {
    return String(++this.version)
  }

  /** How a memory is, to go back to after it was `changed`. */
  private before({ id, title, place, about, was }: StoredNote, changed: string) {
    return { id, title: title ?? "", place: place ?? [], about, was: was ?? [], changed }
  }

  /** Changes what the person says, and so approves it. Another sentence is another memory in its place. */
  private change(id: string, { text, title, place, about, changed }: Body): Edited {
    const note = this.stored(id)
    if (changed !== undefined && (changed !== (note.changed ?? "0") || this.findNote(id).replacedBy))
      throw new Refusal(
        "This memory was changed since you read it, so nothing was saved",
        null,
        409,
        "reading",
      )
    const next = {
      // Without one it is called by its sentence again.
      title: title === undefined ? note.title : title ? titleOf(String(title)) : null,
      place: place === undefined ? note.place : this.settled(place as string[]),
      about: about === undefined ? note.about : (about as string[]),
    }
    if (text !== undefined && String(text).trim() !== note.text) {
      const saved = this.save({ ...next, text, project: note.project, replaces: id })
      const before = this.before(this.stored(saved.id), saved.changed)
      return { ...saved, before: [{ ...before, marks: [[saved.id, "hidden", true, null]] }] }
    }
    const before = this.before(note, this.nextVersion())
    const back: Mark[] = note.confirmed ? [] : [{ id, field: "confirmed", on: false }]
    Object.assign(note, next, { changed: before.changed })
    const { hid } = this.mark([{ id, field: "confirmed", on: true }])
    back.push(...hid.map((id): Mark => ({ id, field: "hidden", on: false })))
    const marks = back.map(({ id, field, on }): NonNullable<Before[number]["marks"]>[number] => [
      id,
      field,
      on,
      this.marked.get(`${id} ${field}`) ?? null,
    ])
    return { ...this.findNote(id), before: [{ ...before, marks }] }
  }

  /** One to three names, each spelled as it is there already. */
  private settled(names: string[]) {
    const place = names.map((name) => name.trim())
    if (!place.length || place.length > 3 || place.some((name) => !name))
      throw new Refusal("A place has one to three names")
    if (place.some((name) => [...name].length > NAME))
      throw new Refusal(`A name has at most ${NAME} characters`)
    const all = [...SECTIONS.map((name) => [name]), [UNSORTED], ...this.notes().map((note) => note.place)]
    const settled: string[] = []
    for (const [i, name] of place.entries()) {
      const there = all.find(
        (one) => settled.every((name, i) => one[i] === name) && one[i]?.toLowerCase() === name.toLowerCase(),
      )
      settled.push(there?.[i] ?? name)
    }
    return settled
  }

  /** A topic goes somewhere else with all in it, one memory does, or each of these is again as it was. */
  private movePlaces({ from, to, notes }: Body): Moved {
    const goes = new Map<string, Partial<StoredNote>>()
    const list = (notes ?? []) as (Before[number] | { id: string; place: string[]; changed?: undefined })[]
    for (const one of list) {
      if (one.changed === undefined) {
        goes.set(this.stored(one.id).id, { place: this.settled(one.place) })
        continue
      }
      const { id, changed, title, place, about, was, marks = [] } = one
      const note = this.memory.notes.find((other) => other.id === id)
      if (!note || (note.changed ?? "0") !== changed) continue
      for (const [id, field, on, version] of marks)
        if ((this.marked.get(`${id} ${field}`) ?? null) === version) this.markOne(id, field, on)
      goes.set(id, {
        title: title || null,
        place: place.length ? place : null,
        about,
        was: was.length ? was : undefined,
      })
    }
    const left = list.length - goes.size
    if (!notes) {
      const old = (from as string[]).map((name) => name.toLowerCase())
      const next = this.settled(to as string[])
      for (const { id, place } of this.notes()) {
        if (!old.every((name, i) => place[i]?.toLowerCase() === name)) continue
        const names = [...next, ...place.slice(old.length)]
        if (names.length > 3) throw new Refusal("A place has at most three names", "Choose one further up.")
        goes.set(id, { place: names })
      }
    }
    const before = [...goes].map(([id, next]) => {
      const note = this.stored(id)
      const before = this.before(note, this.nextVersion())
      Object.assign(note, next, { changed: before.changed })
      return before
    })
    this.tell("memory")
    return { moved: this.live().filter(({ id }) => goes.has(id)).length, left, before }
  }

  /** All of them or none. */
  private mark(marks: Mark[]): Marked {
    if (!Array.isArray(marks)) throw new Refusal("Which marks?")
    const all = [...this.projects(), ...this.memory.notes, ...this.sessions, ...this.messages()]
    const known = new Set(all.map((one) => one.id))
    for (const { id, on } of marks) {
      if (typeof on !== "boolean") throw new Refusal("on must be true or false")
      if (!known.has(id)) throw new Refusal(`There is nothing with the id ${id}`, null, 404)
    }
    const isNote = ({ id }: Mark) => this.memory.notes.some((note) => note.id === id)
    const right = marks
      .filter((one) => one.field === "confirmed" && one.on && isNote(one))
      .map(({ id }) => id)
    const isSo = ({ id, field }: Mark) => {
      if (field === "hidden" && this.projects().some((one) => one.id === id && one.hidden)) return true
      const note = this.memory.notes.find((one) => one.id === id)
      const other = [...this.sessions, ...this.messages()].find((one) => one.id === id)
      return note ? note[field] : field === "hidden" && other?.hidden === true
    }
    const changed = marks
      .filter((one) => isSo(one) !== one.on)
      .map(({ id, field, on }) => ({ id, field, on }))
    const going = marks.filter((one) => one.field === "hidden" && one.on && isNote(one)).map(({ id }) => id)
    const hid = this.forgetRivals(right, going)
    for (const { id, field, on } of marks) this.markOne(id, field, on)
    this.tell("memory")
    return { hid, changed }
  }

  private markOne(id: string, field: Mark["field"], on: boolean) {
    this.marked.set(`${id} ${field}`, this.nextVersion())
    const project = this.projects().find((one) => one.id === id)
    if (project && on) this.hiddenProjects.add(project.name)
    if (project && !on) this.hiddenProjects.delete(project.name)
    const note = this.memory.notes.find((one) => one.id === id)
    if (note) note[field] = on
    const other = [...this.sessions, ...this.messages()].find((one) => one.id === id)
    if (other) other.hidden = on
  }

  /** Which of the notes that disagree are right was said. The others go, and with each that goes what it had replaced. */
  private forgetRivals(right: string[], going: string[]) {
    const line = (id: string) => [id, ...this.memory.notes.find((note) => note.id === id)!.replaces]
    const stays = new Set(right.flatMap(line))
    const rivals = right.flatMap((id) => this.findNote(id).conflictsWith)
    const all = [...rivals.flatMap(line), ...going.flatMap((id) => line(id).slice(1))]
    const losing = new Set(all.filter((id) => !stays.has(id) && !this.stored(id).hidden))
    for (const id of losing) this.markOne(id, "hidden", true)
    return [...losing]
  }

  private toll(id: string) {
    const { sessions, notes, taken } = this.partsOf(id)
    const messages = sessions.reduce((sum, session) => sum + session.messages, 0)
    const old = new Set(this.notes().flatMap((note) => (note.replacedBy ? note.id : [])))
    const again = (gone: StoredNote[]) => {
      const ids = new Set(gone.map((note) => note.id))
      const left = this.memory.notes.filter((note) => !ids.has(note.id) && !note.hidden)
      const isBack = ({ id }: StoredNote) => old.has(id) && !left.some((note) => note.replaces.includes(id))
      return left.filter(isBack).map(({ text }) => text)
    }
    const toll = {
      // Older versions go too, and are no notes of their own.
      notes: notes.filter(({ id }) => !old.has(id)).length,
      taken: taken.map(({ id, text }) => (old.has(id) ? `${text} (replaced since)` : text)),
      alike: [],
      again: again(notes),
      againWithNotes: again([...notes, ...taken]),
    }
    return { sessions: sessions.length, messages, ...toll, state: JSON.stringify(toll) }
  }

  private repair() {
    this.isBroken = false
    this.tell("memory", "settings")
    const { sessions, notes } = this.memory
    const messages = sessions.reduce((sum, { messages }) => sum + messages, 0)
    const saved = { sessions: sessions.length, messages, notes: notes.length }
    return { saved: { ...saved, incomplete: true, withoutLogs: false } }
  }

  /** What is erased with something, and the notes from elsewhere that came from it. */
  private partsOf(id: string) {
    const project = this.projects().find((one) => one.id === id)?.name
    const sessions = this.memory.sessions.filter(
      (session) => session.id === id || session.project === project,
    )
    const said = new Set(sessions.flatMap((session) => session.talk.map((message) => message.id)))
    const isPart = (note: StoredNote) => note.id === id || (project !== undefined && note.project === project)
    const notes = this.memory.notes.filter(isPart)
    const taken = this.memory.notes.filter((note) => !isPart(note) && said.has(note.source ?? ""))
    return { sessions, notes, taken }
  }

  private erase(id: string, withNotes: boolean, state?: unknown) {
    if (state !== undefined && state !== this.toll(id).state)
      throw new Refusal("What goes changed while you were asked, so nothing was erased. Look again")
    const { sessions, notes, taken } = this.partsOf(id)
    const gone = new Set(withNotes ? [...notes, ...taken] : notes)
    const names = this.names()
    this.memory.notes = this.memory.notes.filter((note) => !gone.has(note))
    const before = this.memory.sessions.length
    this.memory.sessions = this.memory.sessions.filter((session) => !sessions.includes(session))
    this.seen -= before - this.memory.sessions.length
    // Of a forgotten project of which nothing is left, what comes next is remembered again.
    const left = new Set(this.names())
    for (const name of names) if (!left.has(name)) this.hiddenProjects.delete(name)
    this.tell("memory")
    return {}
  }

  private agent(id: string) {
    const agent = this.agents.find((one) => one.id === id)
    if (!agent) throw new Refusal(`There is no agent called ${id}`, null, 404)
    return agent
  }

  private readAgent(id: string, read: boolean) {
    this.agent(id).read = read
    this.tell("agents")
    return this.state()
  }

  private connect(id: string, connected: boolean) {
    this.agent(id).connected = connected
    this.tell("agents")
    return this.state()
  }

  private changeModels(on: boolean) {
    this.models = { ...this.models, state: on ? "downloading" : "off", done: 0, error: null, next: null }
    const step = () => {
      if (this.models.state !== "downloading") return
      const done = Math.min(MODEL_BYTES, this.models.done + MODEL_BYTES / 12)
      this.models = { ...this.models, done, state: done === MODEL_BYTES ? "ready" : "downloading" }
      this.tell("models")
      this.later(400, step)
    }
    if (on) this.later(400, step)
    this.tell("models")
    return {}
  }

  // Sharing

  private share(method: string, [what, id]: string[], query: Query, body: Body): unknown {
    const at = `${method} ${what ?? ""}`.trim()
    if (at === "GET") return { sharing: this.sharing, offers: this.offers(), pairing: this.pairing }
    if (at === "GET pairing") return this.pairing
    if (at === "POST routes") return this.addRoute(body.kind as RouteKind, body)
    if (at === "DELETE routes") {
      const gone = this.sharing.routes.find((route) => route.id === id)
      if (!gone) throw new Refusal(`There is nothing with the id ${id}`, null, 404)
      // One that is only full can still be read.
      const isSilent = gone.error && !gone.error.text.endsWith("is full.")
      if (isSilent && query.get("anyway") !== "true") throw unread(gone.label)
      const routes = this.sharing.routes.filter((route) => route !== gone)
      this.changeSharing({ routes, on: routes.length > 0 })
      return { stays: STAYS[gone.kind] }
    }
    if (at === "POST now") return this.shareNow()
    if (at === "POST recovery") {
      const { owner, hasWords } = this.sharing
      if (!owner)
        throw new Refusal("Only the owner can do this.", "Open Vixi Memory on the owner's computer.")
      if (!hasWords) throw new Refusal("Sharing stopped.", "Choose where to share.")
      if (id !== "saved") return { words: this.words }
      return this.changeSharing({ recoverySaved: true, wordsWait: false })
    }
    if (at === "DELETE computers") {
      this.changeSharing({ computers: this.sharing.computers.filter((computer) => computer.id !== id) })
      const isLost = query.get("have") === "false"
      return { signOut: isLost ? this.sharing.routes.map(({ label }) => label) : [] }
    }
    if (at === "POST former") {
      return this.changeSharing({ former: this.sharing.former.filter((one) => one.id !== body.id) })
    }
    if (at === "POST owner") return this.allowOwner(yesOrNo(body, "accept"))
    if (at === "POST check") return checkWords(String(body.words))
    if (at === "POST invite") return this.invite()
    if (at === "POST join") return this.join(String(body.code), body)
    if (at === "POST recover") return this.recover(String(body.words), body)
    if (at === "POST answer") return this.answer(yesOrNo(body, "same"))
    throw new Refusal(`There is nothing at sharing/${what}`, null, 404)
  }

  private changeSharing(change: Partial<Sharing>) {
    this.sharing = { ...this.sharing, ...change }
    this.tell("sharing")
    return {}
  }

  private allowOwner(accept: boolean) {
    if (!accept) {
      const text =
        "You did not accept the new owner. Sharing stopped. What this computer had is still here. Whoever took over has your recovery words and can read what was shared. Start anew in another place, and add your other computers there."
      return this.changeSharing({
        on: false,
        hasWords: false,
        newOwner: null,
        stopped: "declined",
        problems: [text],
      })
    }
    const next = this.sharing.newOwner?.known ? MINI : STRANGER
    const others = this.sharing.computers
      .filter((one) => one.id !== next.id)
      .map((one) => ({ ...one, owner: false }))
    const owner = { ...next, you: false, owner: true, seen: now() }
    return this.changeSharing({ newOwner: null, computers: [...others, owner] })
  }

  private addRoute(kind: RouteKind, body: Body) {
    const label = this.check(kind, body)
    if (this.sharing.on && this.sharing.routes.some((route) => route.label === label)) {
      throw new Refusal(`This is the same place as ${label}.`, "Choose another place.")
    }
    const stays = this.sharing.stopped ? [STAYS[kind] ?? []].flat() : []
    const you = { ...this.computer, you: true, owner: true, seen: now() }
    // After sharing stopped, this computer starts anew.
    if (!this.sharing.on)
      this.sharing = { ...notShared(), on: true, owner: true, hasWords: true, computers: [you] }
    this.changeSharing({
      routes: [
        ...this.sharing.routes,
        { id: `route-${label}`, kind, label, ok: now(), error: null, busy: false, by: null, only: [] },
      ],
      known: this.sharing.known.filter((way) => way.kind !== kind),
    })
    return { stays }
  }

  /** Tries a place out, as the program does, and says what it is called. */
  private check(kind: RouteKind, { value, s3 }: Body) {
    const bucket = s3 as Bucket | undefined
    if (bucket && !isSafe(bucket.endpoint)) {
      const help = "Use an address that begins with https://."
      throw new Refusal("The way to this storage server is not encrypted.", help)
    }
    if (kind === "folder" && !isWhole(String(value))) {
      const help = "Connect the disk, or start the program that brings the folder here."
      throw new Refusal(`The folder ${value} is not there.`, help)
    }
    if (
      kind === "git" &&
      value &&
      !/^((https|ssh):\/\/[^:/]|[\w.-]{2,}(@[\w.-]+)?:[^:/])/.test(String(value))
    ) {
      throw new Refusal("This is not the address of a repository.", "It begins with https:// or git@.")
    }
    const offer = this.offers().find((one) => one.kind === kind)!
    if (bucket) return `${bucket.bucket} at ${bucket.endpoint.replace(/^https?:\/\//, "")}`
    return offer.choices.find((choice) => choice.value === value)?.label ?? String(value ?? offer.label)
  }

  /** First only looks. With `sure` this computer becomes the owner, and there are new words. */
  private recover(words: string, body: Body) {
    if (words !== WORDS) {
      const help = "They may have been replaced by newer ones. Check the order of all 24 words."
      throw new Refusal("These words open nothing.", help, 400, "words")
    }
    const isMember = this.sharing.on
    const isTwo = this.scenario === "stopped"
    // The made-up memory is on GitHub, except where there is no git.
    if (!isMember && body.kind !== (isTwo ? "folder" : "git")) {
      this.check(body.kind as RouteKind, body)
      throw new Refusal(
        "These words open nothing there.",
        "Check the words and the place. New words work only where your computers have shared since.",
      )
    }
    const { sessions, notes } = madeUpMemory()
    const before = now() - 3 * 24 * 60 * MINUTE
    const two = isTwo ? twoMemories() : []
    const computers = isMember
      ? this.sharing.computers
      : two.length
        ? (two.find(({ vault }) => vault === body.vault)?.computers ?? two[0].computers)
        : [PRO, AIR].map((one, i) => ({ ...one, you: false, owner: i === 0, seen: before }))
    if (body.sure !== true) {
      const lost: Lost = {
        vault: "vault",
        computers,
        sessions: sessions.length,
        notes: notes.length,
        missing: [],
      }
      return { found: isTwo ? two : [lost] }
    }
    const kept = computers
      .filter(({ id }) => (body.keep as string[]).includes(id))
      .map((one) => ({ ...one, you: false, owner: false, waits: true }))
    const you = { ...this.computer, you: true, owner: true, seen: now() }
    if (!isMember) {
      this.memory = madeUpMemory()
      this.seen = sessions.length
      this.sharing = notShared()
      this.addRoute(body.kind as RouteKind, body)
    }
    this.words = NEW_WORDS
    const owner = { owner: true, hasWords: true, wordsWait: true, newOwner: null }
    this.changeSharing({ ...owner, computers: [you, ...kept] })
    this.tell("memory")
    return { words: NEW_WORDS, stays: isTwo ? [STAYS.folder!] : [] }
  }

  private offers() {
    if (this.scenario === "stopped") return fewWays(offers())
    return this.scenario === "fresh" || this.scenario === "empty" ? offersOfNothing() : offers()
  }

  private shareNow() {
    this.changeSharing({ routes: this.sharing.routes.map((route) => ({ ...route, busy: true })) })
    this.later(900, () =>
      this.changeSharing({
        routes: this.sharing.routes.map((route) => ({ ...route, busy: false, ok: now(), error: null })),
      }),
    )
    return {}
  }

  // Pairing. A code from one window works in another. With the ticket `pair` it waits for that second window, and
  // otherwise a made-up Mac mini answers after a few seconds.

  private pair(change: Partial<Pairing>) {
    this.pairing = { ...this.pairing, ...change }
    this.tell("sharing")
    return this.pairing
  }

  private invite() {
    if (!this.sharing.on) throw new Refusal("Sharing stopped.", "Choose where to share.")
    if (this.sharing.wordsWait) {
      throw new Refusal(
        "Write down the new recovery words first. Sharing goes on after that.",
        "They are in the window under Settings, Computers.",
      )
    }
    this.partner = null
    this.agreed = false
    const code = `vixi-memory1-${randomBytes(36).toString("base64url")}`
    invitations.set(code, this)
    if (this.scenario === "pair")
      return this.pair({ ...NO_PAIRING, role: "owner", stage: "waiting", code, expires: soon() })
    this.later(4000, () => {
      if (this.pairing.code !== code || this.pairing.stage !== "waiting") return
      const replaces = this.sharing.computers.find(({ id }) => id === MINI.id)?.name ?? null
      this.pair({ stage: "compare", numbers: threeNumbers(), replaces })
    })
    return this.pair({ ...NO_PAIRING, role: "owner", stage: "waiting", code, expires: soon() })
  }

  private join(given: string, { value, s3, anyway }: Body) {
    // A long code may be broken into lines on its way.
    const code = given.replace(/\s/g, "")
    if (!/^(vixi-memory|nightbook)1-[\w-]{20,}$/.test(code)) {
      throw new Refusal(
        "This is not a whole code.",
        "Copy it again on the other computer, from the beginning to the end.",
      )
    }
    if (code === CODES.folder && !isWhole(String(value ?? ""))) {
      const help = "Wait until it is there, or write down where it is on this computer."
      throw new Refusal(
        "The shared folder (/Volumes/Shared) has not reached this computer.",
        help,
        400,
        "folder",
      )
    }
    if (code === CODES.bucket && !s3) {
      const text = "The bucket vixi-memory at https://storage.example needs a key."
      throw new Refusal(text, "Enter a key for it, then try again.", 400, "key")
    }
    if (code === CODES.unread && anyway !== true) throw unread("iCloud Drive")
    const other = invitations.get(code)
    invitations.delete(code)
    if (!other && !Object.values(CODES).includes(code)) {
      throw new Refusal("This code was used already or is too old.", "Get a new one on the other computer.")
    }
    this.partner = other ?? null
    this.agreed = false
    this.pair({ ...NO_PAIRING, role: "new", stage: "waiting" })
    this.later(1200, () => {
      const numbers = threeNumbers()
      this.pair({ stage: "compare", numbers, other: other?.computer.name ?? PRO.name })
      if (!other) return
      other.partner = this
      const replaces = other.sharing.computers.find(({ id }) => id === this.computer.id)?.name ?? null
      other.pair({ stage: "compare", numbers, replaces })
    })
    return this.pairing
  }

  private answer(same: boolean) {
    if (!same) {
      // Both said yes.
      if (this.agreed && (this.partner?.agreed ?? true)) {
        throw this.pairing.role === "owner"
          ? new Refusal("Too late, the other computer is added.", "Remove it in the list of computers.")
          : new Refusal("Too late, this computer is added.", "Remove it on the owner's computer.")
      }
      const differ =
        "You said no, so nothing was shared. If the numbers differ, somebody may have changed the code on its way. Make a new code to try again."
      if (this.pairing.stage === "compare") this.pair({ stage: "failed", error: differ })
      else this.giveUp("Stopped here.")
      this.partner?.giveUp("The other computer stopped.")
      return {}
    }
    this.agreed = true
    this.pair({ stage: "finishing" })
    const { partner } = this
    if (partner && !partner.agreed) return {}
    // The name of the new computer comes with its yes.
    for (const world of [this, partner]) {
      if (world?.pairing.role === "owner") world.pair({ other: (world.partner?.computer ?? MINI).name })
    }
    this.later(1100, () => {
      for (const world of [this, partner]) world?.finishPairing()
    })
    return {}
  }

  /** After its yes the new computer does not know whether it is in the list already. */
  private giveUp(who: string) {
    const rest =
      this.pairing.role === "new" && this.agreed
        ? "If the other computer lists this one already, remove it there."
        : "Nothing was shared. Make a new code to try again."
    this.agreed = false
    this.pair({ stage: "failed", error: `${who} ${rest}` })
  }

  private finishPairing() {
    const other = this.partner
    const stays =
      this.pairing.role === "new" && this.sharing.on
        ? this.sharing.routes.flatMap(({ kind }) => STAYS[kind] ?? [])
        : []
    if (this.pairing.role === "new") {
      this.memory = other ? other.memory : madeUpMemory()
      this.seen = this.memory.sessions.length
      const computers = (other?.sharing.computers ?? sharedWithAir(false).computers).map((one) => ({
        ...one,
        you: false,
      }))
      this.sharing = {
        ...(other?.sharing ?? sharedWithAir(false)),
        owner: false,
        hasWords: false,
        computers: [
          ...computers.filter((one) => one.id !== this.computer.id),
          { ...this.computer, you: true, owner: false, seen: now() },
        ],
      }
    } else {
      const joined = { ...(other?.computer ?? MINI), you: false, owner: false, seen: now() }
      this.sharing = {
        ...this.sharing,
        computers: [...this.sharing.computers.filter((one) => one.id !== joined.id), joined],
      }
    }
    this.pair({ stage: "done", stays })
    this.tell("memory")
  }
}

const invitations = new Map<string, World>()

/** Asked before a computer leaves a place where something cannot be read. */
const unread = (label: string) =>
  new Refusal(
    `${label} does not answer. What is new there may be missing here.`,
    "Try again in a while, or go on without them.",
    400,
    "anyway",
  )

/** Accepted without a second window, for tests of the new computer alone. Three of them ask for something first. */
export const CODES = {
  plain: `vixi-memory1-${"demo".repeat(8)}`,
  folder: `vixi-memory1-${"folder".repeat(6)}`,
  bucket: `vixi-memory1-${"bucket".repeat(6)}`,
  unread: `vixi-memory1-${"unread".repeat(6)}`,
}

function yesOrNo(body: Body, name: string) {
  const said = body[name]
  if (typeof said !== "boolean") throw new Refusal(`Say true or false in ${name}`)
  return said
}

const soon = () => now() + 10 * MINUTE

function threeNumbers(): [string, string, string] {
  const number = () => String(1000 + (randomBytes(2).readUInt16BE() % 8192))
  return [number(), number(), number()]
}

function titleOf(text: string) {
  const title = text.trim().replace(/\.$/, "")
  if (!title) throw new Refusal("Write a title first")
  if ([...title].length > TITLE) throw new Refusal(`A title has at most ${TITLE} characters`)
  return title
}

/** What is forgotten only the person still sees. */
const maySee =
  (query: Query) =>
  ({ hidden }: { hidden: boolean }) =>
    !(hidden && query.get("viewer") === "agent")

const isHiddenAsked = (query: Query) => query.get("hidden") === "true"

const isWhole = (folder: string) => /^(~\/|\/)/.test(folder)

/** On this computer or at home nobody listens. */
const isSafe = (address: string) =>
  !address.includes("://") ||
  address.startsWith("https://") ||
  /^http:\/\/(localhost|127\.|10\.|192\.168\.|[\w-]+\.local)/.test(address)

/** A line as search shows it, without the signs of Markdown. */
const unmarked = (line: string) =>
  line
    .replace(/^[# ]+/, "")
    .replace(/^[-*] /, "")
    .replace(/\*\*|`/g, "")

function plain({ talk: _, ...session }: StoredSession): Session {
  return session
}

function page<T>(items: T[], query: Query, time: (item: T) => number) {
  const before = Number(query.get("before") ?? Infinity)
  const limit = Number(query.get("limit") ?? 50)
  const rest = items.filter((item) => time(item) < before)
  // The next page begins before the last time, so all of that time belong to this one.
  const last = rest[limit - 1]
  const end = last ? rest.findLastIndex((item) => time(item) === time(last)) + 1 : rest.length
  return { items: rest.slice(0, end), more: rest.length > end }
}

function makeAgents(connected: boolean, bare: boolean): Agent[] {
  const unread = ["claude-desktop", "cursor"]
  const agent = (id: string, name: string, installed: boolean, note: string | null = null): Agent => ({
    id,
    name,
    installed,
    connected: connected && installed && !unread.includes(id),
    sessions: 0,
    note,
    read: unread.includes(id) ? null : true,
  })
  return [
    agent("claude", "Claude Code", true),
    agent("claude-desktop", "Claude Desktop", !bare, "It can use the memory. Its own chats are not read."),
    agent("codex", "Codex", !bare, "Also in the ChatGPT desktop app."),
    agent(
      "antigravity",
      "Antigravity",
      !bare,
      "This is for Antigravity by itself. In T3 Code, add Vixi Memory under Settings, Tools.",
    ),
    agent("opencode", "OpenCode", !bare),
    agent("cursor", "Cursor", !bare, "It can use the memory. Its own chats are not read."),
    agent("gemini", "Gemini CLI", false),
    agent("pi", "Pi", false),
  ]
}

function notShared(): Sharing {
  return {
    on: false,
    owner: false,
    computers: [],
    routes: [],
    hasWords: false,
    recoverySaved: false,
    problems: [],
    known: [],
    former: [],
    removed: [],
    newOwner: null,
    wordsWait: false,
    stopped: null,
  }
}

function sharedWithAir(trouble: boolean): Sharing {
  const git: SharingRoute = {
    id: "route-git",
    kind: "git",
    label: "GitHub",
    ok: now() - 3 * MINUTE,
    error: null,
    busy: false,
    by: null,
    only: [],
  }
  const folder: SharingRoute = {
    ...git,
    id: "route-folder",
    kind: "folder",
    label: "iCloud Drive",
    ok: now() - 26 * 60 * MINUTE,
    by: AIR.name,
    only: [],
  }
  return {
    ...notShared(),
    on: true,
    owner: true,
    computers: [
      { ...PRO, you: true, owner: true, seen: now() },
      { ...AIR, you: false, owner: false, seen: now() - 41 * MINUTE },
    ],
    known: trouble ? [THEIR_BUCKET] : [],
    former: trouble ? [LEFT_BEHIND] : [],
    routes: trouble
      ? [
          git,
          {
            ...folder,
            error: {
              text: "iCloud Drive is full.",
              help: "Make some room, or stop using it. GitHub still works.",
              needs: null,
            },
          },
        ]
      : [git],
    hasWords: true,
    recoverySaved: false,
    problems: trouble
      ? [
          "MacBook Air may still have what you erased last. It is erased there too as soon as MacBook Air shares here again.",
        ]
      : [],
  }
}

/** This computer is one of three, and does not go by the new owner before the person says yes. */
function takenOver(sharing: Sharing, newOwner: Sharing["newOwner"]): Sharing {
  const others = [PRO, MINI].map((one) => ({
    ...one,
    you: false,
    owner: one === PRO,
    seen: now() - 12 * MINUTE,
  }))
  return {
    ...sharing,
    owner: false,
    hasWords: false,
    computers: [{ ...AIR, you: true, owner: false, seen: now() }, ...others],
    newOwner,
  }
}

const THEIR_BUCKET: KnownWay = {
  kind: "s3",
  label: "vixi-memory at storage.example",
  computer: AIR.name,
  endpoint: "https://storage.example",
  region: "auto",
  bucket: "vixi-memory",
}

const LEFT_BEHIND: Former = {
  id: "computer-old",
  name: "ThinkPad",
  had: false,
  notes: 14,
  sessions: 3,
  erasures: 1,
  files: 2,
}

/** Where the files stay. On the tailnet they are only on the computers themselves. */
const STAYS: Record<RouteKind, string | null> = {
  git: "github.com/maralind/vixi-memory-vault, branches nightbook/7f3a9c21",
  folder: "/Users/mara/Library/Mobile Documents/com~apple~CloudDocs/Vixi Memory/7f3a9c21",
  tailscale: null,
  s3: "vixi-memory at storage.example, under nightbook/7f3a9c21",
}

function checkWords(words: string) {
  const wrong = words.split(" ").find((word) => !WORDS.includes(word) && !NEW_WORDS.includes(word))
  if (wrong === undefined) return {}
  throw new Refusal(`“${wrong}” is not one of the recovery words.`, "Check how it is spelled.", 400, "words")
}

function offers(): Offer[] {
  return [
    {
      kind: "git",
      ready: true,
      label: "GitHub",
      detail: "Signed in as maralind",
      help: null,
      choices: [],
    },
    {
      kind: "folder",
      ready: true,
      label: "A folder",
      detail: "iCloud Drive, Dropbox",
      help: null,
      choices: [
        { label: "iCloud Drive", value: "/Users/mara/Library/Mobile Documents/com~apple~CloudDocs" },
        { label: "Dropbox", value: "/Users/mara/Dropbox" },
      ],
    },
    {
      kind: "tailscale",
      ready: true,
      label: "Tailscale",
      detail: "This computer is mara-pro",
      help: null,
      choices: [
        { label: "mara-air", value: "100.64.0.2" },
        { label: "mara-mini", value: "100.64.0.3" },
      ],
    },
    {
      kind: "s3",
      ready: true,
      label: "A bucket",
      detail: "Storage online, such as Cloudflare R2, Backblaze B2, MinIO or AWS S3",
      help: null,
      choices: [],
    },
  ]
}

/** A computer that has none of it yet. */
function offersOfNothing(): Offer[] {
  const [git, folder, tailscale, bucket] = offers()
  return [
    {
      ...git,
      ready: false,
      detail: "Not signed in",
      help: "Install `gh` from cli.github.com, or give the address of any private git repository.",
    },
    { ...folder, detail: "One that both computers can open, such as on a shared drive", choices: [] },
    {
      ...tailscale,
      ready: false,
      detail: "Tailscale is not installed.",
      help: "Get it from tailscale.com.",
      choices: [],
    },
    bucket,
  ]
}

export const WORDS =
  "harbour velvet lantern orbit maple quiet copper island thunder pencil meadow glacier ribbon candle forest anchor pepper window marble falcon garden silver compass winter"
const NEW_WORDS =
  "saddle river ginger tunnel piano cotton beacon walnut ferry mirror pebble summit teapot willow cinder orchid paddle quartz ripple shelter thimble umbrella violet yonder"
