import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent,
} from "react"
import { Branches } from "../branch/branch"
import { branchesOf, type Below, type Leaf } from "../branch/branch-of"
import { headOf, leavesOf, wasOf } from "../call/say"
import { inkOf } from "../map/colours"
import { Icon } from "../parts/icon"
import { useCountdown } from "../parts/use-countdown"
import { useTheme } from "../theme"
import type { Content } from "./content"
import { ask } from "./native"
import { firstInView, Steps } from "./steps"
import { answered, useAnswers, type Answer } from "./use-answers"
import { useFloat, type FloatActions } from "./use-float"
import { useDrag, usePointer } from "./use-window"

const FADE = 0.16
/** So long each is shown. An answer is seen for a moment, and longer if nothing comes after it. */
const TIME = { one: 7000, itself: 6000, lookup: 6000, oneOfMany: 4000, answered: 2000, last: 4000 }
/** A longer sentence gets the time it takes to read it. */
const LONG = 80
const PER_LETTER = 40
/** Of a lookup no more than so many come by themselves. The arrows lead to the others. */
const FOUND = 5
/** So many titles are in view. */
const ROOM = 3
/** A longer sentence is cut after so many lines, and read in the big window. */
const LINES = 6
const READ = { label: "Read all of it", marks: [] }
const TOOL = { saved: "remember", forgotten: "forget", found: "recall", moved: "move" } as const

export function Float() {
  const float = useFloat()
  const over = usePointer()
  const drag = useDrag()
  const [menu, setMenu] = useState(false)
  const { shown, visible, leaving } = float
  useEffect(() => {
    if (!over) setMenu(false)
  }, [shown?.key, over])
  if (!shown) return null
  return (
    <main
      className="float"
      data-visible={(visible && !leaving) || undefined}
      data-over={over || undefined}
      {...drag}
    >
      <Card key={shown.key} content={shown} float={float} runs={visible && !leaving && !menu} over={over} />
      <MenuButton isOpen={menu} onToggle={setMenu} />
      {menu && <Menu float={float} inPictures={shown.inPictures} onDone={() => setMenu(false)} />}
    </main>
  )
}

type CardProps = { content: Content; float: FloatActions; runs: boolean; over: boolean }

