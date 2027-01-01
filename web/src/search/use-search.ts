import { useEffect, useMemo, useState } from "react"
import { api, asProblem, type Problem } from "../api/client"
import type { Note } from "../api/types"
import { findNotes, wordsOf, type Found } from "./words"

/** So long after the last key the program is asked for what is close in meaning. */
const PAUSE = 280
/** With so many that have the words nobody needs more. */
const ENOUGH = 5
const MOST = 60

/** So many are there before somebody asks for anything. */
const LAST = 5

/** When an agent last did something with it, or the person wrote it. */
export const lastOf = ({ made, used }: Note) => Math.max(made, used?.at ?? 0)

/** What the program found for a question, by its meaning. */
type Answer = { query: string; ids: string[]; problem: Problem | null }

/** `first`: what somebody else asked for, in a chat. */
export function useSearch(notes: Note[] | null, first: string | null) {
  const [text, setText] = useState(first ?? "")
  const [answer, setAnswer] = useState<Answer | null>(null)
  const query = text.trim()
  const words = useMemo(() => wordsOf(query), [query])
  const on = words.length > 0
  const exact = useMemo(() => findNotes(notes ?? [], words).slice(0, MOST), [notes, words])

  // By meaning, when the words alone find little.
  const mustAsk = on && query.length > 2 && exact.length < ENOUGH
  useEffect(() => {
    if (!mustAsk) return
    const stop = new AbortController()
    const wait = setTimeout(async () => {
      try {
        const { hits, weak } = await api.search(query, {}, stop.signal)
        setAnswer({ query, ids: weak ? [] : hits.map(({ id }) => id), problem: null })
      } catch (cause) {
        if (!stop.signal.aborted) setAnswer({ query, ids: [], problem: asProblem(cause) })
      }
    }, PAUSE)
    return () => {
      clearTimeout(wait)
      stop.abort()
    }
  }, [mustAsk, query])

  const isAnswered = !mustAsk || answer?.query === query
  const near = useMemo((): Found[] => {
    if (!mustAsk || !isAnswered) return []
    const known = new Map(notes?.map((note) => [note.id, note]))
    const shown = new Set(exact.map(({ note }) => note.id))
    return (answer?.ids ?? []).flatMap((id) => {
      const note = known.get(id)
      return note && !shown.has(id) ? [{ note, title: [], text: [] }] : []
    })
  }, [answer, mustAsk, isAnswered, notes, exact])
  const lit = useMemo(
    () => (on ? new Set([...exact, ...near].map(({ note }) => note.id)) : null),
    [on, exact, near],
  )
  const latest = useMemo(
    () =>
      [...(notes ?? [])]
        .sort((a, b) => lastOf(b) - lastOf(a))
        .slice(0, LAST)
        .map((note): Found => ({ note, title: [], text: [] })),
    [notes],
  )
  return {
    text,
    type: setText,
    clear: () => setText(""),
    on,
    /** First those that have the words, and then those that only mean something like it. Before a word: the last ones. */
    found: on ? [...exact, ...near] : latest,
    /** Where those begin that only mean something like it. */
    nearAt: exact.length,
    lit,
    waiting: on && !isAnswered,
    problem: isAnswered ? (answer?.problem ?? null) : null,
  }
}

export type Search = ReturnType<typeof useSearch>
