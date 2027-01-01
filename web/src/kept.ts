import { useSyncExternalStore } from "react"
import { api } from "./api/client"

/** Small things about the window itself. */
export type Kept = {
  look?: string
  /** The memories as a list instead of a map, or the other way round where the list comes first. */
  view?: string
  /** The first steps were seen or skipped. */
  started?: boolean
}

/**
 * The program keeps them with its settings, because the window gets another address each time the program starts, and
 * a browser would take it for a stranger. Inside another app they are only kept while the window is open.
 */
let kept: Kept = {}
let changedHere: Kept = {}
let mayTell = false
let telling = Promise.resolve()
const listeners = new Set<() => void>()

export const readKept = () => kept

/** Takes over what the program has kept, without what older versions did. What was changed here meanwhile is newer. */
export function takeKept(saved: Kept | null | undefined) {
  mayTell = true
  const { look, view, started } = saved ?? {}
  show({ look, view, started, ...changedHere })
}

export function keep(change: Kept) {
  changedHere = { ...changedHere, ...change }
  show({ ...kept, ...change })
  if (!mayTell) return
  // One after the other, so that the last one wins. When it fails the window still has it.
  telling = telling
    .then(() => api.settings({ window: kept }))
    .then(
      () => {},
      () => {},
    )
}

function show(next: Kept) {
  if (JSON.stringify(next) === JSON.stringify(kept)) return
  kept = next
  listeners.forEach((listener) => listener())
}

export function followKept(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export const useKept = <Name extends keyof Kept>(name: Name): Kept[Name] =>
  useSyncExternalStore(followKept, () => kept[name])
