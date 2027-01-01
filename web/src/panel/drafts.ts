import { useSyncExternalStore } from "react"
import type { Note } from "../api/types"
import { wayOf } from "../words"

/** What a person wrote about a memory and did not save yet. */
export type Draft = { title: string; text: string; place: string; about: string[] }

export const draftOf = ({ title, text, place, about }: Note): Draft => ({
  title,
  text,
  place: wayOf(place),
  about,
})

/** By the memory. It is still there when the panel was closed meanwhile. */
const drafts = new Map<string, Draft>()
const listeners = new Set<() => void>()

export function setDraft(note: string, draft: Draft | null) {
  if (draft === null) drafts.delete(note)
  else drafts.set(note, draft)
  listeners.forEach((listener) => listener())
}

function follow(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export const useDraft = (note: string) => useSyncExternalStore(follow, () => drafts.get(note) ?? null)
