import { useCallback, useEffect, useRef, useState } from "react"
import { listen } from "./changes"
import { asProblem, type Problem } from "./client"
import type { Topic } from "./types"

type Got<T> = { key: string; value: T | null; problem: Problem | null }

/**
 * Reads something and reads it again when one of the topics changes. The old value stays until the new one is
 * there, or the program says that there is no such thing any more. A new `key` starts over.
 */
export function useLive<T>(key: string, topics: Topic[], load: () => Promise<T>) {
  const [got, setGot] = useState<Got<T>>({ key, value: null, problem: null })
  const [turn, setTurn] = useState(0)
  // Questions are numbered, because an answer can be overtaken by a later one.
  const asked = useRef(0)
  const answered = useRef(0)
  const ignoreEarlier = () => void (answered.current = ++asked.current)

  useEffect(() => {
    const read = () => {
      const number = ++asked.current
      const take = (next: (old: Got<T>) => Got<T>) => {
        if (number < answered.current) return
        answered.current = number
        setGot(next)
      }
      load().then(
        (value) => take(() => ({ key, value, problem: null })),
        (cause) => {
          const problem = asProblem(cause)
          take((old) => ({ key, value: old.key === key && !problem.gone ? old.value : null, problem }))
        },
      )
    }
    read()
    const stop = listen(topics, read)
    return () => {
      ignoreEarlier()
      stop()
    }
    // `load` belongs to `key`, and the topics of one place never change.
  }, [key, turn])

  const again = useCallback(() => setTurn((n) => n + 1), [])
  /** Shows a change before the program has made it. An answer from before would take it back. */
  const change = useCallback((next: (value: T) => T) => {
    ignoreEarlier()
    setGot((old) => (old.value === null ? old : { ...old, value: next(old.value) }))
  }, [])
  const fresh = got.key === key ? got : { key, value: null, problem: null }
  return { value: fresh.value as T | null, problem: fresh.problem, again, change }
}
