import { useEffect, useRef, useState, type RefObject } from "react"
import type { Around } from "../api/types"
import { readAround } from "../branch/read-around"
import type { Call } from "./call"

/** So long after an answer a card asks again, and after every further one twice as long, up to the last. */
const AGAIN = [4000, 300_000]
/** Who has not answered by then does not answer. */
const PATIENCE = 3000

/**
 * What a call touched, as it is now. No app tells a card about changes, so it asks: soon after the call, when a memory is
 * approved or forgotten elsewhere, and then less and less. A long chat has many cards, so only those in view ask.
 */
export function useAround(call: Call | null, card: RefObject<HTMLElement | null>) {
  const [around, setAround] = useState<Around | null>(null)
  const [offline, setOffline] = useState(false)
  /** How often it has asked, whatever came of it. */
  const [times, setTimes] = useState(0)
  const [inView, setInView] = useState(false)
  const asked = useRef(-Infinity)
  const pause = useRef(AGAIN[0])
  const isDone = call !== null && (call.state === "done" || call.state === "failed")
  const ids = isDone ? call.notes.map(({ id }) => id).join() : ""

  const ask = async () => {
    asked.current = performance.now()
    const say = (offline: boolean) => {
      clearTimeout(late)
      setOffline(offline)
      setTimes((n) => n + 1)
    }
    const late = setTimeout(() => say(true), PATIENCE)
    try {
      setAround(await readAround(ids.split(",")))
      say(false)
    } catch {
      say(true)
    }
  }

  /** Somebody looks at it now. */
  const askIfOld = () => {
    if (!ids || performance.now() - asked.current < AGAIN[0]) return
    pause.current = AGAIN[0]
    void ask()
  }
  useEffect(() => {
    if (!inView || !times) return
    const timer = setTimeout(() => {
      pause.current = Math.min(pause.current * 2, AGAIN[1])
      void ask()
    }, pause.current)
    return () => clearTimeout(timer)
  }, [inView, times])

  useEffect(() => {
    if (!ids) return
    asked.current = -Infinity
    let isSeen = false
    const look = () => {
      const isInView = isSeen && document.visibilityState === "visible"
      if (isInView) askIfOld()
      setInView(isInView)
    }
    const seen = new IntersectionObserver(([entry]) => {
      isSeen = entry.isIntersecting
      look()
    })
    seen.observe(card.current!)
    document.addEventListener("visibilitychange", look)
    return () => {
      seen.disconnect()
      document.removeEventListener("visibilitychange", look)
    }
  }, [ids])

  return { around, offline, ask, askIfOld }
}
