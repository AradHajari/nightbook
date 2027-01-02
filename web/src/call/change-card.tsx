import { useRef, useState } from "react"
import { api } from "../api/client"
import type { AskedPlan, Shown } from "../api/types"
import { Branches } from "../branch/branch"
import { branchesOf } from "../branch/branch-of"
import { memories, oneOf, rowsOf, sizeOf } from "../plan/plain"
import { Rows } from "../plan/rows"
import type { Call } from "./call"
import type { Props } from "./card"
import { Foot, type State } from "./foot"
import { CardFrame } from "./frame"
import { agentName, leafOfChange } from "./say"
import { useFresh } from "./use-fresh"

/** So many changes are all on the card, and of more only the first ones. */
const MOST = 5
const FEW = 3

/** What one call changed in the memory, as it was done, and what takes it back. */
export function ChangeCard({ call, isNew, onOpen }: Props) {
  const card = useRef<HTMLElement>(null)
  const [isStuck, setStuck] = useState(false)
  const { plan, notes } = call
  const id = plan?.id ?? notes[0].id
  const { fresh, offline, ask, askIfOld } = useFresh(id, card, api.card)
  const state = offline ? null : fresh ? stateOf(fresh) : "wait"
  const isUndone = state === "undone"

  const group = plan && oneOf(plan)
  const isOne = !plan || group
  const open = async () => setStuck(!(await onOpen(plan ? { page: "plan", id } : { page: "note", id })))
  const { head, leaf } = isOne ? leafOfChange(call, group) : { head: headOf(call), leaf: null }
  return (
    <CardFrame card={card} is="branches" onLook={askIfOld}>
      <div data-undone={isUndone || undefined}>
        <header>
          <h2>{isUndone ? "Undone" : head}</h2>
        </header>
        {leaf ? (
          <Branches of={branchesOf([leaf])} open={new Set([leaf.id])} arrives={isNew} />
        ) : (
          <Several call={call} />
        )}
      </div>
      <Foot
        state={state}
        hasLeft={isUndone && fresh !== null && "groups" in fresh && fresh.groups.some((one) => one.outdated)}
        ask={ask}
        onView={open}
        isStuck={isStuck}
      />
    </CardFrame>
  )
}

const headOf = ({ agent, plan }: Call) => `${agentName(agent)} changed ${memories(sizeOf(plan!).n)}`

function Several({ call }: { call: Call }) {
  const rows = rowsOf(call.plan!.groups)
  const isAll = rows.length <= MOST
  const { line } = sizeOf(call.plan!)
  return (
    <>
      {!isAll && line && <h3>{line}</h3>}
      <Rows of={isAll ? rows : rows.slice(0, FEW)} />
      {!isAll && <p className="rows-more">and {(rows.length - FEW).toLocaleString("en")} more</p>}
    </>
  )
}

/** What nobody can take back any more was changed since. */
function stateOf(now: Shown | AskedPlan): State {
  if (!("groups" in now)) return now.state
  if (now.state === "undone") return "undone"
  return now.state === "applied" && now.groups.some(({ outdated }) => !outdated) ? "done" : "changed"
}
