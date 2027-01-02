import { useMemo, useState, type ReactNode } from "react"
import { changedHere } from "../api/changes"
import { api } from "../api/client"
import type { Checkpoint, Group, Seen, WayBack } from "../api/types"
import { useLive } from "../api/use-live"
import { topicId } from "../map/tree"
import { Icon } from "../parts/icon"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Switch } from "../parts/parts"
import { go } from "../route"
import { useAct } from "../settings/use-act"
import { useVixiMemory } from "../vixi-memory"
import { clock, count, onDay } from "../words"
import { Compare, NotYet, type Named } from "./compare"
import { rowsOf, type Row } from "./plain"
import { ALONE, sidesOf } from "./plan"
import { Rows } from "./rows"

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
    ...{ n: n++, kind, before, after, ...ALONE },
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
  const [near, setNear] = useState<number | null>(null)
  const { moves, others, since } = useMemo(() => groupsOf(back), [back])
  const groups = useMemo(() => [...moves, ...others, ...since], [moves, others, since])
  const gone = useMemo(() => since.filter(({ before: [one] }) => without.has(one.id)), [since, without])
  const chosen = useMemo(() => [...moves, ...others, ...gone], [moves, others, gone])
  const sidesWith = useMemo(() => sidesOf(groups, notes.value!, false), [groups, notes.value])
  const [before, after] = useMemo(() => sidesWith(chosen), [sidesWith, chosen])
  const isSame = !chosen.length
  const maps: [Named] | [Named, Named] = isSame
    ? [{ name: "Now", ...before, changes: null }]
    : [
        { name: "Now", ...before },
        { name: "After", ...after },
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
      near={near === null ? null : groups.filter(({ n }) => n === near)}
      onClose={leave}
      lead={
        <p className="quiet">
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
          many={since.length}
          lead={
            since.length === 1 ? "It stays, unless you turn it off." : "They stay. Turn off what should go."
          }
        >
          <Rows
            of={since.flatMap((group) => {
              const isGone = without.has(group.before[0].id)
              return rowsOf([group]).map((row) => ({ ...row, isGone, line: isGone ? "Goes" : "Stays" }))
            })}
            controlOf={(row) => {
              const [one] = since.find(({ n }) => n === row.n)!.before
              return <Switch label={one.title} on={!row.isGone} onChange={(on) => keep(one, on)} />
            }}
          />
        </Rest>
      )}
      <Rows of={rowsOf([...others, ...moves]).map(asThen)} sides={["Now", "After"]} onNear={setNear} />
      {back.stays.length > 0 && (
        <Rest
          name="corrected by you since then"
          many={back.stays.length}
          lead={back.stays.length === 1 ? "It stays as you wrote it." : "They stay as you wrote them."}
        >
          <Rows of={rowsOf(back.stays.map(staying)).map((row) => ({ ...row, line: "", old: [] }))} />
        </Rest>
      )}
    </Compare>
  )
}

/** As it would be after going back. */
function asThen(row: Row): Row {
  if (row.line === "New in") return { ...row, line: "Comes back", place: [] }
  if (row.isGone) return { ...row, line: "Goes" }
  return { ...row, line: row.line.replace(/^Now called (.*)$/, "Back to “$1”").replace(/^Now/, "Back") }
}

const staying = (one: Seen, i: number): Group => ({
  ...{ n: -1 - i, kind: "move", before: [one], after: [one], ...ALONE },
})

/** So many stand there one by one. More are one line that opens, so that what follows is seen. */
const FEW = 3

type RestProps = { name: string; lead: string; many: number; children: ReactNode }

function Rest({ name, lead, many, children }: RestProps) {
  const [isOpen, setOpen] = useState(many <= FEW)
  return (
    <section className="change">
      <h2>
        {many.toLocaleString("en")} {name}
      </h2>
      {many <= FEW ? (
        <p className="quiet">{lead}</p>
      ) : (
        <button className="fold" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
          <span className="fold-said">{lead}</span>
          <Icon name="open" size={16} />
        </button>
      )}
      {isOpen && children}
    </section>
  )
}
