import { useEffect, useRef } from "react"
import { useLive } from "../api/use-live"
import { agentName } from "../call/say"
import { useCountdown } from "../parts/use-countdown"
import { Sum } from "../plan/compare"
import { nowOf } from "../plan/now"
import { planOf, type AskedFor } from "./content"
import type { FloatActions } from "./use-float"
import { useRoom } from "./use-window"

/** Then it makes room again. The plan waits in the big window. */
const TIME = 20_000

type Props = { content: AskedFor; float: FloatActions; runs: boolean; over: boolean }

/** Says that an agent wants to change several memories. The person decides where they see all of it, and never here. */
export function PlanCard({ content, float, runs, over }: Props) {
  const { activity, process } = content
  const box = useRef<HTMLElement>(null)
  useRoom(box, process)
  // It may be decided in the chat meanwhile.
  const { value } = useLive(`plan:${activity.id}`, ["memory", "activity"], () => planOf(activity))
  const plan = value ?? content.plan
  const now = nowOf(plan)
  const isDecided = plan.state !== "waiting"
  useCountdown({ ms: TIME, what: content.key, runs: runs && !over }, () => void float.next())
  useEffect(() => {
    if (isDecided) void float.next()
  }, [isDecided])
  return (
    <article ref={box} className="card plan-card">
      <header>
        <h1>{agentName(plan.agent)} has a plan</h1>
      </header>
      <h2 dir="auto">{now.title}</h2>
      <Sum of={now} />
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
