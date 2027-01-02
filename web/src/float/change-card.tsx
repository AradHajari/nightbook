import { useRef } from "react"
import { api } from "../api/client"
import { useLive } from "../api/use-live"
import { agentName } from "../call/say"
import { Changed } from "../plan/changed"
import { staysOf, undoable } from "../plan/plain"
import { useCountdown } from "../parts/use-countdown"
import { useAct } from "../settings/use-act"
import type { Did } from "./content"
import type { FloatActions } from "./use-float"
import { useRoom } from "./use-window"

/** So long it is shown, and so much longer for each thing that changed. */
const TIME = 6000
const FOR_EACH = 1000

type Props = { content: Did; float: FloatActions; runs: boolean; over: boolean }

/** What an agent changed in the memory with one call, as on the card in its chat. */
export function ChangeCard({ content, float, runs, over }: Props) {
  const { process } = content
  const box = useRef<HTMLElement>(null)
  useRoom(box, process)
  const { value } = useLive(`plan:${content.plan.id}`, ["memory", "activity"], () =>
    api.plan(content.plan.id),
  )
  const { act, problem, busy } = useAct("memory")
  const plan = value ?? content.plan
  const canUndo = undoable(plan).length > 0
  const ms = TIME + Math.min(5, plan.groups.length) * FOR_EACH
  useCountdown({ ms, what: `${plan.id} ${plan.state}`, runs: runs && !over }, () => void float.next())
  return (
    <article ref={box} className="card">
      <Changed plan={plan} agent={agentName(plan.agent)} head="h1" />
      <div className="actions">
        {canUndo && (
          <button className="button" disabled={busy} onClick={() => void act(() => api.undoPlan(plan))}>
            Undo
          </button>
        )}
        <button className="button" onClick={() => void float.open({ page: "plan", id: plan.id })}>
          View map
        </button>
        {canUndo && problem && <p role="alert">{problem.message}</p>}
        {!canUndo && staysOf(plan) && <p>{staysOf(plan)}</p>}
      </div>
    </article>
  )
}
