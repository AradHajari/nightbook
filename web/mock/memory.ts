import { now as clock } from "./clock.ts"
import { createHash } from "node:crypto"
import type { Message, Note, Session } from "../src/api/types.ts"
import { ALL, CONFLICT, PROJECTS, type Seed } from "./notes.ts"
import { seeded } from "./seeded.ts"
import { CORNERS, SENTENCES, SUBJECTS } from "./subjects.ts"
import { talk, VERBS, type Line } from "./talk.ts"

const DAY = 86_400_000
const MINUTE = 60_000

export const PRO = { id: "computer-pro", name: "MacBook Pro", waits: false, old: false }
export const AIR = { id: "computer-air", name: "MacBook Air", waits: false, old: false }
export const MINI = { id: "computer-mini", name: "Mac mini", waits: false, old: false }
/** No other computer has heard of this one. */
export const STRANGER = { id: "computer-stranger", name: "Mac", waits: false, old: false }

export type StoredSession = Session & { talk: Message[] }
export type StoredNote = Omit<
  Note,
  | "replacedBy"
  | "conflictsWith"
  | "replaces"
  | "heard"
  | "title"
  | "place"
  | "placed"
  | "strength"
  | "was"
  | "changed"
> & { title: string | null; place: string[] | null; was?: string[]; changed?: string; replaces: string[] }
export type Memory = { sessions: StoredSession[]; notes: StoredNote[] }

export const idOf = (text: string) => createHash("sha256").update(text).digest("hex").slice(0, 26)
export const projectId = (name: string) => idOf(`project ${name}`)
const repository = (name: string) => (name === "scratch" ? name : `github.com/maralind/${name}`)

const unquoted = (said: string) => said.replace(/[[\]]/g, "")
const quoted = (said: string) => /\[(.+?)\]/.exec(said)![1]
const capital = (text: string) => text[0].toUpperCase() + text.slice(1)

/** 500 sessions and some 100 memories, the same every time apart from the dates, which end today. */
export function madeUpMemory(now = clock()): Memory {
  const random = seeded("vixi-memory demo")
  const seeds = [...ALL, ...CONFLICT.sides]
  const sessions = PROJECTS.flatMap(([project, number, topics], order) => {
    const waiting = seeds
      .filter((seed) => seed.project === project && seed.said)
      .sort((a, b) => a.days - b.days)
    // Notes that hold everywhere were said somewhere too: in the largest project.
    if (order === 0) waiting.push(...seeds.filter((seed) => seed.project === null && seed.said))
    waiting.sort((a, b) => a.days - b.days)
    return makeSessions(repository(project), number, topics, waiting, order, random, now)
  })
  const notes = seeds.flatMap((seed) => makeNotes(seed, sessions, now))
  const { old } = CONFLICT
  const replaced = makeNotes({ ...old, agent: "claude" }, sessions, now)[0]
  for (const side of CONFLICT.sides) notes.find((note) => note.text === side.text)!.replaces = [replaced.id]
  return { sessions, notes: [...notes, replaced] }
}

function makeSessions(
  project: string,
  number: number,
  topics: string[],
  waiting: Seed[],
  order: number,
  random: () => number,
  now: number,
): StoredSession[] {
  const titles = VERBS.flatMap((verb) => topics.map((topic) => [`${verb} ${topic}`, topic])).sort(
    () => random() - 0.5,
  )
  const span = 330 - order * 12
  const quiet = [0, 0, 3, 8, 2, 14, 30, 20, 45, 6, 130, 60][order]
  // More work lately than long ago, with some of it on the days the notes were saved.
  const days = Array.from({ length: number }, () => quiet + (span - quiet) * random() ** 1.6)
  waiting.forEach((seed, i) => (days[i] = seed.days))
  return days
    .map((ago, i) => {
      const [title, topic] = titles[i % titles.length]
      const seed: Seed | undefined = waiting[i]
      const extra: Line[][] = seed
        ? [
            [
              ["person", unquoted(seed.said!)],
              ["agent", seed.answer!],
            ],
          ]
        : []
      const lines = talk(topic, random, extra)
      const agent =
        seed?.agent ??
        (random() < 0.68 ? "claude" : random() < 0.85 ? "codex" : i % 3 ? "opencode" : "antigravity")
      const started =
        now - ago * DAY - (4 + lines.length) * 4 * MINUTE - random() * 5 * 60 * MINUTE * Math.min(1, ago)
      const session = idOf(`${project} ${title} ${i}`)
      let said = started
      const messages: Message[] = lines.map(([who, text], n) => {
        said += (0.5 + random() * 4) * MINUTE
        return { id: idOf(`${session} ${n}`), session, who, said: Math.round(said), text, hidden: false }
      })
      return {
        id: session,
        agent,
        native: session.slice(0, 12),
        project,
        title: capital(title),
        started: Math.round(started),
        last: messages.at(-1)!.said,
        messages: messages.length,
        computer: seed?.computer === "air" || random() < 0.2 ? AIR.id : PRO.id,
        hidden: false,
        talk: messages,
      }
    })
    .sort((a, b) => b.started - a.started)
}

