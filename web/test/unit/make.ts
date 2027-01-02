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
