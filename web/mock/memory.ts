import { now as clock } from "./clock"
import { createHash } from "node:crypto"
import type { Message, Note, Session } from "../src/api/types.ts"
import { seeded } from "../src/sky/seeded.ts"
import { CONFLICT, NOTES, PROJECTS, type Seed } from "./notes.ts"
import { SENTENCES, SUBJECTS } from "./subjects.ts"
import { talk, VERBS, type Line } from "./talk.ts"

const DAY = 86_400_000
const MINUTE = 60_000

export const PRO = { id: "computer-pro", name: "MacBook Pro", waits: false }
export const AIR = { id: "computer-air", name: "MacBook Air", waits: false }
export const MINI = { id: "computer-mini", name: "Mac mini", waits: false }
/** No other computer has heard of this one. */
export const STRANGER = { id: "computer-stranger", name: "Mac", waits: false }

export type StoredSession = Session & { talk: Message[] }
export type StoredNote = Omit<Note, "replacedBy" | "conflictsWith" | "replaces"> & { replaces: string[] }
export type Memory = { sessions: StoredSession[]; notes: StoredNote[] }

export const idOf = (text: string) => createHash("sha256").update(text).digest("hex").slice(0, 26)
export const projectId = (name: string) => idOf(`project ${name}`)
const repository = (name: string) => (name === "scratch" ? name : `github.com/maralind/${name}`)

const unquoted = (said: string) => said.replace(/[[\]]/g, "")
const quoted = (said: string) => /\[(.+?)\]/.exec(said)![1]
const capital = (text: string) => text[0].toUpperCase() + text.slice(1)

/** 12 projects, 500 sessions and 60 notes, the same every time apart from the dates, which end today. */
export function madeUpMemory(now = clock()): Memory {
  const random = seeded("nightbook demo")
  const seeds = [...NOTES, ...CONFLICT.sides]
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
  const shared = { about: seed.about, project, computer, hidden: false, used: null }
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

/** Some notes are found often, some long ago, and some never. */
function usesOf({ text, confirmed, days }: Seed, now: number) {
  const random = seeded(text)
  const times = confirmed === false ? 0 : Math.floor(30 * random() ** 2.5)
  return times ? { times, at: now - Math.min(days, 80 * random() ** 2) * DAY } : null
}

/** A memory far larger than anybody's, to see that the map stays smooth. */
export function hugeMemory(notes: number, now = clock()): Memory {
  const memory = madeUpMemory(now)
  const like = memory.notes.filter((note) => note.confirmed)
  const subjects = Object.entries(SUBJECTS).flatMap(([project, names]) =>
    names.split(", ").map((name) => ({ name, project, most: 3 + seeded(name)() * (SENTENCES.length - 3) })),
  )
  const more = SENTENCES.flatMap((say, round) =>
    subjects
      .filter(({ most }) => round < most)
      .map(({ name, project }) => ({ text: say(name), name, project })),
  )
  const made = more.slice(0, notes).map(({ text, name, project }, i): StoredNote => ({
    ...like[i % like.length],
    id: idOf(`more ${text}`),
    text,
    about: [name],
    project: repository(project),
    quote: null,
    source: null,
    made: now - (400 + i) * 3_600_000,
    replaces: [],
  }))
  return { ...memory, notes: [...memory.notes, ...made] }
}
