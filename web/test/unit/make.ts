import { seeded } from "../../mock/seeded"
import type { Note } from "../../src/api/types"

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
