import { useState } from "react"
import { changed } from "../api/changes"
import { asProblem } from "../api/client"
import { useHost } from "../host/use-host"
import { Command, OPEN } from "../parts/parts"

type Props = {
  /** `wait`: not known yet. `over`: nothing is left to undo. `gone`: it is not kept any more. */
  state: "wait" | "done" | "over" | "gone"
  /** Nobody answers, and so nobody can undo it here. */
  offline: boolean
  /** What else there is to say about it. */
  said: string | null
  undo: () => Promise<unknown>
  ask: () => Promise<unknown>
  /** Missing if none of it is on the map. */
  onView?: () => Promise<void>
  /** The app did not show more. */
  isStuck: boolean
}

/** What can be done on a card that changed something. Its room is there from the start, so nothing jumps. */
export function Foot({ state, offline, said, undo, ask, onView, isStuck }: Props) {
  const { canGrow } = useHost()
  const [busy, setBusy] = useState(false)
  const [problem, setProblem] = useState<string | null>(null)
  const press = async () => {
    if (busy) return
    setBusy(true)
    setProblem(null)
    try {
      await undo()
      changed("memory")
    } catch (cause) {
      setProblem(asProblem(cause).message)
    }
    await ask()
    setBusy(false)
  }
  const hasMap = canGrow && !isStuck
  // What it is now says more than why nothing was done.
  const words = said ?? (state === "done" ? problem : null)
  return (
    <div className="actions call-foot">
      {!offline && state === "done" && (
        <button className="button" aria-disabled={busy} onClick={() => void press()}>
          Undo
        </button>
      )}
      {!offline && onView && hasMap && (
        <button className="button" onClick={() => void onView()}>
          View map
        </button>
      )}
      {!offline && onView && !hasMap && (
        <p>
          To see the map, run <Command>{OPEN}</Command>
        </p>
      )}
      {/* Any call of an agent starts the program again, and then the buttons are back. */}
      {offline && (state === "wait" || state === "done") && (
        <p>
          To undo this, first ask your AI about your memory, or run <Command>{OPEN}</Command>
        </p>
      )}
      {words && <p role="status">{words}</p>}
    </div>
  )
}
