import { useRef, useState } from "react"
import type { Note } from "../api/types"
import type { Leaf, Tree } from "../map/tree"
import { needsYou } from "../needs-you"
import { go } from "../route"

/**
 * Those that wait for a yes, one topic after the other. Of some that disagree only the first is there: one answer is
 * for all of them.
 */
export function toCheck({ topics }: Tree): Leaf[] {
  const asked = new Set<string>()
  return topics.flatMap(({ leaves }) =>
    leaves.filter(({ id, note }) => {
      const isAsked = needsYou(note) && !note.conflictsWith.some((other) => asked.has(other))
      if (isAsked) asked.add(id)
      return isAsked
    }),
  )
}

/** The others of the same topic that one yes would settle too. */
export const besides = (leaf: Leaf): Note[] =>
  leaf.up.leaves.flatMap(({ note }) =>
    needsYou(note) && !note.conflictsWith.length && note.id !== leaf.id ? [note] : [],
  )

type Going = { all: number; done: Set<string> }

/** Goes through the memories to check, on the map. `id`: the one that is open. */
export function useCheck(tree: Tree | null, id: string | null) {
  const [going, setGoing] = useState<Going | null>(null)
  /** The same, still there after the last answer, which can be taken back too. */
  const last = useRef<Going | null>(null)
  if (going) last.current = going
  const waiting = tree ? toCheck(tree) : []
  const left = waiting.filter((leaf) => !going?.done.has(leaf.id))
  const isOn = going !== null && id !== null
  if (going && !isOn) setGoing(null)

  /** Leaves these behind, and goes on with the one that comes after. */
  const past = (ids: string[]) => {
    const at = left.findIndex((leaf) => leaf.id === id)
    const next = [...left.slice(at + 1), ...left.slice(0, Math.max(0, at))].find(
      (leaf) => !ids.includes(leaf.id),
    )
    setGoing((old) => old && { ...old, done: new Set([...old.done, ...ids]) })
    go(next ? { page: "note", id: next.id } : { page: "home" })
  }
  return {
    count: waiting.length,
    isOn,
    /** "3 of 72" */
    said: going ? `${Math.min(going.all, going.done.size + 1)} of ${going.all}` : "",
    start() {
      if (!waiting.length) return
      go({ page: "note", id: waiting[0].id })
      setGoing({ all: waiting.length, done: new Set() })
    },
    past,
    /** An answer was taken back: these are asked again, and the first of them now. */
    back(ids: string[]) {
      const was = last.current
      go({ page: "note", id: ids[0] })
      if (was) setGoing({ ...was, done: new Set([...was.done].filter((id) => !ids.includes(id))) })
    },
  }
}
