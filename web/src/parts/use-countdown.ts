import { useEffect, useRef } from "react"

type Wait = {
  /** So long, or `null` for not at all. */
  ms: number | null
  /** What it is for. For something new it starts from the beginning. */
  what: string
  /** It stands still while this is false. */
  runs: boolean
}

/** Calls `done` once so many milliseconds have passed in which it ran. */
export function useCountdown({ ms, what, runs }: Wait, done: () => void) {
  const left = useRef(0)
  const latest = useRef(done)
  latest.current = done
  useEffect(() => {
    left.current = ms ?? 0
  }, [ms, what])
  useEffect(() => {
    if (ms === null || !runs) return
    const start = performance.now()
    const timer = setTimeout(() => latest.current(), left.current)
    return () => {
      clearTimeout(timer)
      left.current = Math.max(0, left.current - (performance.now() - start))
    }
  }, [ms, what, runs])
}
