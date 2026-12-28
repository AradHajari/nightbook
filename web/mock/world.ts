import { now } from "./clock"
import { NO_PROJECT, titles } from "../src/words"
import { randomBytes } from "node:crypto"
import type {
  Activity,
  Agent,
  Around,
  Bucket,
  Former,
  Hit,
  KnownWay,
  Lost,
  Note,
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
} from "../src/api/types.ts"
import type { Needs } from "../src/api/problem.ts"
import { needsYou } from "../src/needs-you.ts"
import { matchWords, wordsOf } from "../src/search/words.ts"
import {
  AIR,
  hugeMemory,
  idOf,
  madeUpMemory,
  MINI,
  PRO,
  projectId,
  STRANGER,
  type Memory,
  type StoredNote,
  type StoredSession,
} from "./memory.ts"
import { alike } from "./alike.ts"
import { fewWays, manyTroubles, restored, STOPPED, twoMemories } from "./apart.ts"
import { addOdd, THINKPAD } from "./odd.ts"

const MINUTE = 60_000
const MODEL_BYTES = 325_044_860
/** The program takes no longer note. */
const LONGEST = 1000

/** What the ticket in the address asks for: `/#ticket=demo`. */
export type Scenario =
  | "demo"
  | "fresh"
  | "pair"
  | "new"
  | "empty"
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

const DAMAGE = {
  text: "The file with your memory is damaged.",
  help: "`nightbook repair` saves what can still be read, and keeps a copy of the damaged file.",
}

export class Refusal extends Error {
  readonly status: number
  readonly help: string | null
  readonly needs: Needs | null

  constructor(message: string, help: string | null = null, status = 400, needs: Needs | null = null) {
    super(message)
    this.help = help
    this.status = status
    this.needs = needs
  }
}

type Query = { get: (name: string) => string | null }
type Body = Record<string, unknown>

/** A note as `nightbook import` leaves it: it waits, whoever wrote it. */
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

/** One computer with Nightbook on it. Every window that signs in gets its own, so tests never meet. */
export class World {
  readonly scenario: Scenario
  private isBroken: boolean
  readonly computer: { id: string; name: string; waits: boolean }
  private memory: Memory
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

