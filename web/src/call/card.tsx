import { useEffect, useLayoutEffect, useMemo, useRef, useState, type RefObject } from "react"
import { changed } from "../api/changes"
import { api, asProblem } from "../api/client"
import type { Around } from "../api/types"
import { Fan } from "../fan/fan"
import { Steps } from "../fan/steps"
import { useSteps } from "../fan/use-steps"
import type { ToolCall } from "../host/host"
import { beSoHigh, hasRoom } from "../host/use-host"
import { backFrom } from "../marks"
import { Icon } from "../parts/icon"
import { useCountdown } from "../parts/use-countdown"
import type { Route } from "../route"
import { readCall, type Call } from "./call"
import { CallMap } from "./call-map"
import { mainOf, say, sayStar, stillThere, type Act, type Saying } from "./say"
import { useAround } from "./use-around"
import { Words } from "./words"

/** With names a card has at least this height, and without them it is as low as apps allow. */
export const CARD_HEIGHT = 156
const LOW = 80
/** With the map open in it. */
const OPENED = 468
const JUST_NOW = 15_000
const LONG_ENOUGH_TO_READ = 6000
/** A new card goes through what the agent touched once by itself, so long each and at most so many, and ends where it began. */
const EACH = 4000
const ROUND = 8

type Props = {
  told: ToolCall
  /** Shows more in the same chat, and says whether that was possible. */
  onOpen: (route: Route) => Promise<boolean>
}

/** What one call of an agent did with the memory: in words, and beside them what it touched, each with its name. */
export function CallCard({ told, onOpen }: Props) {
  const card = useRef<HTMLElement>(null)
  const body = useRef<HTMLDivElement>(null)
  const call = useMemo(() => readCall(told), [told])
  const { around, offline, inView, ask, askIfOld, askAll } = useAround(call, card)
  const { undo, problem, complain, act } = useActs(ask, card)
  // What was forgotten here a moment ago keeps its place as long as it can be taken back.
  const there = useMemo(() => around && (undo ? around : stillThere(around)), [around, undo])
  const [pointed, setPointed] = useState<string | null>(null)
  const [opened, setOpened] = useState(false)

  const now = call && say(call, around, offline, undo)
  // Between the words an agent is saving and the note that came of them nothing blinks.
  const last = useRef<Saying | null>(null)
  if (now) last.current = now
  const said = now || last.current
  const saying = said && problem ? { ...said, small: problem } : said
  const hasMap = call !== null && !offline && isOnTheMap(call, there)
  const main = there && mainOf(there)
  const { fan, at, star, show, step } = useSteps(there, askAll)
  const read = pointed ?? (at > 0 ? star!.id : null)
  const other = read && read !== main && there ? sayStar(there, read) : null

  // That it is new turns out with its result, and stays so while it is shown.
  const isNew = useRef(false)
  isNew.current ||= told.live || (call?.at ?? 0) > Date.now() - JUST_NOW
  const [isBusy, setBusy] = useState(false)
  const [mayGoOn, setMayGoOn] = useState(() => !matchMedia("(prefers-reduced-motion: reduce)").matches)
  const goesOn = isNew.current && mayGoOn
  const own = fan?.stars.filter((one) => one.lit).length ?? 0
  const isLast = at + 1 >= Math.min(ROUND, own)
  const wait = goesOn && own > 1 && !opened ? EACH : null
  useCountdown({ ms: wait, what: star?.id ?? "", runs: inView && !isBusy }, () => {
    if (isLast) setMayGoOn(false)
    show(isLast ? null : fan!.stars[at + 1].id)
  })
  const stepByHand = (by: 1 | -1) => {
    setMayGoOn(false)
    setPointed(null)
    void step(by)
  }

  useLayoutEffect(() => {
    if (opened) return
    const grown = new ResizeObserver(() => beSoHigh(body.current!.offsetHeight))
    grown.observe(body.current!)
    return () => grown.disconnect()
  }, [opened])

  const openWindow = async (route: Route) => {
    if (!(await onOpen(route))) complain("This app shows no more. Run nightbook open.")
  }
  /** At the one that is shown, also if somebody goes on while the app makes room. */
  const openMap = async (id: string) => {
    setMayGoOn(false)
    show(id)
    beSoHigh(OPENED)
    if (await hasRoom(OPENED)) {
      if (fan && fan.of > fan.stars.length) void askAll()
      return setOpened(true)
    }
    beSoHigh(body.current!.offsetHeight)
    const isTalk = fan!.stars.some((one) => one.id === id && one.kind === "conversation")
    void openWindow(isTalk ? { page: "session", id, message: null } : { page: "note", id })
  }
  // A click before it is known what there is counts as soon as it is.
  const isEarly = useRef(false)
  useEffect(() => {
    if (isEarly.current && star) void openMap(star.id)
    if (there) isEarly.current = false
  }, [there])
  const close = () => {
    setPointed(null)
    setOpened(false)
    // The card is there again before the next picture.
    requestAnimationFrame(() => card.current?.querySelector<HTMLElement>(".call-open")?.focus())
  }

  if (opened && there && fan && star && main && saying) {
    return (
      <article className="call" ref={card}>
        <CallMap
          around={there}
          fan={fan}
          start={star.id}
          first={{ id: main, saying }}
          onAct={act}
          onWindow={openWindow}
          onShow={show}
          onClose={close}
        />
      </article>
    )
  }
  const click = () => {
    if (offline) return ask()
    if (!hasMap) return openWindow({ page: "home" })
    if (star) return openMap(star.id)
    isEarly.current = true
  }
  return (
    <article
      className="call"
      ref={card}
      data-state={call?.state}
      onPointerEnter={() => {
        setBusy(true)
        askIfOld()
      }}
      onPointerLeave={() => setBusy(false)}
      onFocus={() => setBusy(true)}
      onBlur={() => setBusy(false)}
    >
      <button
        className="call-open"
        aria-label={offline ? "Try again" : hasMap ? "Open the map" : "Open Nightbook"}
        title={(call?.tool === "recall" && call.words) || undefined}
        onClick={() => void click()}
      />
      <div
        className="call-body"
        ref={body}
        style={{ minHeight: hasMap ? CARD_HEIGHT : LOW }}
        data-map={hasMap || undefined}
      >
        <div className="call-side" aria-live={goesOn ? "off" : "polite"}>
          {other ? <Words saying={other} /> : saying && <Words saying={saying} onAct={act} />}
        </div>
        {hasMap && fan && (
          <div className="call-names">
            <Fan
              of={fan}
              at={at}
              arrives={isNew.current}
              pointed={pointed}
              onPoint={setPointed}
              onOpen={(id) => void openMap(id)}
            />
            <Steps fan={fan} at={at} pointed={pointed} onStep={stepByHand} />
          </div>
        )}
        {hasMap && !fan && (
          <div className="call-looking" data-searching={call.state === "running" || undefined} />
        )}
        {hasMap && fan && <Icon name="grow" size={15} />}
      </div>
    </article>
  )
}

