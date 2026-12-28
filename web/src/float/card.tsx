import {
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type MouseEvent,
} from "react"
import type { Around, Note } from "../api/types"
import { sayStar } from "../call/say"
import { Fan } from "../fan/fan"
import { Steps } from "../fan/steps"
import { useSteps } from "../fan/use-steps"
import { Icon } from "../parts/icon"
import { Shortened } from "../parts/shortened"
import { useCountdown } from "../parts/use-countdown"
import { useTheme } from "../theme"
import { unmarked } from "../words"
import { routeOf, type Content } from "./content"
import { ask } from "./native"
import { isDense, readsFromRight } from "./text"
import { answered, useAnswers, type Answer } from "./use-answers"
import { useFloat, type FloatActions } from "./use-float"
import { useDrag, usePointer } from "./use-window"

const FADE = 0.16
/** So long each is shown. An answer is seen for a moment, and longer if nothing comes after it. */
const TIME = { note: 7000, itself: 6000, lookup: 6000, oneOfMany: 4000, answered: 2000, last: 4000 }
/** A longer sentence gets the time it takes to read it. */
const LONG = 80
const PER_LETTER = 40
/** Of a lookup no more than so many come by themselves. The arrows lead to the others. */
const FOUND = 5
/** So much room the names have. */
const ROOM = 84
/** Who is asked for an answer sees more of a sentence. */
const LINES = { asked: 6, told: 3 }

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

/** What an agent saved or found, one after the other, and around it what lies near. */
function Card({ content, float, runs, over }: CardProps) {
  const { kind, own, process } = content
  const box = useRef<HTMLElement>(null)
  // Once is enough, also when it stepped aside and is back.
  const arrived = useRef(false)
  arrived.current ||= float.visible
  const [isCut, setCut] = useState(false)
  const [pointed, setPointed] = useState<string | null>(null)
  const { answers, decide, approveItself, undo } = useAnswers()
  const around = useMemo(() => answered(content.around, answers), [content.around, answers])
  const { fan, at, star, show, step } = useSteps(around, float.readAll)
  const { id } = star!
  const note = noteOf(around, id)
  const answer = answers.get(id) ?? null
  const isAsked = note !== null && !note.confirmed && !note.accepted && !note.hidden && answer !== "failed"
  const disagrees = note !== null && note.conflictsWith.length > 0
  // Nobody can say yes in silence to what they could not read.
  const maySettle = kind === "notes" && own.has(id) && content.approvesItself
  const approvesItself = maySettle && isAsked && !answer && !disagrees && !isCut

  // Each thing the agent touched has its time, also one that somebody went past. Then the card goes.
  const seen = useRef(new Set<string>())
  const turns = [...own.keys()].slice(0, kind === "found" ? FOUND : undefined)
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
  const text = textOf(around, id)
  const isSettled = answer === "approved" || answer === "forgotten"
  const forLookup = turns.length > 1 ? TIME.oneOfMany : TIME.lookup
  const forOne = approvesItself ? TIME.itself : kind === "found" ? forLookup : TIME.note
  const time = isSettled
    ? TIME[left.length ? "answered" : "last"]
    : forOne + Math.max(0, text.length - LONG) * PER_LETTER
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

  const captionOf = (id: string) => own.get(id) ?? sayStar(around, id)!.facts.join(" · ")
  const open = (id: string) => void float.open(routeOf(around, id))
  const other = pointed && pointed !== id ? textOf(around, pointed) : null
  const status = () => {
    if (other !== null) return stateOf(around, pointed!)
    if (answer && answer !== "waits") return SAID[answer]
    if (!isAsked) return stateOf(around, id)
    if (disagrees) return "Disagrees with another note"
    if (!approvesItself) return "Waits for your yes"
    return over ? "Paused" : "Approves by itself"
  }
  /** A button below opens the whole note already. */
  const hasOpen = isAsked ? disagrees : !isSettled
  return (
    <article ref={box} className="card" data-kind={kind}>
      <Fan
        of={fan!}
        at={at}
        room={ROOM}
        arrives={arrived.current}
        pointed={pointed}
        onPoint={setPointed}
        onOpen={open}
      />
      <div className="words" {...script(text)}>
        <h1 className="caption">
          <bdi>{captionOf(pointed ?? id)}</bdi>
        </h1>
        <div className="large">
          <button onClick={() => open(id)} data-away={other !== null || undefined}>
            <Shortened text={text} lines={LINES[isAsked || answer ? "asked" : "told"]} onCut={setCut} />
          </button>
          {other !== null && (
            <p {...script(other)}>
              <Shortened text={other} lines={LINES.told} />
            </p>
          )}
        </div>
        <div className="small">
          <p role="status" data-answer={(other === null && answer) || undefined}>
            {status()}
          </p>
          {isCut && other === null && !hasOpen && (
            <button className="link" onClick={() => open(id)}>
              Read the whole note
            </button>
          )}
        </div>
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
          {isSettled && (
            <button className="button" onClick={once(() => undo(id))}>
              Undo
            </button>
          )}
          {!isAsked && !isSettled && (
            <button className="button" onClick={() => open(id)}>
              Open
            </button>
          )}
          <Steps
            fan={fan!}
            at={at}
            pointed={pointed}
            did={kind === "found" ? "found" : "saved"}
            onStep={(by) => void step(by)}
          />
        </div>
        {approvesItself && (
          <i
            key={turn}
            className="time"
            style={{ "--time": `${time}ms` } as CSSProperties}
            data-runs={goesOn || undefined}
          />
        )}
      </div>
    </article>
  )
}

const SAID: Record<Exclude<Answer, "waits">, string> = {
  approved: "Approved",
  forgotten: "Forgotten",
  failed: "That did not work. It waits in Nightbook.",
}

/** The second click of a double one would answer for the next note. */
const once = (act: () => unknown) => (event: MouseEvent) => void (event.detail < 2 && act())

const script = (text: string) => ({
  dir: readsFromRight(text) ? "rtl" : "ltr",
  "data-dense": isDense(text) || undefined,
})

function noteOf({ notes, near }: Around, id: string): Note | null {
  return [...notes.map(({ note, newer }) => newer ?? note), ...near].find((note) => note.id === id) ?? null
}

/** What became of a note, or where the rest comes from. */
function stateOf(around: Around, id: string) {
  const note = noteOf(around, id)
  if (note?.hidden) return "Forgotten"
  if (note?.confirmed) return "Approved by you"
  if (note) return note.accepted ? "Approved by itself" : "Waits for your yes"
  const { facts } = sayStar(around, id)!
  return `${facts[0]} · ${facts.at(-1)}`
}

/** Of a conversation the sentence that was found, as somebody said it. */
function textOf(around: Around, id: string) {
  const { passage } = around
  return passage?.session === id ? unmarked(passage.text) : sayStar(around, id)!.main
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
      <button onClick={() => float.open({ page: "home" })}>Open Nightbook</button>
    </div>
  )
}
