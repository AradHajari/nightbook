import { useRef, useState } from "react"
import { api, asProblem } from "../api/client"
import type { Plan } from "../api/types"
import { Changed } from "../plan/changed"
import { savedPlan, undoable } from "../plan/plain"
import type { Route } from "../route"
import type { Props } from "./card"
import { Foot } from "./foot"
import { CardFrame } from "./frame"
import { agentName } from "./say"
import { useFresh } from "./use-fresh"

/** What one call changed in the memory, as it was done, and what takes it back. */
export function ChangeCard({ call, isNew, onOpen }: Props) {
  const card = useRef<HTMLElement>(null)
  const [isStuck, setStuck] = useState(false)
  const { agent, asks, notes, at } = call
  // An older version did not name what it saved.
  const words = { title: asks.title || asks.text, place: asks.place.length ? asks.place : ["Unsorted"] }
  const plan =
    call.plan ?? savedPlan(notes[0].title ? notes[0] : { ...notes[0], ...words }, asks.text, agent, at ?? 0)
  const { fresh, offline, ask, askIfOld } = useFresh(plan.id, card, () => asItIs(plan))
  const now = fresh?.plan ?? plan
  const state = !fresh ? "wait" : !fresh.plan ? "gone" : undoable(now).length ? "done" : "over"
  // Of several, some can have been undone alone.
  const groups = plan.groups.map((one) => {
    const { undone = false } = now.groups.find(({ n }) => n === one.n) ?? one
    return { ...one, undone }
  })
  return (
    <CardFrame card={card} is="branches" onLook={askIfOld}>
      <Changed
        plan={{ ...plan, groups, state: now.state }}
        agent={agentName(agent)}
        head="h2"
        arrives={isNew}
      />
      <Foot
        state={state}
        offline={offline}
        said={state === "gone" ? (call.plan ? tooOld(plan) : "This memory was erased.") : leftOf(now)}
        ask={ask}
        onView={fresh?.route && (async () => setStuck(!(await onOpen(fresh.route!))))}
        isStuck={isStuck}
      />
    </CardFrame>
  )
}

/** The change as it is now, and what its map opens with. Only the last ones are kept, so an older one has none of its own. */
async function asItIs(plan: Plan): Promise<{ plan?: Plan; route?: Route }> {
  try {
    return { plan: await api.card(), route: { page: "plan", id: plan.id } }
  } catch (cause) {
    if (!asProblem(cause).gone) throw cause
    const ids = plan.groups.flatMap(({ before, after }) => [...after, ...before]).map(({ id }) => id)
    const [left] = (await api.around(ids.slice(0, 100))).notes
    return { route: left && { page: "note", id: left.note.id } }
  }
}

/** Its checkpoint went before it. */
const tooOld = ({ groups }: Plan) =>
  `This is too old to undo here.${groups.some(({ kind }) => kind === "forget") ? " What was removed may still be under Forgotten." : ""}`

const leftOf = (now: Plan) => {
  if (now.state !== "undone") return undoable(now).length ? null : "It was changed since, and that stays."
  return now.groups.some(({ outdated }) => outdated) ? "What was changed since stays." : null
}
