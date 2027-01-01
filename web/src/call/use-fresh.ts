import { useEffect, useRef, useState, type RefObject } from "react"

/** So long after an answer a card asks again, and after every further one twice as long, up to the last. */
const AGAIN = [4000, 300_000]
/** Who has not answered by then does not answer. */
const PATIENCE = 3000

/**
 * What a call was about, as it is now. No app tells a card about changes, so it asks: soon after the call, when a memory is
 * approved or forgotten elsewhere, and then less and less. A long chat has many cards, so only those in view ask. Without
 * a `key` there is nothing to ask for.
 */
export function useFresh<T>(key: string, card: RefObject<HTMLElement | null>, load: () => Promise<T>) {
  const [fresh, setFresh] = useState<T | null>(null)
  const [offline, setOffline] = useState(false)
  /** How often it has asked, whatever came of it. */
  const [times, setTimes] = useState(0)
  const [inView, setInView] = useState(false)
  const asked = useRef(-Infinity)
  const pause = useRef(AGAIN[0])

  const ask = async () => {
    asked.current = performance.now()
    const say = (offline: boolean) => {
      clearTimeout(late)
      setOffline(offline)
      setTimes((n) => n + 1)
    }
    const late = setTimeout(() => say(true), PATIENCE)
    try {
      setFresh(await load())
      say(false)
    } catch {
      say(true)
    }
  }

  /** Somebody looks at it now. */
  const askIfOld = () => {
    if (!key || performance.now() - asked.current < AGAIN[0]) return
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
    if (!key) return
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
  }, [key])

  return { fresh, offline, ask, askIfOld }
}
