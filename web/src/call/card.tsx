import { useRef, useState } from "react"
import { Branches } from "../branch/branch"
import type { Branch } from "../branch/branch-of"
import { readAround } from "../branch/read-around"
import { useHost } from "../host/use-host"
import { Command, OPEN } from "../parts/parts"
import type { Route } from "../route"
import type { Call } from "./call"
import { CardFrame } from "./frame"
import { say, type Saying } from "./say"
import { useFresh } from "./use-fresh"

/** Until something is known a card is as high as one with one memory. */
export const CARD_HEIGHT = 142
/** So many are shown at once. The others come with a click. */
const FEW = 6

export type Props = {
  call: Call
  /** It has just come. */
  isNew: boolean
  /** Shows more in the same chat, and says whether that was possible. */
  onOpen: (route: Route) => Promise<boolean>
}

/** What one call of an agent found in the memory, or is doing there: the memories themselves, where they are on the map. */
export function CallCard({ call, isNew, onOpen }: Omit<Props, "call"> & { call: Call | null }) {
  const { canGrow } = useHost()
  const card = useRef<HTMLElement>(null)
  const isDone = call?.state === "done" || call?.state === "failed"
  const ids = isDone ? call.notes.map(({ id }) => id) : []
  const { fresh: around, offline, askIfOld } = useFresh(ids.join(), card, () => readAround(ids))
  const [opened, setOpened] = useState<readonly string[]>([])
  const [isWhole, setWhole] = useState(false)
  const [isStuck, setStuck] = useState(false)

  // Between the words an agent is saving and the first answer about them nothing blinks.
  const last = useRef<Saying | null>(null)
  const next = call && say(call, around, offline)
  const isComing = call?.state === "done" && !around && !offline
  if (next && !(isComing && last.current?.is === "branches")) last.current = next
  const saying = last.current

  const all = saying?.is === "branches" ? saying.branches.flatMap(({ leaves }) => leaves) : []
  const isOne = all.length === 1
  const hidden = isWhole || all.length <= FEW + 1 ? 0 : all.length - FEW
  const toggle = (id: string) =>
    setOpened((was) => (was.includes(id) ? was.filter((one) => one !== id) : [...was, id]))
  const openMap = async () => {
    const at = opened.findLast((id) => all.some((one) => one.id === id)) ?? all[0]?.id
    setStuck(!(await onOpen(at ? { page: "note", id: at } : { page: "home" })))
  }
  return (
    // The room for a sentence is held until it is known.
    <CardFrame card={card} is={saying?.is} least={isComing && isOne ? CARD_HEIGHT : 0} onLook={askIfOld}>
      {saying?.is === "line" && <p className="call-line">{saying.text}</p>}
      {(saying === null || saying.is === "wait") && (
        <Bones head={saying?.head} leaves={saying?.leaves ?? 1} />
      )}
      {saying?.is === "branches" && (
        <>
          <header>
            <h2>{saying.head}</h2>
            {canGrow && !offline && (
              <button className="link" onClick={() => void openMap()}>
                View map
              </button>
            )}
          </header>
          <Branches
            of={
              hidden
                ? firstOf(
                    saying.branches,
                    all.slice(0, FEW).map(({ id }) => id),
                  )
                : saying.branches
            }
            open={new Set(isOne ? [all[0].id] : opened)}
            onPress={isOne ? undefined : toggle}
            arrives={isNew}
          />
          {hidden > 0 && (
            <button className="link call-more" onClick={() => setWhole(true)}>
              {hidden} more
            </button>
          )}
          {saying.after && <p className="call-after">{saying.after}</p>}
          {isStuck && (
            <p className="call-after">
              To see the map, run <Command>{OPEN}</Command>
            </p>
          )}
        </>
      )}
    </CardFrame>
  )
}

const firstOf = (branches: Branch[], ids: string[]) =>
  branches
    .map((branch) => ({ ...branch, leaves: branch.leaves.filter(({ id }) => ids.includes(id)) }))
    .filter(({ leaves }) => leaves.length)

/** Holds the room for what comes, line for line. */
function Bones({ head, leaves }: { head?: string; leaves: number }) {
  return (
    <div className="bones">
      <header>
        <h2>{head ?? <i />}</h2>
      </header>
      <div className="branch">
        <p className="place">
          <i />
        </p>
        {Array.from({ length: Math.min(leaves, FEW) }, (_, i) => (
          <p className="memory-title" key={i}>
            <i />
          </p>
        ))}
        {leaves === 1 && (
          <p className="memory-text">
            <i />
            <i />
          </p>
        )}
      </div>
    </div>
  )
}
