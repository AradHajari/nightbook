import { useEffect, useLayoutEffect, useMemo, useRef, useState } from "react"
import { changed } from "../api/changes"
import { api, asProblem } from "../api/client"
import { Branches } from "../branch/branch"
import type { Act, Branch } from "../branch/branch-of"
import type { ToolCall } from "../host/host"
import { beSoHigh, useHost } from "../host/use-host"
import { backFrom } from "../marks"
import type { Route } from "../route"
import { readCall } from "./call"
import { say, type Saying } from "./say"
import { useAround } from "./use-around"

/** Until something is known a card is as high as one with one memory. */
export const CARD_HEIGHT = 142
const JUST_NOW = 15_000
const LONG_ENOUGH_TO_READ = 6000
/** So many are shown at once. The others come with a click. */
const FEW = 6

type Props = {
  told: ToolCall
  /** Shows more in the same chat, and says whether that was possible. */
  onOpen: (route: Route) => Promise<boolean>
}

/** What one call of an agent did with the memory: the memories themselves, where they are on the map. */
export function CallCard({ told, onOpen }: Props) {
  const { canGrow } = useHost()
  const card = useRef<HTMLElement>(null)
  const body = useRef<HTMLDivElement>(null)
  const call = useMemo(() => readCall(told), [told])
  const { around, offline, ask, askIfOld } = useAround(call, card)
  const { undos, problem, complain, act } = useActs(ask)
  const [opened, setOpened] = useState<readonly string[]>([])
  const [isWhole, setWhole] = useState(false)

  // That it is new turns out with its result, and stays so while it is shown.
  const isNew = useRef(false)
  isNew.current ||= told.live || (call?.at ?? 0) > Date.now() - JUST_NOW

  // Between the words an agent is saving and the first answer about them nothing blinks.
  const last = useRef<Saying | null>(null)
  const now = call && say(call, around, offline, undos)
  const isComing = call?.state === "done" && !around && !offline
  if (now && !(isComing && last.current?.is === "branches")) last.current = now
  const saying = last.current

  const all = saying?.is === "branches" ? saying.branches.flatMap(({ leaves }) => leaves) : []
  const isOne = all.length === 1
  useLayoutEffect(() => {
    // The room for a sentence is held until it is known.
    const least = isComing && isOne ? CARD_HEIGHT : 0
    const tell = () => beSoHigh(Math.max(least, Math.ceil(body.current!.getBoundingClientRect().height)))
    const grown = new ResizeObserver(tell)
    grown.observe(body.current!)
    return () => grown.disconnect()
  }, [isComing, isOne])

  const hidden = isWhole || all.length <= FEW + 1 ? 0 : all.length - FEW
  const toggle = (id: string) =>
    setOpened((was) => (was.includes(id) ? was.filter((one) => one !== id) : [...was, id]))
  const openMap = async () => {
    const at = opened.findLast((id) => all.some((one) => one.id === id)) ?? all[0]?.id
    // What is only being saved is not on the map yet.
    if (!(await onOpen(at ? { page: "note", id: at } : { page: "home" })))
      complain("Run nightbook open to see it.")
  }
  return (
    <article className="call" ref={card} data-is={saying?.is} onPointerEnter={askIfOld} onFocus={askIfOld}>
      <div className="call-body" ref={body}>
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
                  Open map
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
              onAct={(id, what) => void act(id, what)}
              arrives={isNew.current}
            />
            {hidden > 0 && (
              <button className="link call-more" onClick={() => setWhole(true)}>
                {hidden} more
              </button>
            )}
            {(problem ?? saying.after) && <p className="call-after">{problem ?? saying.after}</p>}
          </>
        )}
      </div>
    </article>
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

/** Approving and forgetting in the card itself, and taking it back. */
function useActs(ask: () => Promise<unknown>) {
  const [undos, setUndos] = useState<ReadonlyMap<string, Act>>(new Map())
  const [problem, setProblem] = useState<string | null>(null)
  const complain = (text: string) => {
    setProblem(text)
    setTimeout(() => setProblem(null), LONG_ENOUGH_TO_READ)
  }
  const isBusy = useRef(false)
  const pressed = useRef<string | null>(null)
  const act = async (id: string, { label, marks }: Act) => {
    if (isBusy.current) return
    isBusy.current = true
    try {
      const { hid = [] } = (await api.mark(marks)) ?? {}
      pressed.current = id
      await ask()
      changed("memory")
      setUndos((old) => {
        const next = new Map(old)
        if (label === "Undo") next.delete(id)
        else next.set(id, { label: "Undo", marks: backFrom(marks, hid) })
        return next
      })
    } catch (cause) {
      complain(asProblem(cause).message)
    } finally {
      isBusy.current = false
    }
  }
  useEffect(() => {
    // The button that was pressed is gone.
    if (!pressed.current) return
    document.querySelector<HTMLElement>(`[data-id="${pressed.current}"] [data-act]`)?.focus()
    pressed.current = null
  }, [undos])
  return { undos, problem, complain, act }
}
