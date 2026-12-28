import type { Note } from "./api/types"

/** Waits for a yes, or disagrees with another. */
export function needsYou(note: Note) {
  return !(note.confirmed || note.accepted) || note.conflictsWith.length > 0
}
