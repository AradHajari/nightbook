import { useMemo, useState } from "react"
import { changedHere } from "../api/changes"
import { api } from "../api/client"
import type { Group, Plan } from "../api/types"
import { useLive } from "../api/use-live"
import { Place } from "../branch/branch"
import { agentName } from "../call/say"
import { askFor, useHost } from "../host/use-host"
import { topicId } from "../map/tree"
import { Elsewhere } from "../parts/elsewhere"
import { Icon } from "../parts/icon"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Switch } from "../parts/parts"
import { go } from "../route"
import { useAct } from "../settings/use-act"
import { useVixiMemory } from "../vixi-memory"
import { ago } from "../words"
import { Line, Moves, What } from "./change"
import { Compare, NotYet, Sum } from "./compare"
import { countsWith, inOrder, leaning, needed, possible, sidesOf, titleOf } from "./plan"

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

/** The plan with this id, or the one that took its place. */
async function latest(id: string): Promise<Plan> {
  const plan = await api.plan(id)
  return plan.state === "withdrawn" && plan.next ? latest(plan.next) : plan
}

export function PlanView({ id }: { id: string }) {
  const { value: plan, problem, again } = useLive(`plan:${id}`, ["memory", "activity"], () => latest(id))
  const { notes } = useVixiMemory()
  if (!plan || !notes.value) return <NotYet problem={problem} again={again} onClose={leave} />
  return <Shown key={plan.id} plan={plan} isNewer={plan.id !== id} />
}

const SAID: Record<Exclude<Plan["state"], "waiting">, string> = {
  applied: "Done. Your memory looks like this now.",
  refused: "You refused this. Nothing was changed.",
  withdrawn: "This plan was taken back. Nothing was changed.",
  outdated: "Your memory has changed since, so this cannot be done any more.",
  undone: "Undone. Everything is as it was before.",
}

function Shown({ plan, isNewer }: { plan: Plan; isNewer: boolean }) {
  const { notes, state } = useVixiMemory()
  const { canChange } = useHost()
  const { act, problem, busy } = useAct("memory")
  const [out, setOut] = useState<ReadonlySet<number>>(new Set())
  const [near, setNear] = useState<Group[] | null>(null)
  const { groups } = plan
  const waits = plan.state === "waiting"

  const can = useMemo(() => possible(groups), [groups])
  const chosen = useMemo(
    () => groups.filter(({ n }) => !waits || (can.has(n) && !out.has(n))),
    [groups, waits, can, out],
  )
  const counts = countsWith(plan, chosen)
  const sidesWith = useMemo(() => sidesOf(plan, notes.value!), [plan, notes.value])
  const now = useMemo(() => sidesWith(chosen), [sidesWith, chosen])
  // What the person said yes to, they go on seeing just so.
  const [seen, setSeen] = useState<typeof now | null>(null)
  const sides = seen ?? now

  const isOn = (group: Group) => chosen.includes(group)
  const turn = (some: Group[], on: boolean) => {
    const ns = some.flatMap(({ n }) => (on ? needed : leaning)(groups, n))
    setOut((old) => new Set(on ? [...old].filter((n) => !ns.includes(n)) : [...old, ...ns]))
  }
  const controlOf = (some: Group[], label = nameOf(some[0])) => {
    const mine = some.filter(({ n }) => can.has(n))
    if (!waits) return null
    if (!mine.length) return <small className="since">Changed since. It stays as it is.</small>
    if (!canChange) return null
    return <Switch label={label} on={mine.some(isOn)} onChange={(on) => turn(mine, on)} />
  }
  const nameOf = ({ before, after, to = [] }: Group) => (after[0] ?? before[0])?.title ?? to.at(-1)!
  const placeOf = (place: string[]) => {
    const topic = chosen.find(({ from }) => from && topicId(from) === topicId(place.slice(0, from.length)))
    return topic ? [...topic.to!, ...place.slice(topic.from!.length)] : place
  }

  const { first, moves } = inOrder(groups)
  const press = async (work: () => Promise<unknown>) => {
    setSeen(sides)
    if (await act(work)) return
    setSeen(null)
    // It may be that the plan is not any more what the person sees.
    changedHere("memory")
  }
  const hasNext = !waits && Boolean(state.value?.counts.plans)
  const left = groups.length - chosen.length
  return (
    <Compare
      title={titleOf(plan)}
      names={[
        ["Before", counts.before],
        ["After", counts.after],
      ]}
      sides={sides}
      groups={groups}
      near={near?.filter(isOn) ?? null}
      onClose={leave}
      lead={
        <>
          <Sum counts={counts} />
          <p className="became" data-state={plan.state} role="status">
            {plan.state === "applied" && <Icon name="check" size={16} />}
            {plan.state !== "waiting"
              ? SAID[plan.state]
              : isNewer
                ? `${agentName(plan.agent)} has a newer plan, and this is it. Nothing has changed yet.`
                : `${agentName(plan.agent)} suggests this, ${ago(plan.at)}. Nothing has changed yet.`}
          </p>
        </>
      }
      foot={
        canChange ? (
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
                          plan.id,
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
                    onClick={() => void press(() => api.endPlan(plan.id, "refuse"))}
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
                  onClick={() => void press(() => api.endPlan(plan.id, "undo"))}
                >
                  Undo
                </button>
              )}
              <button className="button" data-key="l" onClick={() => (hasNext ? void nextPlan() : leave())}>
                {waits ? "Later" : hasNext ? "Next plan" : "Close"}
              </button>
              {waits && left > 0 && <small>{left.toLocaleString("en")} left out</small>}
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
          about={group.kind !== "topic" && <Place of={(group.after[0] ?? group.before[0]).place} />}
          isOff={!isOn(group)}
          control={controlOf([group])}
          onNear={(is) => setNear(is ? [group] : null)}
        >
          <What group={group} placeOf={placeOf} />
        </Line>
      ))}
      <Moves groups={moves} isOn={isOn} controlOf={controlOf} onNear={setNear} />
    </Compare>
  )
}
