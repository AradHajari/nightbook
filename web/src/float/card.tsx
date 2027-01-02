import { useEffect, useRef, useState, type CSSProperties } from "react"
import { Branches } from "../branch/branch"
import { branchesOf } from "../branch/branch-of"
import { headOf, leavesOf } from "../call/say"
import { inkOf } from "../map/colours"
import { Icon } from "../parts/icon"
import { useCountdown } from "../parts/use-countdown"
import type { Touched } from "./content"
import { ChangeCard } from "./change-card"
import { firstInView, Steps } from "./steps"
import { useAnswers } from "./use-answers"
import { useFloat, type FloatActions } from "./use-float"
import { useDrag, usePointer, useRoom } from "./use-window"

/** So long each is shown. */
const TIME = { one: 7000, itself: 6000, oneOfMany: 4000, undone: 4000 }
/** A longer sentence gets the time it takes to read it. */
const LONG = 80
const PER_LETTER = 40
/** Of a lookup no more than so many come by themselves. The arrows lead to the others. */
const FOUND = 5
/** So many titles are in view. */
const ROOM = 3
/** A longer sentence is cut after so many lines, and read in the big window. */
const LINES = 6
const READ = "Read all of it"
const TOOL = { saved: "remember", found: "recall" } as const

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
  const now = { float, runs: visible && !leaving && !menu, over }
  return (
    <main
      className="float"
      data-visible={(visible && !leaving) || undefined}
      data-over={over || undefined}
      {...drag}
    >
      {shown.kind === "change" ? (
        <ChangeCard key={shown.key} content={shown} {...now} />
      ) : (
        <Card key={shown.key} content={shown} {...now} />
      )}
      <MenuButton isOpen={menu} onToggle={setMenu} />
      {menu && <Menu float={float} inPictures={shown.inPictures} onDone={() => setMenu(false)} />}
    </main>
  )
}

type CardProps = { content: Touched; float: FloatActions; runs: boolean; over: boolean }

/** What an agent saved or used, one after the other, each where it is on the map. */
function Card({ content, float, runs, over }: CardProps) {
  const { kind, around, order, did, process } = content
  const box = useRef<HTMLElement>(null)
  // Once is enough, also when it stepped aside and is back.
  const arrived = useRef(false)
  arrived.current ||= float.visible
  const [cut, setCut] = useState<string | null>(null)
  const [current, show] = useState(order[0])
  const { answers, undo, approveItself } = useAnswers()

  // The current one is known by its id, because others can come and go meanwhile.
  const at = Math.max(0, order.indexOf(current))
  const id = order[at]
  const note = around.notes.map(({ note, newer }) => newer ?? note).find((one) => one.id === id)!
  const answer = answers.get(id)
  const isNew = kind === "saved"
  // Nobody can say yes in silence to what they could not read.
  const isPlain = !note.conflictsWith.length && !note.confirmed && cut !== id
  const approvesItself = isNew && content.approvesItself && !answer && isPlain

  // Each thing the agent touched has its time, also one that somebody went past. Then the card goes.
  const seen = useRef(new Set<string>())
  const turns = order.slice(0, isNew ? undefined : FOUND)
  const left = turns.filter((one) => one !== id && !seen.current.has(one))
  const goOn = () => {
    seen.current.add(id)
    const next = left.find((one) => turns.indexOf(one) > turns.indexOf(id)) ?? left[0]
    if (next) show(next)
    else void float.next()
  }
  const end = async () => {
    if (approvesItself) await approveItself(id)
    goOn()
  }
  const forOne = approvesItself ? TIME.itself : !isNew && turns.length > 1 ? TIME.oneOfMany : TIME.one
  const time = answer === "undone" ? TIME.undone : forOne + Math.max(0, note.text.length - LONG) * PER_LETTER
  const turn = `${id} ${answer}`
  const goesOn = runs && !over
  useCountdown({ ms: time, what: turn, runs: goesOn }, () => void end())

  useRoom(box, process)

  const first = firstInView(at, order.length, ROOM)
  const inView = order.slice(first, first + ROOM)
  const leaves = leavesOf(around.notes, around, { tool: TOOL[kind] })
    .filter((leaf) => inView.includes(leaf.id))
    .map((leaf) => {
      const isFailed = answers.get(leaf.id) === "failed"
      const below = isFailed ? { text: "That did not work. Open the map to undo it." } : leaf.below
      const gone = answers.get(leaf.id) === "undone"
      return { ...leaf, gone, below: cut === leaf.id ? { text: "", ...below, act: READ } : below }
    })
  const who = did.get(id)!
  const together = order.filter((one) => headOf(did.get(one)!, 1) === headOf(who, 1)).length
  const open = (id: string) => void float.open({ page: "note", id })
  return (
    <article ref={box} className="card">
      <header>
        <h1>{answer === "undone" ? "Undone" : headOf(who, together)}</h1>
      </header>
      <Branches
        of={branchesOf(leaves)}
        open={new Set([id])}
        onPress={(one) => (one === id ? open(id) : show(one))}
        lines={LINES}
        onCut={(isCut) => setCut(isCut ? id : null)}
        onAct={open}
        arrives={arrived.current}
        oneByOne
      />
      <div className="actions">
        {isNew && !answer && (
          <button className="button" onClick={() => void undo(id)}>
            Undo
          </button>
        )}
        <button className="button" onClick={() => open(id)}>
          View map
        </button>
        <Steps at={at} of={order.length} onStep={(by) => show(order.at((at + by) % order.length)!)} />
      </div>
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
      <button onClick={() => float.open({ page: "home" })}>Open Vixi Memory</button>
    </div>
  )
}
