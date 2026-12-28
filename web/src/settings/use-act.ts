import { useState } from "react"
import { changedHere } from "../api/changes"
import { asProblem, type Problem } from "../api/client"

/** Does something about sharing, one thing at a time. Says what went wrong, and whether it worked. */
export function useAct() {
  const [problem, setProblem] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  const act = async (work: () => Promise<unknown>) => {
    setProblem(null)
    setBusy(true)
    try {
      await work()
      changedHere("sharing")
      return true
    } catch (cause) {
      setProblem(asProblem(cause))
      return false
    } finally {
      setBusy(false)
    }
  }
  return { act, problem, busy }
}
