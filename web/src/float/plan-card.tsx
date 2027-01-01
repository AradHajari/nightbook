import { useEffect, useRef } from "react"
import { api } from "../api/client"
import { useLive } from "../api/use-live"
import { agentName } from "../call/say"
import { useCountdown } from "../parts/use-countdown"
import { Sum } from "../plan/compare"
import { titleOf } from "../plan/plan"
import type { AskedFor } from "./content"
import type { FloatActions } from "./use-float"
import { useRoom } from "./use-window"

/** Then it makes room again. The plan waits in the big window. */
const TIME = 20_000

type Props = { content: AskedFor; float: FloatActions; runs: boolean; over: boolean }

/** Says that an agent wants to change several memories. The person decides where they see all of it, and never here. */
export function PlanCard({ content: { plan, process }, float, runs, over }: Props) {
  const box = useRef<HTMLElement>(null)
  useRoom(box, process)
  useCountdown({ ms: TIME, what: plan.id, runs: runs && !over }, () => void float.next())
  // It may be decided in the chat meanwhile.
  const { value } = useLive(`plan:${plan.id}`, ["memory", "activity"], () => api.plan(plan.id))
  const isDecided = value !== null && value.state !== "waiting"
  useEffect(() => {
    if (isDecided) void float.next()
  }, [isDecided])
  return (
    <article ref={box} className="card plan-card">
      <header>
        <h1>{agentName(plan.agent)} has a plan</h1>
      </header>
      <h2 dir="auto">{titleOf(plan)}</h2>
      <Sum counts={plan.counts} />
      <div className="actions">
        <button className="button strong" onClick={() => void float.open({ page: "plan", id: plan.id })}>
          Review
        </button>
        <button className="button" onClick={() => void float.next()}>
          Later
        </button>
      </div>
    </article>
  )
}
