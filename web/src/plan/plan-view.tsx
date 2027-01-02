import { useMemo, useState } from "react"
import { changedHere } from "../api/changes"
import { api } from "../api/client"
import type { AskedPlan, Group, Plan } from "../api/types"
import { useLive } from "../api/use-live"
import { Place } from "../branch/branch"
import { agentName } from "../call/say"
import { askFor } from "../host/use-host"
import { topicId } from "../map/tree"
import { Elsewhere } from "../parts/elsewhere"
import { Icon } from "../parts/icon"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Switch } from "../parts/parts"
import { go } from "../route"
import { useVixiMemory } from "../vixi-memory"
import { ago } from "../words"
import { Line, Moves, What } from "./change"
import { Compare, NotYet, Sum } from "./compare"
import { inOrder, leaning, nameOf, needed, nowOf, undoneOf } from "./now"
import { namesWith, sidesOf } from "./plan"
import { useDecide } from "./use-decide"

/** Who came here from a card in a chat goes back to the chat. */
function leave() {
  go({ page: "home" })
  if ("call" in document.documentElement.dataset) void askFor("inline")
}

/** Shows the first one that waits for the person, if there is one. */
export async function nextPlan() {
  const [plan] = (await api.plans()).plans
  go(plan?.state === "waiting" ? { page: "plan", id: plan.id } : { page: "home" })
}

export function PlanView({ id }: { id: string }) {
  const {
    value: plan,
    problem,
    again,
  } = useLive(`plan:${id}`, ["memory", "activity"], () => api.latestPlan(id))
  const { notes } = useVixiMemory()
  if (!plan || !notes.value) return <NotYet problem={problem} again={again} onClose={leave} />
  return <Shown key={plan.id} plan={plan} isNewer={plan.id !== id} />
}

const SAID: Record<Exclude<Plan["state"], "waiting">, (plan: Plan) => string> = {
  applied: () => "Done. Your memory looks like this now.",
  refused: () => "You refused this. Nothing was changed.",
  withdrawn: () => "This plan was taken back. Nothing was changed.",
  outdated: () => "Your memory has changed since, so this cannot be done any more.",
  undone: undoneOf,
}

function Shown({ plan, isNewer }: { plan: AskedPlan; isNewer: boolean }) {
  const { notes, state } = useVixiMemory()
  const { decide, problem, busy } = useDecide(plan)
  const [out, setOut] = useState<ReadonlySet<number>>(new Set())
  const [near, setNear] = useState<Group[] | null>(null)
  const now = useMemo(() => nowOf(plan, out), [plan, out])
  const { groups, can, chosen, counts, left } = now
  const { mayChange } = plan
  const waits = plan.state === "waiting"
  /** Otherwise there is only the map as it is. */
  const hasTwo = (waits || plan.state === "applied") && chosen.length > 0

  const sidesWith = useMemo(() => sidesOf({ state: plan.state, groups }, notes.value!), [plan, notes.value])
  const sides = useMemo(() => sidesWith(chosen), [sidesWith, chosen])
  // What the person said yes to, they go on seeing just so. And until the map is read again after an undo, too.
  const [seen, setSeen] = useState<{ sides: typeof sides; notes: unknown } | null>(null)
  const isFrozen = seen && (waits || plan.state === "applied" || seen.notes === notes.value)
  const [before, after] = isFrozen ? seen.sides : sides

  const on = new Set(chosen.map(({ n }) => n))
  const isOn = ({ n }: Group) => on.has(n)
  const turn = (some: Group[], on: boolean) => {
    const ns = some.flatMap(({ n }) => (on ? needed : leaning)(groups, n))
    setOut((old) => new Set(on ? [...old].filter((n) => !ns.includes(n)) : [...old, ...ns]))
  }
  const controlOf = (some: Group[], label = nameOf(some[0])) => {
    const mine = some.filter(({ n }) => can.has(n))
    // Where none of them can be done, it is said once for all.
    if (waits ? !mine.length : plan.state === "undone" && !some.some(isOn))
      return <small className="since">Changed since. It stays as it is.</small>
    if (!waits || !mayChange) return null
    return <Switch label={label} on={mine.some(isOn)} onChange={(on) => turn(mine, on)} />
  }

  const { first, moves } = inOrder(groups)
  const names = namesWith(chosen)
  const press = async (work: () => Promise<unknown>) => {
    setSeen({ sides: [before, after], notes: notes.value })
    if (await decide(work)) return
    setSeen(seen)
    // It may be that the memory is not any more what the person sees.
    changedHere("memory")
  }
  const hasNext = mayChange && !waits && Boolean(state.value?.counts.plans)
  return (
    <Compare
      title={now.title}
      maps={
        hasTwo
          ? [
              { name: "Before", count: counts.before, ...before },
              { name: "After", count: counts.after, ...after },
            ]
          : [{ name: "Now", count: counts.before, ...before, changes: null }]
      }
      groups={groups}
      near={hasTwo ? (near?.filter(isOn) ?? null) : near}
      onClose={leave}
      lead={
        <>
          {(waits || plan.state === "applied") && <Sum of={now} />}
          <p className="became" data-state={plan.state} role="status">
            {plan.state === "applied" && <Icon name="check" size={16} />}
            {plan.state !== "waiting"
              ? SAID[plan.state](plan)
              : isNewer
                ? `${agentName(plan.agent)} has a newer plan, and this is it. Nothing has changed yet.`
                : `${agentName(plan.agent)} suggests this, ${ago(plan.at)}. Nothing has changed yet.`}
          </p>
        </>
      }
      foot={
        mayChange ? (
          <>
            {problem && <Failed problem={problem} />}
            <MemoryButtons>
              {waits && (
                <>
                  <button
                    className="button strong"
                    data-key="y"
                    disabled={busy || !chosen.length}
                    onClick={() =>
                      void press(() =>
                        api.applyPlan(
                          plan,
                          chosen.map(({ n }) => n),
                        ),
                      )
                    }
                  >
                    Yes, do it
                  </button>
                  <button
                    className="button"
                    data-key="r"
                    disabled={busy}
                    onClick={() => void press(() => api.refusePlan(plan))}
                  >
                    Refuse
                  </button>
                </>
              )}
              {plan.state === "applied" && (
                <button
                  className="button"
                  data-key="z"
                  disabled={busy}
                  onClick={() => void press(() => api.undoPlan(plan))}
                >
                  Undo
                </button>
              )}
              <button className="button" data-key="l" onClick={() => (hasNext ? void nextPlan() : leave())}>
                {waits ? "Later" : hasNext ? "Next plan" : "Close"}
              </button>
              {left > 0 && <small>{left.toLocaleString("en")} left out</small>}
            </MemoryButtons>
          </>
        ) : (
          <Elsewhere />
        )
      }
    >
      {first.map((group) => (
        <Line
          key={group.n}
          n={group.n}
          kind={group.kind}
          about={<Where {...group} />}
          isOff={!isOn(group)}
          control={controlOf([group])}
          onNear={(is) => setNear(is ? [group] : null)}
        >
          <What group={group} names={names} />
        </Line>
      ))}
      <Moves groups={moves} isOn={isOn} controlOf={controlOf} onNear={setNear} names={names} />
    </Compare>
  )
}

/** Where it is, if that is one place. */
function Where({ before, after }: Group) {
  const places = new Map((after.length ? after : before).map(({ place }) => [topicId(place), place]))
  return places.size === 1 && <Place of={[...places.values()][0]} />
}
