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
import { becameOf, headOf, rowsOfPlan, undoable, type Row } from "./plain"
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
  return (
    <Done plan={value} undo={(groups) => (isCall ? api.undoCard(groups) : api.undoPlan(value, groups))} />
  )
}

function Done({ plan, undo }: { plan: Plan; undo: (groups?: number[]) => Promise<unknown> }) {
  const { notes } = useVixiMemory()
  const { canChange } = useHost()
  const { act, problem, busy } = useAct("memory")
  const [near, setNear] = useState<number | null>(null)
  const { state, why, at, agent } = plan
  const isDone = state === "applied"
  const left = undoable(plan)
  const mayUndo = canChange || isCall
  /** Under an opened row, if there are others. */
  const alone = (row: Row) => {
    const one = mayUndo && left.length > 1 && row.key === String(row.n) && left.find(({ n }) => n === row.n)
    return (
      one && (
        <Alone
          others={left.filter(({ n }) => one.with.includes(n)).length}
          {...{ row, busy }}
          onUndo={() => void act(() => undo([one.n]))}
        />
      )
    )
  }
  const groups = useMemo(() => plan.groups.filter(({ undone }) => !isDone || !undone), [plan])
  const [before, after] = useMemo(
    () => sidesOf(plan.groups, notes.value!, isDone)(groups),
    [plan, groups, notes.value],
  )
  const stays = groups.some(({ outdated }) => outdated)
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
        (isDone || stays) && (
          <>
            {problem && <Failed problem={problem} />}
            {stays && <p>{left.length ? "Some of it was" : "It was"} changed since, and that stays.</p>}
            {left.length > 0 && mayUndo && (
              <MemoryButtons>
                <button
                  className="button"
                  data-key="z"
                  disabled={busy}
                  onClick={() => void act(() => undo())}
                >
                  Undo
                </button>
              </MemoryButtons>
            )}
            {left.length > 0 && !mayUndo && <Elsewhere />}
          </>
        )
      }
    >
      <div data-undone={state === "undone" || undefined}>
        <Rows of={rowsOfPlan(plan)} onNear={setNear} insideOf={alone} />
      </div>
    </Compare>
  )
}

type AloneProps = { row: Row; others: number; busy: boolean; onUndo: () => void }

/** Takes back only this one of several changes, and those after it that need it. */
const Alone = ({ row, others, busy, onUndo }: AloneProps) => (
  <MemoryButtons className="row-undo">
    <button className="link" aria-label={`Undo ${row.title}`} disabled={busy} onClick={onUndo}>
      Undo
    </button>
    {others > 0 && <span>Undoes {others.toLocaleString("en")} more with it</span>}
  </MemoryButtons>
)
