import { useMemo, useState } from "react"
import { changedHere } from "../api/changes"
import { api } from "../api/client"
import type { Checkpoint, Group, Seen, WayBack } from "../api/types"
import { useLive } from "../api/use-live"
import { Place } from "../branch/branch"
import { useHost } from "../host/use-host"
import { Elsewhere } from "../parts/elsewhere"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Switch } from "../parts/parts"
import { go } from "../route"
import { nameOf } from "../settings/checkpoints"
import { useAct } from "../settings/use-act"
import { useVixiMemory } from "../vixi-memory"
import { clock, count, onDay } from "../words"
import { Inner, Line, Memory, Moves, What } from "./change"
import { Compare, NotYet } from "./compare"
import { sidesOf } from "./plan"

const leave = () => go({ page: "checkpoints" })

/** The map as it is now, and as it was at a checkpoint. */
export function CheckpointView({ id }: { id: string }) {
  const { notes } = useVixiMemory()
  const { value, problem, again } = useLive(`checkpoint:${id}`, ["memory"], async () => {
    const [back, { checkpoints }] = await Promise.all([api.checkpoint(id), api.checkpoints()])
    return { back, checkpoint: checkpoints.find((one) => one.id === id)! }
  })
  if (!value || !notes.value) return <NotYet problem={problem} again={again} onClose={leave} />
  return <Shown {...value} />
}

/** What goes back is a plan too: it is shown in the same way. */
function groupsOf({ back, change, since }: WayBack) {
  const group = (kind: Group["kind"], before: Seen[], after: Seen[]) => ({ kind, before, after })
  const groups = [
    ...change.map(({ now, then }) => group(now.text === then.text ? "move" : "reword", [now], [then])),
    ...back.map((one) => group("add", [], [one])),
    ...since.map((one) => group("forget", [one], [])),
  ]
  return groups.map((one, n): Group => ({ ...one, n, with: [], outdated: false }))
}

function Shown({ back, checkpoint }: { back: WayBack; checkpoint: Checkpoint }) {
  const { notes, tell, fail } = useVixiMemory()
  const { canChange } = useHost()
  const { act, problem, busy } = useAct("memory")
  /** What was saved since stays, unless the person says something else. */
  const [without, setWithout] = useState<ReadonlySet<string>>(new Set())
  const [near, setNear] = useState<Group[] | null>(null)
  const groups = useMemo(() => groupsOf(back), [back])
  const chosen = useMemo(
    () => groups.filter(({ kind, before }) => kind !== "forget" || without.has(before[0].id)),
    [groups, without],
  )
  const sidesWith = useMemo(() => sidesOf({ state: "waiting", groups }, notes.value!), [groups, notes.value])
  const sides = useMemo(() => sidesWith(chosen), [sidesWith, chosen])
  const of = (...kinds: Group["kind"][]) => groups.filter(({ kind }) => kinds.includes(kind))
  const [others, since] = [of("add", "reword"), of("forget")]
  const isSame = !groups.length
  const now = notes.value!.length

  const goBack = async () => {
    await act(async () => {
      const before = (await api.goBackTo(checkpoint.id, [...without])).checkpoint
      const undo = () =>
        api.goBackTo(before, []).then(() => {
          changedHere("memory")
          tell("Your map is as it was before you went back")
        }, fail)
      tell("You went back to this checkpoint", () => void undo())
      go({ page: "home" })
    })
  }
  const keep = ({ id }: Seen, on: boolean) => {
    const next = new Set(without)
    if (on) next.delete(id)
    else next.add(id)
    setWithout(next)
  }
  return (
    <Compare
      title={nameOf(checkpoint)}
      names={[
        ["Now", now],
        ["After", now + back.back.length - without.size],
      ]}
      sides={sides}
      groups={groups}
      near={near}
      onClose={leave}
      lead={
        <p className="became">
          Your map {onDay(checkpoint.at)} at {clock(checkpoint.at)}, with{" "}
          {count(checkpoint.memories, "memory", "memories")}.{" "}
          {isSame ? "It is the same now." : "Nothing has changed yet."}
        </p>
      }
      foot={
        canChange ? (
          <>
            {problem && <Failed problem={problem} />}
            <MemoryButtons>
              {!isSame && (
                <button className="button strong" data-key="g" disabled={busy} onClick={() => void goBack()}>
                  Go back to this
                </button>
              )}
              <button className="button" data-key="l" onClick={leave}>
                {isSame ? "Close" : "Leave it as it is"}
              </button>
            </MemoryButtons>
          </>
        ) : (
          <Elsewhere />
        )
      }
    >
      {others.map((group) => (
        <Line
          key={group.n}
          n={group.n}
          kind={group.kind}
          name={group.kind === "add" ? "Comes back" : "Said as before"}
          about={<Place of={group.after[0].place} />}
          onNear={(is) => setNear(is ? [group] : null)}
        >
          <What group={group} />
        </Line>
      ))}
      <Moves name="Moves back" groups={of("move")} onNear={setNear} />
      {since.length > 0 && (
        <Rest title="Saved since then" lead="They stay. Turn off what should go.">
          {since.map((group) => {
            const [one] = group.before
            const isOn = !without.has(one.id)
            return (
              <Inner
                key={one.id}
                n={group.n}
                isOff={!isOn}
                control={canChange && <Switch label={one.title} on={isOn} onChange={(on) => keep(one, on)} />}
              >
                <Memory of={one} place={one.place} />
              </Inner>
            )
          })}
        </Rest>
      )}
      {back.stays.length > 0 && (
        <Rest title="Corrected by you since then" lead="They stay as you wrote them.">
          {back.stays.map((one) => (
            <Inner key={one.id}>
              <Memory of={one} place={one.place} />
            </Inner>
          ))}
        </Rest>
      )}
    </Compare>
  )
}

const Rest = ({ title, lead, children }: { title: string; lead: string; children: React.ReactNode }) => (
  <li className="change">
    <h2>{title}</h2>
    <p className="quiet">{lead}</p>
    <ul className="inners">{children}</ul>
  </li>
)
