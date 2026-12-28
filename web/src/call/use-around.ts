import { useEffect, useRef, useState, type RefObject } from "react"
import { api } from "../api/client"
import type { Around } from "../api/types"
import { MOST } from "../fan/fan-of"
import type { Call } from "./call"

/** So long after an answer a card asks again, and after every further one twice as long, up to the last. */
const AGAIN = [4000, 300_000]

/**
 * What a call touched, as it is now. No app tells a card about changes, so it asks: soon after the call, when a note is
 * approved or forgotten elsewhere, and then less and less. A long chat has many cards, so only those in view ask.
 */
export function useAround(call: Call | null, card: RefObject<HTMLElement | null>) {
  const [around, setAround] = useState<Around | null>(null)
  const [offline, setOffline] = useState(false)
  const [inView, setInView] = useState(false)
  const near = useRef<number | null>(null)
  const asked = useRef(-Infinity)
  const pause = useRef(AGAIN[0])
  const isDone = call !== null && (call.state === "done" || call.state === "failed")
  const ids = isDone ? call.ids.join() : ""

  const ask = async (isQuiet = false) => {
    asked.current = performance.now()
    try {
      const around = await api.around(ids.split(","), call?.passage ?? null, near.current)
      setAround(around)
      setOffline(false)
      return around
    } catch {
      asked.current = -Infinity
      // Nobody asked for it, and what is shown was right a moment ago.
      if (!isQuiet) setOffline(true)
      return null
    }
  }
  /** Also what a large project has more than a few of, from now on. */
  const askAll = () => {
    near.current = MOST
    return ask()
  }

  /** Somebody looks at it now. */
  const askIfOld = () => {
    if (!ids || performance.now() - asked.current < AGAIN[0]) return
    pause.current = AGAIN[0]
    void ask()
  }
  useEffect(() => {
    if (!inView || !around) return
    const timer = setTimeout(() => {
      pause.current = Math.min(pause.current * 2, AGAIN[1])
      void ask(true)
    }, pause.current)
    return () => clearTimeout(timer)
  }, [inView, around])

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

  return { around, offline, inView, ask, askIfOld, askAll }
}
