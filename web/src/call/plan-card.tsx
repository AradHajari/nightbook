import { useEffect, useRef, useState } from "react"
import { changed } from "../api/changes"
import { api } from "../api/client"
import type { Plan } from "../api/types"
import { useHost } from "../host/use-host"
import { Icon } from "../parts/icon"
import { Command, OPEN } from "../parts/parts"
import { Sum } from "../plan/compare"
import { possible, sumOf, titleOf, undoneOf } from "../plan/plan"
import { Short } from "../plan/short"
import type { Route } from "../route"
import { useAct } from "../settings/use-act"
import type { Call } from "./call"
import { CardFrame } from "./frame"
import { agentName } from "./say"
import { useFresh } from "./use-fresh"

type Props = {
  call: Call
  /** Shows more in the same chat, and says whether that was possible. */
  onOpen: (route: Route) => Promise<boolean>
}

/** What an agent wants to change, until the person said yes or no, and what became of it. */
export function PlanCard({ call, onOpen }: Props) {
  const card = useRef<HTMLElement>(null)
  const { state, agent, plan: asked } = call
  const { fresh, offline, ask, askIfOld } = useFresh(asked?.id ?? "", card, () => api.plan(asked!.id))
  const plan = fresh ?? asked
  return (
    <CardFrame card={card} is={plan ? "plan" : "line"} onLook={askIfOld}>
      {plan ? (
        <Asked
          plan={plan}
          mayChange={fresh?.mayChange}
          isKnown={fresh !== null && !offline}
          ask={ask}
          onOpen={onOpen}
        />
      ) : (
        <p className="call-line">
          {state === "running"
            ? "Making a plan for the memory"
            : state === "done"
              ? `${agentName(agent)} has a plan for the memory. It waits in Vixi Memory.`
              : "There is no plan. Nothing was changed."}
        </p>
      )}
    </CardFrame>
  )
}

const BECAME: Record<Exclude<Plan["state"], "waiting">, (plan: Plan) => string> = {
  applied: ({ counts }) => `Done. ${sumOf(counts)[0].text}.`,
  refused: () => "You refused this. Nothing was changed.",
  withdrawn: ({ next }) =>
    next ? "A newer plan took its place." : "It was taken back. Nothing was changed.",
  outdated: () => "The memory has changed since. Nothing was done.",
  undone: undoneOf,
}

type AskedProps = Pick<Props, "onOpen"> & {
  plan: Plan
  mayChange?: boolean
  /** Whether it is sure that it stands so now. Nothing can be done here otherwise. */
  isKnown: boolean
  ask: () => Promise<unknown>
}

function Asked({ plan, mayChange, isKnown, ask, onOpen }: AskedProps) {
  const { canGrow } = useHost()
  const { act, problem, busy } = useAct()
  const [isLater, setLater] = useState(false)
  const foot = useRef<HTMLDivElement>(null)
  const isPressed = useRef(false)
  const waits = plan.state === "waiting"

  const press = async (work: () => Promise<unknown>) => {
    isPressed.current = true
    await act(work)
    await ask()
    changed("memory")
  }
  useEffect(() => {
    // The button that was pressed is gone.
    if (!isPressed.current || document.activeElement !== document.body) return
    isPressed.current = false
    foot.current?.querySelector("button")?.focus()
  }, [plan.state, isLater])

  const look = (id = plan.id) => void onOpen({ page: "plan", id })
  const groups = [...possible(plan.groups)]
  const left = plan.groups.length - groups.length
  const title = <h3 dir="auto">{titleOf(plan)}</h3>

  if (waits && isLater)
    return (
      <div className="plan-line" ref={foot}>
        {title}
        <p role="status">It waits in Vixi Memory.</p>
        <button className="button" onClick={() => setLater(false)}>
          Show
        </button>
      </div>
    )
  return (
    <>
      <header>
        <h2>
          {agentName(plan.agent)}
          {waits ? " has a plan" : "’s plan"}
        </h2>
      </header>
      {title}
      {waits ? (
        <>
          <Sum counts={plan.counts} />
          <Short of={plan} />
          {isKnown && left > 0 && (
            <p className="call-note">
              {left === 1 ? "One of them has" : `${left} of them have`} changed since, and will stay as{" "}
              {left === 1 ? "it is" : "they are"}.
            </p>
          )}
        </>
      ) : (
        <p className="became" data-state={plan.state} role="status">
          {plan.state === "applied" && <Icon name="check" size={16} />}
          {BECAME[plan.state as keyof typeof BECAME](plan)}
        </p>
      )}
      {problem && (
        <p className="call-note" role="alert">
          {problem.message}
        </p>
      )}
      {isKnown && (
        <div className="actions" ref={foot}>
          {waits && mayChange && (
            <button
              className="button strong"
              disabled={busy}
              onClick={() => void press(() => api.applyPlan(plan.id, groups))}
            >
              Yes, do it
            </button>
          )}
          {waits && canGrow && (
            <button className="button" onClick={() => look()}>
              Review
            </button>
          )}
          {waits && (mayChange || canGrow) && (
            <button
              className="button"
              onClick={() => {
                isPressed.current = true
                setLater(true)
              }}
            >
              Not now
            </button>
          )}
          {waits && !mayChange && !canGrow && (
            <p className="call-note">
              To say yes, run <Command>{OPEN}</Command>
            </p>
          )}
          {plan.state === "applied" && mayChange && (
            <button
              className="button"
              disabled={busy}
              onClick={() => void press(() => api.endPlan(plan.id, "undo"))}
            >
              Undo
            </button>
          )}
          {plan.state === "withdrawn" && plan.next && canGrow && (
            <button className="button" onClick={() => look(plan.next!)}>
              Show the newer plan
            </button>
          )}
          {!waits && canGrow && plan.state !== "withdrawn" && (
            <button className="button" onClick={() => look()}>
              Show
            </button>
          )}
        </div>
      )}
    </>
  )
}
