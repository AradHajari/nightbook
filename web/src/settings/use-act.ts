import { useState } from "react"
import { changedHere } from "../api/changes"
import { asProblem, type Problem } from "../api/client"
import type { Topic } from "../api/types"

/** Does something, one thing at a time. Says what went wrong, and whether it worked. */
export function useAct(about: Topic = "sharing") {
  const [problem, setProblem] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  const act = async (work: () => Promise<unknown>) => {
    setProblem(null)
    setBusy(true)
    try {
      await work()
      changedHere(about)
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
