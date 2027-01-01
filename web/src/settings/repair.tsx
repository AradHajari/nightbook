import { useState } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { Saved, Trouble } from "../api/types"
import { Failed } from "../parts/parts"
import { count } from "../words"

// The button that was pressed is gone then.
const focus = (block: HTMLElement | null) => block?.focus()

const missing = ({ withoutLogs }: Saved) =>
  withoutLogs
    ? "What is missing comes back if another computer still has it. It is not read from the logs of your AI apps again, because something you erased could come back."
    : "What is missing comes back if your AI apps or another computer still have it."

/** A damaged file, the way out of it, and what came of that. */
export function Repair({ damage }: { damage: Trouble | null }) {
  const [isBusy, setBusy] = useState(false)
  /** `null`: nothing was damaged any more. */
  const [saved, setSaved] = useState<Saved | null>()
  const [problem, setProblem] = useState<Problem | null>(null)
  const repair = async () => {
    setBusy(true)
    setProblem(null)
    try {
      setSaved((await api.repair()).saved)
      changedHere("all")
    } catch (cause) {
      setProblem(asProblem(cause))
    }
    setBusy(false)
  }
  if (saved === null) {
    return (
      <div className="attention" role="status" tabIndex={-1} ref={focus}>
        <p>Nothing is damaged.</p>
      </div>
    )
  }
  if (saved) {
    return (
      <div className="attention" role="status" tabIndex={-1} ref={focus}>
        <p>Your memory is repaired.</p>
        <p className="quiet">
          {count(saved.notes, "memory", "memories")} and {count(saved.messages, "message")} were saved.
          {saved.incomplete && ` ${missing(saved)}`}
        </p>
      </div>
    )
  }
  if (!damage) return null
  const help = "What can still be read is saved, and a copy of the damaged file is kept."
  return (
    <Failed problem={problem ?? { ...damage, help }}>
      <button className="button strong" disabled={isBusy} onClick={repair}>
        {isBusy ? "Repairing" : "Repair it"}
      </button>
    </Failed>
  )
}
