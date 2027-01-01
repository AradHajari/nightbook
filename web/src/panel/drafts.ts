import { useSyncExternalStore } from "react"
import type { Note, NoteChange } from "../api/types"
import type { Tree } from "../map/tree"
import { wayOf } from "../words"
import { asWritten, readPlace } from "./place"

/** What a person wrote about a memory and did not save yet. */
export type Draft = {
  title: string
  text: string
  place: string
  about: string[]
  /** The memory as it was when they began. One that is not there yet has none. */
  from?: Note
  /** Somebody else changed it since then, and `from` is how it is now. */
  isNewer?: boolean
}

export const draftOf = (note: Note): Draft => ({
  title: note.title,
  text: note.text,
  place: wayOf(note.place),
  about: note.about,
  from: note,
})

const same = (a: string[], b: string[]) => a.join("\n") === b.join("\n")

/** The names in the draft. Nobody reads them again out of what is written there if the person did not touch it. */
export const placeOf = ({ place, from }: Draft) =>
  from && place === wayOf(from.place) ? from.place : readPlace(place)

/** Only what the person changed. An empty title is made from the sentence again. */
export function changeOf(draft: Draft, from: Note, tree: Tree): NoteChange {
  const [title, text] = [draft.title.trim(), draft.text.trim()]
  const typed = placeOf(draft)
  const place = typed === from.place || !typed.length ? from.place : asWritten(typed, tree)
  return {
    ...(title !== from.title && { title }),
    ...(text !== from.text && { text }),
    ...(!same(place, from.place) && { place }),
    ...(!same(draft.about, from.about) && { about: draft.about }),
  }
}

/** What the person typed stays, and the rest is as somebody else has changed it. */
export function onNewer(draft: Draft, from: Note, now: Note): Draft {
  const [old, next] = [draftOf(from), draftOf(now)]
  return {
    title: draft.title === old.title ? next.title : draft.title,
    text: draft.text === old.text ? next.text : draft.text,
    place: draft.place === old.place ? next.place : draft.place,
    about: same(draft.about, old.about) ? next.about : draft.about,
    from: now,
    isNewer: true,
  }
}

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
