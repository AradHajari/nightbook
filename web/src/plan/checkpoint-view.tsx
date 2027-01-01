import { useMemo, useState, type ReactNode } from "react"
import { changedHere } from "../api/changes"
import { api } from "../api/client"
import type { Checkpoint, Group, Seen, WayBack } from "../api/types"
import { useLive } from "../api/use-live"
import { Place } from "../branch/branch"
import { topicId } from "../map/tree"
import { Icon } from "../parts/icon"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Switch } from "../parts/parts"
import { go } from "../route"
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
function groupsOf({ back, change, goes, since }: WayBack) {
  let n = 0
  const group = (kind: Group["kind"], before: Seen[], after: Seen[]): Group => ({
    ...{ n: n++, kind, before, after },
    ...{ with: [], outdated: false },
  })
  const topic = ({ before, after }: Group) => topicId([...before, ...after][0].place)
  return {
    moves: change.map(({ now, then }) => group("move", [now], [then])),
    // What goes stands beside what comes back in its place.
    others: [
      ...goes.map((one) => group("forget", [one], [])),
      ...back.map((one) => group("add", [], [one])),
    ].sort((a, b) => topic(a).localeCompare(topic(b))),
    since: since.map((one) => group("forget", [one], [])),
  }
}

function Shown({ back, checkpoint }: { back: WayBack; checkpoint: Checkpoint }) {
  const { notes, tell, fail } = useVixiMemory()
  const { act, problem, busy } = useAct("memory")
  /** What was saved since stays, unless the person says something else. */
  const [without, setWithout] = useState<ReadonlySet<string>>(new Set())
  const [near, setNear] = useState<Group[] | null>(null)
  const { moves, others, since } = useMemo(() => groupsOf(back), [back])
  const groups = useMemo(() => [...moves, ...others, ...since], [moves, others, since])
  const chosen = useMemo(
    () => [...moves, ...others, ...since.filter(({ before: [one] }) => without.has(one.id))],
    [moves, others, since, without],
  )
  const sidesWith = useMemo(() => sidesOf({ state: "waiting", groups }, notes.value!), [groups, notes.value])
  const sides = useMemo(() => sidesWith(chosen), [sidesWith, chosen])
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
      title={checkpoint.why}
      names={[
        ["Now", now],
        ["After", now + back.back.length - back.goes.length - without.size],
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
      }
    >
      {since.length > 0 && (
        <Rest
          name="saved since then"
          lead={
            since.length === 1 ? "It stays, unless you turn it off." : "They stay. Turn off what should go."
          }
        >
          {since.map((group) => {
            const [one] = group.before
            const isOn = !without.has(one.id)
            return (
              <Inner
                key={one.id}
                n={group.n}
                isOff={!isOn}
                control={<Switch label={one.title} on={isOn} onChange={(on) => keep(one, on)} />}
              >
                <Memory of={one} place={one.place} />
              </Inner>
            )
          })}
        </Rest>
      )}
      {others.map((group) => (
        <Line
          key={group.n}
          n={group.n}
          kind={group.kind}
          name={group.kind === "add" ? "Comes back" : "Goes"}
          about={<Place of={(group.after[0] ?? group.before[0]).place} />}
          onNear={(is) => setNear(is ? [group] : null)}
        >
          <What group={group} />
        </Line>
      ))}
      <Moves isBack groups={moves} onNear={setNear} />
      {back.stays.length > 0 && (
        <Rest
          name="corrected by you since then"
          lead={back.stays.length === 1 ? "It stays as you wrote it." : "They stay as you wrote them."}
        >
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

/** So many stand there one by one. More are one line that opens, so that what follows is seen. */
const FEW = 3

type RestProps = { name: string; lead: string; children: ReactNode[] }

function Rest({ name, lead, children }: RestProps) {
  const [isOpen, setOpen] = useState(children.length <= FEW)
  return (
    <li className="change">
      <h2>
        {children.length.toLocaleString("en")} {name}
      </h2>
      {children.length <= FEW ? (
        <p className="quiet">{lead}</p>
      ) : (
        <button className="fold" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
          <span className="fold-said">{lead}</span>
          <Icon name="open" size={16} />
        </button>
      )}
      {isOpen && <ul className="inners">{children}</ul>}
    </li>
  )
}
