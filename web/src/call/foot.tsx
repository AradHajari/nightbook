import { useState } from "react"
import { changed } from "../api/changes"
import { api, asProblem } from "../api/client"
import { useHost } from "../host/use-host"
import { Command, OPEN } from "../parts/parts"

export type State = "done" | "undone" | "changed"

type Props = {
  /** `wait`: not known yet. `null`: nobody here can say, and so nobody can undo it here. */
  state: State | "wait" | null
  /** Some of it was changed since, and so was not taken back. */
  hasLeft: boolean
  ask: () => Promise<unknown>
  onView: () => Promise<void>
  /** The app did not show more. */
  isStuck: boolean
}

/** What can be done on a card that changed something. Its room is there from the start, so nothing jumps. */
export function Foot({ state, hasLeft, ask, onView, isStuck }: Props) {
  const { canGrow } = useHost()
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const undo = async () => {
    if (busy) return
    setBusy(true)
    setProblem(null)
    try {
      await api.undoCard()
      changed("memory")
    } catch (cause) {
      setProblem(asProblem(cause).message)
    }
    await ask()
    setBusy(false)
  }
  const isKnown = state !== null && state !== "wait"
  const hasMap = canGrow && !isStuck
  const said =
    problem ??
    (state === "changed" ? "It was changed since, and that stays." : null) ??
    (hasLeft ? "What was changed since stays." : null)
  return (
    <div className="actions call-foot">
      {state === "done" && (
        <button className="button" aria-disabled={busy} onClick={() => void undo()}>
          Undo
        </button>
      )}
      {isKnown && hasMap && (
        <button className="button" onClick={() => void onView()}>
          View map
        </button>
      )}
      {(state === null || (isKnown && !hasMap)) && (
        <p>
          To {state ? "see the map" : "undo this"}, run <Command>{OPEN}</Command>
        </p>
      )}
      {said && <p role="status">{said}</p>}
    </div>
  )
}
