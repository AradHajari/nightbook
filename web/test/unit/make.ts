import { seeded } from "../../mock/seeded"
import type { Group, Note, Seen } from "../../src/api/types"
import { ALONE } from "../../src/plan/plan"

let made = 0

/** A memory in a place such as "Projects/Harbour". */
export function note(id: string, place = "Unsorted", more: Partial<Note> = {}): Note {
  return {
    id,
    title: `Title of ${id}`,
    text: `The sentence of ${id}`,
    place: place.split("/"),
    placed: place !== "Unsorted",
    was: null,
    changed: "",
    strength: 0.5,
    about: [],
    project: null,
    quote: null,
    heard: null,
    source: null,
    agent: "claude",
    computer: "one",
    made: ++made,
    confirmed: true,
    accepted: false,
    hidden: false,
    used: null,
    replaces: [],
    replacedBy: null,
    conflictsWith: [],
    ...more,
  }
}

export const range = (n: number) => Array.from({ length: n }, (_, i) => i)

const SECTIONS = ["Projects", "How I work", "Me", "Taste", "People", "Work", "Devices & tools"]

/** So many memories, in topics as a person has them: some with many in them, most with few. Always the same ones. */
export const many = (count: number) =>
  range(count).map((i) => {
    const section = SECTIONS[Math.floor(((i * 37) % 97) ** 1.4 / 87)]
    const topic = Math.floor(((i * 53) % 89) ** 1.5 / 60)
    const inner = i % 5 ? "" : `/Part ${(i * 7) % 3}`
    return note(`n${i}`, `${section}/Topic ${topic}${inner}`, { strength: ((i * 31) % 100) / 100 })
  })

/** A map that somebody could have, however odd: 1 to 1,000 memories, also right in the sections, in any number of topics. */
export function anyMap(seed: number) {
  const chance = seeded(`map ${seed}`)
  const upTo = (most: number) => Math.round(most ** chance())
  const sections = [...SECTIONS, "Unsorted", ...range(12).map((i) => `Own ${i}`)]
  const own = sections.sort(() => chance() - 0.5).slice(0, upTo(sections.length))
  const [topics, parts] = [upTo(60), upTo(12)]
  const [direct, inner, skew] = [chance() ** 2, chance() * 0.8, 1 + 3 * chance()]
  const one = (of: number) => Math.floor(chance() ** skew * of)
  return range(upTo(1000)).map((i) => {
    const place = [own[one(own.length)]]
    if (chance() > direct) place.push(`Topic ${one(topics)}`)
    if (place.length === 2 && chance() < inner) place.push(`Part ${one(parts)}`)
    return note(`n${i}`, place.join("/"))
  })
}

const CROWDED = [
  "Projects/Tidemark",
  "Projects/Tidemark/Charts",
  "Projects/Loopstation",
  "Projects/Fernleaf shop",
  "Projects/Fernleaf shop/Shipping",
  "How I work/Rules",
  "How I work/Writing",
  "How I work/Testing",
  "Work/Reviews",
  "Taste/Quiet screens",
  "Me/Must know",
  "Devices & tools/MacBook Pro",
]
/** Beside those with 10 to 15 memories there are some with few. */
const SMALL = [
  "Projects/Tidemark/Tide data",
  "Projects/Tidemark/Anchor alarm",
  "Projects/Tidemark/Releases",
  "Projects/Tidemark/Watch app",
]
const TITLES = [
  "Wind in knots",
  "Works without a connection",
  "Noor reviews the design",
  "One sentence per line",
  "No releases on Fridays",
  "Old forecasts are grey, with their age",
  "Loops are saved as WAV",
]

/** A crowded map, and a plan with 30 changes in it, 12 of them into a topic in a topic that is new. */
export function crowded(seed: number) {
  const chance = seeded(`crowded ${seed}`)
  const one = <T>(all: T[]) => all[Math.floor(chance() * all.length)]
  const notes = [...CROWDED, ...SMALL].flatMap((place, i) =>
    range(i < CROWDED.length ? 10 + Math.floor(chance() * 6) : 3).map((k) =>
      note(`n${i} ${k}`, place, { title: one(TITLES), strength: chance() }),
    ),
  )
  const mixed = [...notes].sort(() => chance() - 0.5)
  const groups = mixed.slice(0, 30).map((from, n): Group => {
    const { id, title, place, text, about } = from
    const old: Seen = { id, title, place, text, about, state: "approved" }
    const kind = n < 12 || n % 3 ? "move" : n % 2 ? "reword" : "forget"
    const to =
      n < 12 ? "Projects/Tidemark/Harbour guide" : one(CROWDED.filter((to) => to !== place.join("/")))
    const next = { id, title, text, about, place: kind === "move" ? to.split("/") : place }
    const after = kind === "forget" ? [] : [kind === "reword" ? { ...next, text: `${text}, always` } : next]
    return { n, kind, before: [old], after, ...ALONE }
  })
  return { notes, groups }
}