/** What an agent saved, forgot or used, one after the other, each where it is on the map. */
function Card({ content, float, runs, over }: CardProps) {
  const { kind, order, did, process } = content
  const box = useRef<HTMLElement>(null)
  // Once is enough, also when it stepped aside and is back.
  const arrived = useRef(false)
  arrived.current ||= float.visible
  const [cut, setCut] = useState<string | null>(null)
  const [current, show] = useState(order[0])
  const { answers, decide, approveItself, undo } = useAnswers()
  const around = useMemo(() => answered(content.around, answers), [content.around, answers])

  // The current one is known by its id, because others can come and go meanwhile.
  const at = Math.max(0, order.indexOf(current))
  const id = order[at]
  const note = around.notes.map(({ note, newer }) => newer ?? note).find((one) => one.id === id)!
  const answer = answers.get(id) ?? null
  const isAsked =
    kind !== "forgotten" && !note.confirmed && !note.accepted && !note.hidden && answer !== "failed"
  const disagrees = note.conflictsWith.length > 0
  // Nobody can say yes in silence to what they could not read.
  const maySettle = kind === "saved" && content.approvesItself
  const approvesItself = maySettle && isAsked && !answer && !disagrees && cut !== id

  // Each thing the agent touched has its time, also one that somebody went past. Then the card goes.
  const seen = useRef(new Set<string>())
  const turns = order.slice(0, kind === "found" ? FOUND : undefined)
  const left = turns.filter((one) => one !== id && !seen.current.has(one))
  const goOn = () => {
    seen.current.add(id)
    const next = left.find((one) => turns.indexOf(one) > turns.indexOf(id)) ?? left[0]
    if (next) show(next)
    else void float.next()
  }
  const end = async () => {
    if (!approvesItself || !(await approveItself(id))) goOn()
  }
  const isSettled = answer === "approved" || answer === "forgotten"
  const isLookup = kind === "found" || kind === "moved"
  const forLookup = turns.length > 1 ? TIME.oneOfMany : TIME.lookup
  const forOne = approvesItself ? TIME.itself : isLookup ? forLookup : TIME.one
  const time = isSettled
    ? TIME[left.length ? "answered" : "last"]
    : forOne + Math.max(0, note.text.length - LONG) * PER_LETTER
  const turn = `${id} ${answer}`
  // Who answers goes through them, so the next one comes under the pointer too.
  const goesOn = runs && (!over || (isSettled && left.length > 0))
  useCountdown({ ms: time, what: turn, runs: goesOn }, () => void end())

  const dark = useTheme() === "dark"
  useLayoutEffect(() => {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches
    const height = () => Math.ceil(box.current!.getBoundingClientRect().height)
    const show = () => ask({ do: "show", process, height: height(), dark, fade: still ? 0 : FADE })
    show()
    const resized = new ResizeObserver(show)
    resized.observe(box.current!)
    return () => resized.disconnect()
  }, [process, dark])

  const belowOf = ({ id: one, below, gone }: Leaf): Below | null => {
    const answer = answers.get(one)
    if (answer && answer !== "waits") return { text: SAID[answer] }
    if (kind === "forgotten") return { text: gone ? "Forgotten" : "You brought it back" }
    if (one === id && approvesItself) return { text: over ? "Paused" : "Approves by itself" }
    return below
  }
  const first = firstInView(at, order.length, ROOM)
  const inView = order.slice(first, first + ROOM)
  const leaves = leavesOf(around.notes, { ...around, mayChange: false }, { tool: TOOL[kind] })
    .filter((leaf) => inView.includes(leaf.id))
    .map((leaf) => {
      const below = belowOf(leaf)
      return cut === leaf.id ? { ...leaf, below: { text: "", ...below, acts: [READ] } } : { ...leaf, below }
    })
  const who = did.get(id)!
  const together = order.filter((one) => headOf(did.get(one)!, 1) === headOf(who, 1)).length
  const was = kind === "moved" ? wasOf(note) : null
  const open = (id: string) => void float.open({ page: "note", id })
  const canUndo = isSettled || (kind === "forgotten" && note.hidden)
  return (
    <article ref={box} className="card" data-kind={kind}>
      <header>
        <h1>{headOf(who, together, was)}</h1>
        <button className="link" onClick={() => open(id)}>
          Open map
        </button>
      </header>
      <Branches
        of={branchesOf(leaves, order.length === 1 ? around.near : [])}
        open={new Set([id])}
        onPress={(one) => (one === id ? open(id) : show(one))}
        lines={LINES}
        onCut={(isCut) => setCut(isCut ? id : null)}
        onAct={open}
        arrives={arrived.current}
        oneByOne
      />
      {(!isLookup || isAsked || canUndo || order.length > 1) && (
        <div className="actions">
          {isAsked && (
            <>
              <button
                className="button strong"
                onClick={once(() => (disagrees ? open(id) : decide(id, "confirmed")))}
              >
                {disagrees ? "Compare" : "Approve"}
              </button>
              <button className="button" onClick={once(() => decide(id, "hidden"))}>
                Forget
              </button>
            </>
          )}
          {canUndo && (
            <button className="button" onClick={once(() => undo(id, [{ id, field: "hidden", on: false }]))}>
              Undo
            </button>
          )}
          <Steps at={at} of={order.length} onStep={(by) => show(order.at((at + by) % order.length)!)} />
        </div>
      )}
      {approvesItself && (
        <i
          key={turn}
          className="time"
          style={{ "--time": `${time}ms`, "--ink": inkOf(note.place[0]) } as CSSProperties}
          data-runs={goesOn || undefined}
        />
      )}
    </article>
  )
}

const SAID: Record<Exclude<Answer, "waits">, string> = {
  approved: "Approved",
  forgotten: "Forgotten",
  failed: "That did not work. It waits in Nightbook.",
}

/** The second click of a double one would answer for the next memory. */
const once = (act: () => unknown) => (event: MouseEvent) => void (event.detail < 2 && act())

function MenuButton({ isOpen, onToggle }: { isOpen: boolean; onToggle: (open: boolean) => void }) {
  return (
    <button
      className="icon-button more"
      aria-label="Menu"
      aria-expanded={isOpen}
      onClick={() => onToggle(!isOpen)}
    >
      <Icon name={isOpen ? "close" : "more"} />
    </button>
  )
}

type MenuProps = { float: FloatActions; inPictures: boolean; onDone: () => void }

function Menu({ float, inPictures, onDone }: MenuProps) {
  const change = () => {
    void float.showInPictures(!inPictures)
    onDone()
  }
  return (
    <div className="menu">
      <button onClick={() => void float.next()}>Dismiss</button>
      <button onClick={change}>{inPictures ? "Hide from screenshots" : "Show in screenshots"}</button>
      <button onClick={float.hideForAnHour}>Hide for an hour</button>
      <button onClick={float.turnOff}>Turn off</button>
      <button onClick={() => float.open({ page: "home" })}>Open Nightbook</button>
    </div>
  )
}
