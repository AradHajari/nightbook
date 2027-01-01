import type { Mark, Note } from "./api/types"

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

/** What takes marks back, and brings back what the program forgot with them. */
export function backFrom(marks: Mark[], hid: string[]): Mark[] {
  const back = marks.map((mark): Mark => ({ ...mark, on: !mark.on }))
  return [...back, ...hid.map((id): Mark => ({ id, field: "hidden", on: false }))]
}
