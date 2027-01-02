import { useMemo, useState } from "react"
import { api } from "../api/client"
import type { Plan } from "../api/types"
import { useLive } from "../api/use-live"
import { agentName } from "../call/say"
import { askFor, useHost } from "../host/use-host"
import { Elsewhere } from "../parts/elsewhere"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed } from "../parts/parts"
import { go } from "../route"
import { useAct } from "../settings/use-act"
import { useVixiMemory } from "../vixi-memory"
import { ago } from "../words"
import { Compare, NotYet } from "./compare"
import { becameOf, headOf, mayUndo, rowsOf } from "./plain"
import { sidesOf } from "./plan"
import { Rows } from "./rows"

/** The page was opened from the card of one call in a chat. Only that one can be taken back there. */
const isCall = "call" in document.documentElement.dataset

/** Who came here from a card in a chat goes back to the chat. */
function leave() {
  go({ page: "home" })
  if (isCall) void askFor("inline")
}

/** What an agent did with one call, on the map before it and after it. */
export function PlanView({ id }: { id: string }) {
  const { value, problem, again } = useLive(`plan:${id}`, ["memory", "activity"], () =>
    isCall ? api.card() : api.plan(id),
  )
  const { notes } = useVixiMemory()
  if (!value || !notes.value) return <NotYet problem={problem} again={again} onClose={leave} />
  return <Done plan={value} undo={isCall ? api.undoCard : () => api.undoPlan(value)} />
}

function Done({ plan, undo }: { plan: Plan; undo: () => Promise<unknown> }) {
  const { notes } = useVixiMemory()
  const { canChange } = useHost()
  const { act, problem, busy } = useAct("memory")
  const [near, setNear] = useState<number | null>(null)
  const { state, groups, why, at, agent } = plan
  const isDone = state === "applied"
  const canUndo = mayUndo(plan)
  const [before, after] = useMemo(() => sidesOf(groups, notes.value!, isDone)(groups), [plan, notes.value])
  const left = groups.some(({ outdated }) => outdated)
  return (
    <Compare
      title={state === "undone" ? "Undone" : headOf(plan, agentName(agent))}
      maps={
        isDone
          ? [
              { name: "Before", ...before },
              { name: "After", ...after },
            ]
          : [{ name: "Now", ...before, changes: null }]
      }
      groups={groups}
      near={isDone && near !== null ? groups.filter(({ n }) => n === near) : null}
      onClose={leave}
      lead={
        <>
          <p>{[becameOf(plan), ago(at)].filter(Boolean).join(", ")}</p>
          {why && <p className="why">{why}</p>}
        </>
      }
      foot={
        (isDone || left) && (
          <>
            {problem && <Failed problem={problem} />}
            {left && <p>{canUndo ? "Some of it was" : "It was"} changed since, and that stays.</p>}
            {canUndo && (canChange || isCall) && (
              <MemoryButtons>
                <button className="button" data-key="z" disabled={busy} onClick={() => void act(undo)}>
                  Undo
                </button>
              </MemoryButtons>
            )}
            {canUndo && !canChange && !isCall && <Elsewhere />}
          </>
        )
      }
    >
      <div data-undone={state === "undone" || undefined}>
        <Rows of={rowsOf(groups)} onNear={setNear} />
      </div>
    </Compare>
  )
}
