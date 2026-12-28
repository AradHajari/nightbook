import type { Mark, Memory } from "./api/types"

/** The memory as it will be after these marks. What is brought back has to be read again. */
export function withMarks({ projects, notes }: Memory, marks: Mark[]): Memory {
  const wanted = (field: Mark["field"]) =>
    new Map(marks.filter((mark) => mark.field === field).map(({ id, on }) => [id, on]))
  const [hidden, confirmed] = [wanted("hidden"), wanted("confirmed")]
  const nowHidden = projects.map((project) => ({
    ...project,
    hidden: hidden.get(project.id) ?? project.hidden,
  }))
  const gone = new Set(nowHidden.filter((project) => project.hidden).map((project) => project.name))
  return {
    projects: nowHidden,
    notes: notes
      .filter((note) => !hidden.get(note.id) && !(note.project && gone.has(note.project)))
      .map((note) => ({
        ...note,
        confirmed: confirmed.get(note.id) ?? note.confirmed,
        conflictsWith: note.conflictsWith.filter((id) => !hidden.get(id)),
      })),
  }
}

/** The memory without what was erased: a note, or a project with its notes. */
export function without({ projects, notes }: Memory, id: string): Memory {
  const name = projects.find((project) => project.id === id)?.name
  return {
    projects: projects.filter((project) => project.id !== id),
    notes: notes
      .filter((note) => note.id !== id && (name === undefined || note.project !== name))
      .map((note) => ({ ...note, conflictsWith: note.conflictsWith.filter((other) => other !== id) })),
  }
}

/** What takes marks back, and brings back what the program forgot with them. */
export function backFrom(marks: Mark[], hid: string[]): Mark[] {
  const back = marks.map((mark): Mark => ({ ...mark, on: !mark.on }))
  return [...back, ...hid.map((id): Mark => ({ id, field: "hidden", on: false }))]
}