/** A note and the ones it replaced. */
function makeNotes(seed: Seed, sessions: StoredSession[], now: number): StoredNote[] {
  const project = seed.project && repository(seed.project)
  const words = seed.said && unquoted(seed.said)
  const source = words
    ? sessions.flatMap((session) => session.talk).find((message) => message.text === words)
    : undefined
  const computer = seed.computer === "air" ? AIR.id : PRO.id
  const { about, title = null, place = null } = seed
  const shared = { title, place, about, project, computer, hidden: false, used: null }
  const earlier = (seed.before ?? []).map((old) => ({
    ...shared,
    id: idOf(`note ${old.text}`),
    text: old.text,
    quote: null,
    source: null,
    agent: "claude",
    made: now - old.days * DAY,
    confirmed: true,
    accepted: false,
    replaces: [] as string[],
  }))
  earlier.forEach((note, i) => (note.replaces = earlier[i + 1] ? [earlier[i + 1].id] : []))
  const note: StoredNote = {
    ...shared,
    id: idOf(`note ${seed.text}`),
    text: seed.text,
    quote: seed.said ? quoted(seed.said) : null,
    source: source?.id ?? null,
    agent: seed.agent ?? null,
    made: source ? source.said + MINUTE : now - seed.days * DAY,
    confirmed: seed.confirmed ?? true,
    accepted: seed.accepted ?? false,
    used: usesOf(seed, now),
    replaces: earlier[0] ? [earlier[0].id] : [],
  }
  return [note, ...earlier]
}

/** Some are used often, some long ago, and some never. */
function usesOf({ text, confirmed, days, used }: Seed, now: number) {
  const random = seeded(text)
  const some = confirmed === false ? 0 : Math.floor(16 * random() ** 3)
  const times = used ?? some
  return times ? { times, at: now - Math.min(days, 80 * random() ** 2) * DAY } : null
}

/** What the program works out from the uses, their age and the approval. */
export function strengthOf({ used, made, confirmed }: StoredNote, now = clock()) {
  const fresh = (at: number) => 0.5 ** ((now - at) / DAY / 60)
  const uses = used ? 0.1 + 0.5 * Math.min(1, Math.log2(1 + used.times) / 4.5) : 0
  const strength = used ? uses + 0.35 * fresh(used.at) : 0.3 * fresh(made)
  return Math.round(100 * Math.min(1, strength + (confirmed ? 0.05 : 0))) / 100
}

function allSubjects(isDeep: boolean) {
  const lists = Object.entries(SUBJECTS).map(([place, names]) => {
    const words = names.split(", ")
    const flat = words.map((name) => ({ name, place: [...place.split("/"), capital(name)] }))
    if (!isDeep || place.includes("/")) return flat
    const deep = CORNERS.flatMap((corner) =>
      flat.map((one) => ({ name: `${one.name} ${corner}`, place: [...one.place, capital(corner)] })),
    )
    return [...flat, ...deep]
  })
  const longest = Math.max(...lists.map((list) => list.length))
  return Array.from({ length: longest }, (_, i) => lists.flatMap((list) => list[i] ?? [])).flat()
}

/** So many memories, made up from a few sentences when Mara has not enough. */
export function memoryOf(number: number, now = clock()): Memory {
  const memory = madeUpMemory(now)
  const replaced = new Set(memory.notes.flatMap((note) => note.replaces))
  const [old, live] = [
    memory.notes.filter((note) => replaced.has(note.id)),
    memory.notes.filter((note) => !replaced.has(note.id)),
  ]
  const step = Math.max(1, live.length / number)
  if (step > 1) {
    // Some of each section, and not all of one.
    const some = Array.from({ length: number }, (_, i) => live[Math.floor(i * step)])
    return { ...memory, notes: some.map((note) => ({ ...note, replaces: [] })) }
  }
  const missing = number - live.length
  // A little of everything first, so that a small memory has all sections.
  const subjects = allSubjects(missing > 1800)
    .slice(0, Math.ceil(missing / 8))
    .map((subject) => ({
      ...subject,
      most: 1 + Math.ceil(seeded(subject.name)() ** 1.2 * (SENTENCES.length - 1)),
    }))
  const made = SENTENCES.flatMap(([title, say], round) =>
    subjects
      .filter(({ most }) => round < most)
      .map((subject) => ({ ...subject, title: title(subject.name), text: say(subject.name) })),
  )
    .slice(0, missing)
    .map(({ place, name, title, text }, i): StoredNote => {
      const seed: Seed = { project: null, text, about: [], days: 3 + ((i * 7) % 400), used: undefined }
      const like = live[i % live.length]
      return {
        ...like,
        id: idOf(`more ${text}`),
        title: capital(title),
        text,
        place,
        about: i % 9 ? [] : [subjects[(i * 7) % subjects.length].name],
        project: null,
        quote: null,
        source: null,
        made: now - seed.days * DAY,
        confirmed: like.confirmed || like.accepted || name.length % 2 === 0,
        used: usesOf(seed, now),
        replaces: [],
      }
    })
  return { ...memory, notes: [...live, ...made, ...old] }
}
