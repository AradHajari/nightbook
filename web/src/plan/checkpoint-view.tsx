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
import { Compare, NotYet, type Named } from "./compare"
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
    ...{ also: [], with: [], outdated: false },
  })
  const topic = ({ before, after }: Group) => topicId([...before, ...after][0].place)
  return {
    moves: change.map(({ now, then }) => group("move", [now], [then])),
    // What goes stands beside what comes back in its place.
    others: [
      ...goes.map((one) => group("forget", [one], [])),
      // It comes back with all that it was about.
      ...back.map((one) => group("add", [], [{ ...one, about: [] }])),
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
  const gone = useMemo(() => since.filter(({ before: [one] }) => without.has(one.id)), [since, without])
  const chosen = useMemo(() => [...moves, ...others, ...gone], [moves, others, gone])
  const sidesWith = useMemo(() => sidesOf({ state: "waiting", groups }, notes.value!), [groups, notes.value])
  const [before, after] = useMemo(() => sidesWith(chosen), [sidesWith, chosen])
  const now = notes.value!.length
  const then = now + back.back.length - back.goes.length - gone.length
  const isSame = !chosen.length
  const maps: [Named] | [Named, Named] = isSame
    ? [{ name: "Now", count: now, ...before, changes: null }]
    : [
        { name: "Now", count: now, ...before },
        { name: "After", count: then, ...after },
      ]

  const goBack = async () => {
    const isBack = await act(async () => {
      const without = gone.map(({ before: [one] }) => one.id)
      const { checkpoint: kept } = await api.goBackTo(checkpoint.id, without, back.mark)
      const { mark } = await api.checkpoint(kept)
      const undo = () =>
        api.goBackTo(kept, [], mark).then(
          () => {
            changedHere("memory")
            tell("Your map is as it was before you went back")
          },
          (cause) => {
            fail(cause)
            go({ page: "checkpoint", id: kept })
          },
        )
      tell("You went back to this checkpoint", () => void undo())
      go({ page: "home" })
    })
    // It may be that the memory is not any more what the person sees.
    if (!isBack) changedHere("memory")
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
      maps={maps}
      groups={groups}
      near={near}
      onClose={leave}
      lead={
        <p className="became">
          Your map {onDay(checkpoint.at)} at {clock(checkpoint.at)}, with{" "}
          {count(checkpoint.memories, "memory", "memories")}.{" "}
          {groups.length ? !isSame && "Nothing has changed yet." : "It is the same now."}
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
