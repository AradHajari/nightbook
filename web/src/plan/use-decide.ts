import { useState } from "react"
import type { Plan } from "../api/types"
import { useAct } from "../settings/use-act"

/**
 * Sends what the person decides about a plan, and then asks how it stands. What went wrong is only said as long as the
 * plan does not say it by itself: that another one took its place, for example.
 */
export function useDecide({ state }: Plan, ask: () => Promise<unknown> = async () => {}) {
  const { act, problem, busy } = useAct("memory")
  const [asked, setAsked] = useState(state)
  const decide = (work: () => Promise<unknown>) => {
    setAsked(state)
    return act(() => work().finally(ask))
  }
  return { decide, busy, problem: state === asked ? problem : null }
}
