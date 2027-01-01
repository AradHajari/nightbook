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

/** The name for the one that the person writes and that is not there yet. */
export const NEW = "new"

/** By the memory. It is still there when the panel was closed meanwhile. */
const drafts = new Map<string, Draft>()
const listeners = new Set<() => void>()

export function setDraft(note: string, draft: Draft | null) {
  if (draft === null) drafts.delete(note)
  else drafts.set(note, draft)
  listeners.forEach((listener) => listener())
}

/** Closes the form without saving. What was written comes back with one press. */
export function leaveOut(note: string, draft: Draft, tell: (text: string, undo: () => void) => void) {
  setDraft(note, null)
  const isNew = note === NEW
  if (isNew && !draft.text.trim()) return
  tell(isNew ? "Not saved" : "Your changes were left out", () => setDraft(note, draft))
}

function follow(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export const useDraft = (note: string) => useSyncExternalStore(follow, () => drafts.get(note) ?? null)
