import { useRef, useState } from "react"
import { api } from "../api/client"
import { Changed } from "../plan/changed"
import { savedPlan, undoable } from "../plan/plain"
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
  const { fresh, offline, ask, askIfOld } = useFresh(plan.id, card, api.card)
  const now = fresh ?? plan
  const isKnown = fresh !== null && !offline
  const state = isKnown
    ? undoable(fresh).length
      ? "done"
      : now.state === "undone"
        ? "undone"
        : "changed"
    : null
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
        state={offline ? null : (state ?? "wait")}
        hasLeft={now.state === "undone" && now.groups.some(({ outdated }) => outdated)}
        ask={ask}
        onView={async () => setStuck(!(await onOpen({ page: "plan", id: plan.id })))}
        isStuck={isStuck}
      />
    </CardFrame>
  )
}
