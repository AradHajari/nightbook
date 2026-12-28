import { useSyncExternalStore } from "react"

/** Notes that are being edited, and what was written so far. It is still there when the panel was closed meanwhile. */
const drafts = new Map<string, string>()
const listeners = new Set<() => void>()

export function setDraft(note: string, text: string | null) {
  if (text === null) drafts.delete(note)
  else drafts.set(note, text)
  listeners.forEach((listener) => listener())
}

function follow(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export const useDraft = (note: string) => useSyncExternalStore(follow, () => drafts.get(note) ?? null)
