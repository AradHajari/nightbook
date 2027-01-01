import { api } from "../api/client"
import type { Activity, Around } from "../api/types"
import { branchesOf, leafOf } from "../branch/branch-of"
import { readAround } from "../branch/read-around"
import type { Turn } from "./line"

/** Everything a card needs, read when it is shown: a memory can have been erased since the agent used it. */
export type Content = {
  key: string
  kind: Turn["kind"]
  /** `notes` has only what the agent touched. */
  around: Around
  /** The same as it stands on the card, from the top. The card goes on through it by itself. */
  order: string[]
  /** Who did what with each. */
  did: Map<string, Activity>
  /** New memories are approved when their time is over. */
  approvesItself: boolean
  /** The program of the agent, which says in which app the card stands. */
  process: number | null
  /** Whether screenshots show it. */
  inPictures: boolean
}

type Entry = Around["notes"][0]

/** `known` are those that are in the card already and stay, answered or not. `null` when nothing is left to show. */
export async function read({ kind, activities }: Turn, known: Set<string>): Promise<Content | null> {
  const [{ settings }, around] = await Promise.all([
    api.state(),
    readAround(activities.flatMap(({ notes }) => notes.map(({ id }) => id))),
  ])
  const isLeft = ({ note, newer }: Entry) => {
    if (known.has(note.id)) return true
    if (kind === "forgotten") return note.hidden
    if (kind === "saved") return !(newer || note.confirmed || note.accepted || note.hidden)
    return !(newer ?? note).hidden
  }
  const notes = around.notes.filter(isLeft)
  const others = around.notes.filter((one) => !isLeft(one)).map(({ note }) => note)
  if (!notes.length) return null
  const did = new Map(
    notes.map(({ note, newer }) => [
      (newer ?? note).id,
      activities.find(({ notes }) => notes.some(({ id }) => id === note.id))!,
    ]),
  )
  const order = branchesOf(notes.map(({ note, newer }) => leafOf(newer ?? note))).flatMap(({ leaves }) =>
    leaves.map(({ id }) => id),
  )
  return {
    key: activities[0].id,
    kind,
    around: { ...around, notes, near: [...around.near, ...others] },
    order,
    did,
    approvesItself: settings.autoApprove,
    process: activities[0].process ?? null,
    inPictures: settings.floatingInPictures,
  }
}
