import { api } from "../api/client"
import type { Activity, Around, State } from "../api/types"
import { stillThere } from "../call/say"
import { fanOf } from "../fan/fan-of"
import type { Route } from "../route"
import { calledBy, count } from "../words"
import type { Turn } from "./line"

/** Everything a card needs, read when it is shown: a note can have been erased since the agent used it. */
export type Content = {
  key: string
  kind: Turn["kind"]
  around: Around
  /** What the agent touched, in order, with who did what. The card goes on through these by itself. */
  own: Map<string, string>
  /** New notes are approved when their time is over. */
  approvesItself: boolean
  /** The program of the agent, which says in which app the card stands. */
  process: number | null
  /** Whether screenshots show it. */
  inPictures: boolean
}

/** `known` are the notes that are in the card already and stay, answered or not. `null` when nothing is left to show. */
export async function read({ kind, activities }: Turn, known: Set<string>, near?: number) {
  const [first] = activities
  const state = await api.state()
  const ids = activities.flatMap(({ notes, sessions }) =>
    kind === "notes" ? notes : [...notes, ...sessions],
  )
  const all = await api.around(ids, first.passage, near)
  const isNew = ({ note, newer }: Around["notes"][0]) =>
    !newer && (known.has(note.id) || !(note.confirmed || note.accepted || note.hidden))
  const around = kind === "found" ? stillThere(all) : { ...all, notes: all.notes.filter(isNew) }

  const own = new Map<string, string>()
  for (const { id, lit } of fanOf(around).stars) {
    const did = activities.find(({ notes }) => notes.includes(id)) ?? first
    const project = around.notes.find(({ note }) => note.id === id)?.note.project ?? around.place.project
    const where = project === null ? null : calledBy(around.projects)(project)
    if (lit) own.set(id, captionOf(state, did, kind === "notes" ? around.notes.length : 0, where))
  }
  if (!own.size) return null
  const content: Content = {
    key: first.id,
    kind,
    around,
    own,
    approvesItself: state.settings.autoApprove,
    process: first.process ?? null,
    inPictures: state.settings.floatingInPictures,
  }
  return content
}

/** Who did what, and in which project, if it is in one. */
function captionOf(state: State, { agent }: Activity, saved: number, project: string | null) {
  const name = state.agents.find((one) => one.id === agent)?.name ?? agent
  const did = `${name} ${saved ? "saved" : "found"}${saved > 1 ? ` ${count(saved, "note")}` : ""}`
  return project === null ? did : `${did} · ${project}`
}

/** Where one of its stars is in the big window. */
export function routeOf({ sessions, notes, passage }: Around, id: string): Route {
  const isSession = [...sessions, ...notes.map(({ from }) => from)].some((session) => session?.id === id)
  if (!isSession) return { page: "note", id }
  return { page: "session", id, message: passage?.session === id ? passage.message : null }
}