  constructor(scenario: Scenario) {
    this.scenario = scenario
    this.isBroken = scenario === "broken"
    const isNew = scenario === "new"
    this.computer = isNew ? MINI : ["member", "stranger", "restored-member"].includes(scenario) ? AIR : PRO
    this.memory =
      isNew || scenario === "empty"
        ? { sessions: [], notes: [] }
        : scenario === "huge"
          ? hugeMemory(1900)
          : madeUpMemory()
    if (scenario === "brought") this.memory.notes.forEach(bringIn)
    if (scenario === "odd") addOdd(this.memory, now())
    const connected = !["fresh", "new", "empty"].includes(scenario)
    this.seen = scenario === "fresh" ? 0 : this.memory.sessions.length
    this.agents = makeAgents(connected, scenario === "empty")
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
    if (at === "GET map") {
      return { projects: this.projects().filter(maySee(query)), notes: this.live() }
    }
    if (at === "GET notes") return parts[1] ? this.noteStory(parts[1], query) : this.notePage(query)
    if (at === "GET sessions") return parts[1] ? this.conversation(parts[1], query) : this.sessionPage(query)
    if (at === "GET messages") return this.messagePage(query)
    if (at === "GET search") return this.search(query)
    if (at === "GET around") return this.around(query)
    if (at === "POST tool") return this.tool(String(body.name), body.arguments as Body)
    if (at === "POST settings") return this.changeSettings(body)
    if (at === "POST notes") return this.save(body)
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
      version: "0.1.0",
      computer: this.computer,
      counts: {
        projects: this.projects().filter(({ hidden }) => !hidden).length,
        sessions: talks.length,
        messages: said.filter(({ hidden }) => !hidden).length,
        notes: notes.length,
        review: notes.filter(needsYou).length,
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
      folder: "~/.nightbook",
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
    return new Set([
      ...this.sessions.map((session) => session.project),
      ...this.memory.notes.flatMap((note) => note.project ?? []),
    ])
  }

  private projects(): Project[] {
    const alone = new Set(this.memory.notes.flatMap((note) => (note.hidden ? note.id : [])))
    const all = [...this.names()].map((name) => {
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

    return all.map((note) => {
      const hidden = this.isForgotten(note)
      const replacedBy = lastOf(note)?.id ?? null
      const conflictsWith = hidden || replacedBy ? [] : rivals(note).map(({ id }) => id)
      return {
        ...note,
        // One that was approved and still stands is no past.
        replaces: note.replaces.flatMap((id) => {
          const old = byId.get(id)
          return old && !conflictsWith.includes(id) ? { id, text: old.text, made: old.made } : []
        }),
        replacedBy,
        hidden,
        conflictsWith,
        accepted: note.accepted && !note.confirmed && !conflictsWith.length,
      }
    })
  }

  private findNote(id: string) {
    const note = this.notes().find((one) => one.id === id)
    if (!note) throw new Refusal("This note no longer exists", null, 404)
    return note
  }

  private noteStory(id: string, query: Query) {
    const note = this.findNote(id)
    if (!maySee(query)(note)) throw new Refusal("This note no longer exists", null, 404)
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
    const session = this.sessionOf(note)
    const message = session?.talk.find((one) => one.id === note.source) ?? null
    const newer = note.replacedBy ? this.findNote(note.replacedBy) : null
    return { note, newer, history, message, session: session ? plain(session) : null }
  }

  private around(query: Query): Around {
    const isAgent = query.get("viewer") === "agent"
    const isSeen = maySee(query)
    const all = this.notes()
    const ids = (query.get("ids") ?? "").split(",").filter((id) => id.length >= 8)
    const isOne = ({ id }: { id: string }) => ids.some((one) => id.startsWith(one))
    const asSeen = (session: StoredSession) => ({ ...plain(session), hidden: this.isForgotten(session) })
    // Of a message its conversation is shown. Of a forgotten one only the person hears, and only that it is there.
    const messages = this.sessions
      .flatMap((session) => session.talk.map((message) => ({ message, session: asSeen(session) })))
      .filter(({ message, session }) => isOne(message) && isSeen(message) && isSeen(session))
    const isMeant = (session: StoredSession) =>
      isOne(session) || messages.some((one) => !one.message.hidden && one.session.id === session.id)
    const notes = all
      .filter((note) => isOne(note) && isSeen(note))
      .sort((a, b) => ids.indexOf(a.id) - ids.indexOf(b.id))
      .map((note) => {
        const newer = note.replacedBy ? this.findNote(note.replacedBy) : null
        const from = this.sessionOf(newer ?? note)
        return { note, newer, from: from && !from.hidden ? plain(from) : null }
      })
    const sessions = this.sessions.filter(isMeant).map(asSeen).filter(isSeen)

    const places = [...notes.map(({ note }) => note.project), ...sessions.map((session) => session.project)]
    const weight = (place: string | null) => places.filter((one) => one === place).length
    const most = [...places].sort((a, b) => weight(b) - weight(a))[0] ?? null
    const live = this.live()
    const isOutside = most === NO_PROJECT
    const isShared = (name: string) =>
      live.some((note) => note.id !== notes[0].note.id && note.about.includes(name))
    const about = isOutside ? (notes[0]?.note.about ?? []) : []
    const subject = about.find(isShared) ?? about[0] ?? null
    const project = subject === null ? most : null
    const hub = subject ?? (project === null ? "you" : titles(this.projects())(project))
    const isHere = (note: Note) => subject === null && note.project === project
    const here = live.filter(
      (note) => isHere(note) || note.about.some((name) => name.toLowerCase() === hub.toLowerCase()),
    )
    const lit = notes.map(({ note, newer }) => newer ?? note)
    const far = (note: Note) => {
      if (lit[0]?.conflictsWith.includes(note.id)) return 0
      return lit[0]?.about.some((name) => note.about.includes(name)) ? 1 : 2
    }
    const others = here
      .filter((note) => !lit.some(({ id }) => id === note.id))
      .sort((a, b) => far(a) - far(b) || b.made - a.made)
    const near = others.slice(0, Number(query.get("near") ?? 12))
    const [said, from, to] = (query.get("passage") ?? "").split(".")
    const message = sessions.length ? this.messages().find((one) => one.id === said && !one.hidden) : null
    const passage = message && {
      text: message.text.slice(Number(from), Number(to)),
      message: message.id,
      session: message.session,
      who: message.who,
    }
    const place = { project, subject, notes: here.length }
    return {
      notes,
      sessions,
      place,
      near,
      others: others.length,
      messages: messages.map(({ message: { id, text, hidden }, session }) => ({
        id,
        text: titled(text),
        hidden,
        session,
      })),
      projects: this.projectsOf([
        ...notes.flatMap(({ note, newer, from }) => [note, newer ?? note, from ?? note]),
        ...sessions,
        ...messages.map(({ session }) => session),
        ...near,
      ]),
      passage: passage ?? null,
      mayChange: !isAgent,
    }
  }

  /** The projects of these, as the window calls them. */
  private projectsOf(all: { project: string | null }[]) {
    const title = titles(this.projects())
    const names = new Set(all.flatMap(({ project }) => project ?? []))
    return [...names].map((name) => ({ name, title: title(name), hidden: this.hiddenProjects.has(name) }))
  }

  private sessionOf({ source }: { source: string | null }) {
    return this.sessions.find(({ talk }) => talk.some((message) => message.id === source))
  }

  private messages() {
    return this.sessions.flatMap((session) => session.talk)
  }

  /** What the program answers an agent, with what it adds for the card. */
  private tool(name: string, asks: Body) {
    const project = String(asks.project ?? "github.com/maralind/tidemark")
    const did: Activity = {
      id: randomBytes(13).toString("hex"),
      at: now(),
      tool: name as Activity["tool"],
      agent: "claude",
      project,
      query: null,
      weak: false,
      notes: [],
      sessions: [],
      passage: null,
    }
    const answer = (text: string) => ({
      content: [{ type: "text", text }],
      isError: false,
      _meta: { "nightbook/activity": did },
    })
    if (name === "recall") {
      did.query = String(asks.query)
      const { hits } = this.search({ get: (key) => (key === "q" ? did.query : null) })
      const best = hits.filter((hit) => hit.marks.length > 1).slice(0, 12)
      did.notes = best.flatMap((hit) => hit.note?.id ?? []).slice(0, 4)
      for (const note of this.memory.notes) {
        if (did.notes.includes(note.id)) note.used = { times: (note.used?.times ?? 0) + 1, at: did.at }
      }
      did.sessions = [...new Set(best.flatMap((hit) => hit.session?.id ?? []))].slice(0, 5)
      const said = best.find((hit) => hit.kind === "message")
      if (said) {
        const { text } = this.messages().find((message) => message.id === said.id)!
        const words = wordsOf(did.query)
        const value = (sentence: string) => words.filter((word) => matchWords(sentence, [word])).length
        const [sentence] = (text.match(/[^.!?\n]+[.!?]?/g) ?? [text]).sort((a, b) => value(b) - value(a))
        const from = text.indexOf(sentence.trim())
        did.passage = `${said.id}.${from}.${from + sentence.trim().length}`
      }
      const lines = best.map((hit) => `[${hit.id.slice(0, 8)}] ${hit.text}`)
      return answer(lines.length ? lines.join("\n") : "Nothing relevant in 9,000 messages and 60 notes.")
    }
    if (name === "remember") {
      const where = asks.scope === "project" ? project : null
      const known = this.notes().find(
        ({ text, project, hidden }) => text === asks.text && project === where && !hidden,
      )
      did.notes = known ? [known.id] : []
      if (known) return answer(`Already known: [${known.id.slice(0, 8)}] ${known.text}`)
      const saved = this.save({
        text: asks.text,
        about: asks.about,
        project: where,
        replaces: asks.replaces,
        agent: "claude",
      })
      did.notes = [saved.id]
      return answer(`Saved as [${saved.id.slice(0, 8)}].`)
    }
    const id = String(asks.id)
    const note = this.memory.notes.find((one) => one.id === id)
    if (note?.confirmed) {
      const text =
        "The user approved this note, so only they can forget it. Tell them that it is in Nightbook"
      return { content: [{ type: "text", text }], isError: true }
    }
    if (note) did.notes = [id]
    else {
      const isIn = ({ id: session, talk }: StoredSession) =>
        session === id || talk.some((one) => one.id === id)
      did.sessions = this.sessions.filter(isIn).map((one) => one.id)
    }
    this.mark([{ id, field: "hidden", on: true }])
    return answer("Forgotten. The user can bring it back in Nightbook.")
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
    if (words.length) {
      for (const note of this.notes()) {
        if (note.hidden || note.replacedBy) continue
        look(note.text, {
          kind: "note",
          id: note.id,
          note,
          session: null,
          who: null,
          at: note.made,
          project: note.project,
        })
      }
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
  private pretend({ text, project = null, replaces = [], ...did }: Body) {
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
        project: project as string | null,
        agent: "claude",
        computer: this.computer.id,
        made: now(),
        replaces: replaces as string[],
      })
    }
    const nothing = { query: null, weak: false, sessions: [], passage: null }
    const activity = { ...nothing, agent: "claude", notes: text ? [id] : [] }
    const tool = text ? "remember" : "recall"
    this.activity.unshift({
      ...activity,
      at: now(),
      ...did,
      id: randomBytes(13).toString("hex"),
      tool,
      project,
    } as Activity)
    this.tell("activity")
    return { id }
  }

  // Changes the person makes

  private save(body: Body) {
    const text = String(body.text ?? "").trim()
    if (!text) throw new Refusal("Write a sentence first")
    if ([...text].length > LONGEST) throw new Refusal(`A note has at most ${LONGEST} characters`)
    const old = body.replaces ? this.memory.notes.find((note) => note.id === body.replaces) : undefined
    const note: StoredNote = {
      // What an agent saves gets the same place in each picture.
      id: body.agent ? idOf(`${body.project} ${text}`) : randomBytes(13).toString("hex"),
      text,
      about: (body.about ?? []) as string[],
      project: (body.project ?? null) as string | null,
      quote: old?.quote ?? null,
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

  /** All of them or none. */
  private mark(marks: Mark[]) {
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
    const hid = this.forgetRivals(right)
    for (const { id, field, on } of marks) this.markOne(id, field, on)
    this.tell("memory")
    return { hid }
  }

  private markOne(id: string, field: Mark["field"], on: boolean) {
    const project = this.projects().find((one) => one.id === id)
    if (project && on) this.hiddenProjects.add(project.name)
    if (project && !on) this.hiddenProjects.delete(project.name)
    const note = this.memory.notes.find((one) => one.id === id)
    if (note) note[field] = on
    const other = [...this.sessions, ...this.messages()].find((one) => one.id === id)
    if (other) other.hidden = on
  }

  /** Which of the notes that disagree are right was said. The others go, and what they had replaced. */
  private forgetRivals(right: string[]) {
    const line = (id: string) => [id, ...this.memory.notes.find((note) => note.id === id)!.replaces]
    const stays = new Set(right.flatMap(line))
    const rivals = right.flatMap((id) => this.findNote(id).conflictsWith)
    const losing = new Set(rivals.flatMap(line).filter((id) => !stays.has(id)))
    for (const note of this.memory.notes) if (losing.has(note.id)) note.hidden = true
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
    const left = this.names()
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
      if (!owner) throw new Refusal("Only the owner can do this.", "Open Nightbook on the owner's computer.")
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
    const { id, name } = this.sharing.newOwner?.known ? MINI : STRANGER
    const others = this.sharing.computers
      .filter((one) => one.id !== id)
      .map((one) => ({ ...one, owner: false }))
    const owner = { id, name, waits: false, you: false, owner: true, seen: now() }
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
    const code = `nightbook1-${randomBytes(36).toString("base64url")}`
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
    if (!/^nightbook1-[\w-]{20,}$/.test(code)) {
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
      const text = "The bucket nightbook at https://storage.example needs a key."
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
  plain: `nightbook1-${"demo".repeat(8)}`,
  folder: `nightbook1-${"folder".repeat(6)}`,
  bucket: `nightbook1-${"bucket".repeat(6)}`,
  unread: `nightbook1-${"unread".repeat(6)}`,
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

/** The first line of a message as the program cuts it for a list: after a word, unless there are no spaces. */
function titled(text: string) {
  const line = [...(text.split("\n").find((line) => line.trim()) ?? "").trim()]
  if (line.length <= 80) return line.join("")
  const end = line.slice(0, 81).findLastIndex((letter) => /\s/.test(letter))
  const cut = line.slice(0, end > 40 ? end : 80).join("")
  return `${cut.replace(/[ ,;:.]+$/, "")}…`
}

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
  const agent = (id: string, name: string, installed: boolean, note: string | null = null): Agent => ({
    id,
    name,
    installed,
    connected: connected && installed && id !== "cursor",
    sessions: 0,
    note,
    read: id === "cursor" ? null : true,
  })
  return [
    agent("claude", "Claude Code", true),
    agent("codex", "Codex", !bare),
    agent(
      "antigravity",
      "Antigravity",
      !bare,
      "This is for Antigravity by itself. In T3 Code, add Nightbook under Settings, Tools.",
    ),
    agent("opencode", "OpenCode", !bare),
    agent("cursor", "Cursor", !bare, "Cursor can use the memory. Its own conversations are not read yet."),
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
  label: "nightbook at storage.example",
  computer: AIR.name,
  endpoint: "https://storage.example",
  region: "auto",
  bucket: "nightbook",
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
  git: "github.com/maralind/nightbook-vault, branches nightbook/7f3a9c21",
  folder: "/Users/mara/Library/Mobile Documents/com~apple~CloudDocs/Nightbook/7f3a9c21",
  tailscale: null,
  s3: "nightbook at storage.example, under nightbook/7f3a9c21",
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
