import type { Note, Project } from "../../src/api/types"

export function project(name: string, sessions = 10, more: Partial<Project> = {}): Project {
  return {
    id: `id of ${name}`,
    name,
    sessions,
    messages: sessions * 20,
    notes: 0,
    last: 1000,
    hidden: false,
    ...more,
  }
}

let made = 0

export function note(id: string, of: string | null = null, more: Partial<Note> = {}): Note {
  return {
    id,
    text: `The sentence of ${id}`,
    about: [],
    project: of,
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