/** Approving and forgetting in the card itself, and taking it back. */
function useActs(ask: () => Promise<unknown>, card: RefObject<HTMLElement | null>) {
  const [done, setDone] = useState<{ undo: Act | null } | null>(null)
  const [problem, setProblem] = useState<string | null>(null)
  const complain = (text: string) => {
    setProblem(text)
    setTimeout(() => setProblem(null), LONG_ENOUGH_TO_READ)
  }
  const isBusy = useRef(false)
  const act = async ({ label, marks }: Act) => {
    if (isBusy.current) return
    isBusy.current = true
    try {
      const { hid = [] } = (await api.mark(marks)) ?? {}
      await ask()
      changed("memory")
      setDone({ undo: label === "Undo" ? null : { label: "Undo", marks: backFrom(marks, hid) } })
    } catch (cause) {
      complain(asProblem(cause).message)
    } finally {
      isBusy.current = false
    }
  }
  useEffect(() => {
    // The button that was pressed is gone.
    if (done) card.current?.querySelector<HTMLElement>(".call-acts button")?.focus()
  }, [done])
  return { undo: done?.undo ?? null, problem, complain, act }
}

/** Until it is known what is left, a card keeps room for the map, unless there will be none. */
function isOnTheMap({ tool, state, ids }: Call, there: Around | null) {
  if (there) return there.notes.length + there.sessions.length > 0
  return tool !== "forget" && (state === "running" || ids.length > 0)
}
