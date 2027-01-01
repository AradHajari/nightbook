import type { Mark, Marked, Note } from "./api/types"

/** The memories as they will be after these marks. What is brought back has to be read again. */
export function withMarks(notes: Note[], marks: Mark[]): Note[] {
  const wanted = (field: Mark["field"]) =>
    new Map(marks.filter((mark) => mark.field === field).map(({ id, on }) => [id, on]))
  const [hidden, confirmed] = [wanted("hidden"), wanted("confirmed")]
  return notes
    .filter((note) => !hidden.get(note.id))
    .map((note) => {
      const others = note.conflictsWith.filter((id) => !hidden.get(id))
      const isSame = others.length === note.conflictsWith.length && !confirmed.has(note.id)
      if (isSame) return note
      return { ...note, confirmed: confirmed.get(note.id) ?? note.confirmed, conflictsWith: others }
    })
}

/** The memories of these marks as they were before, those too that had gone. */
export function asBefore(notes: Note[], before: Note[], marks: Mark[]): Note[] {
  const ids = new Set(marks.map(({ id }) => id))
  return [...notes.filter(({ id }) => !ids.has(id)), ...before.filter(({ id }) => ids.has(id))]
}

/** What takes back what marks did. What was so before they came stays so. */
export function backFrom({ changed, hid }: Marked): Mark[] {
  const gone = new Set(hid)
  const back = changed.filter(({ id, field }) => field !== "hidden" || !gone.has(id))
  return [
    ...back.map(({ id, field, on }): Mark => ({ id, field, on: !on })),
    ...hid.map((id): Mark => ({ id, field: "hidden", on: false })),
  ]
}
