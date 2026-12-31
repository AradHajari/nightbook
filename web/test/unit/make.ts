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
    strength: 0.5,
    about: [],
    project: null,
    quote: null,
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
