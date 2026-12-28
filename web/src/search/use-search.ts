import { useEffect, useMemo, useRef, useState } from "react"
import { api, asProblem, type Problem } from "../api/client"
import type { Found, Hit, Memory } from "../api/types"
import { useNightbook } from "../nightbook"
import { findNotes, findProjects, matchWords, wordsOf } from "./words"

/** The program is asked when the person has not pressed a key for so long. */
const PAUSE = 20

/** `full` is what Enter asks for. Before that, only words are looked up, while the person types. */
type Answer = { query: string; full: boolean; found: Found }

/**
 * Finds projects and notes with every key, because the window has them. What was said in conversations only the program
 * can find. `first` is a search somebody else asked for: it starts by itself.
 */
export function useSearch(memory: Memory | null, first: string | null) {
  const { names, gone } = useNightbook()
  const [text, setText] = useState("")
  const [answer, setAnswer] = useState<Answer | null>(null)
  const [problem, setProblem] = useState<Problem | null>(null)
  const [working, setWorking] = useState(false)
  const running = useRef<AbortController | null>(null)
  const pause = useRef(0)
  const query = text.trim()
  const words = useMemo(() => wordsOf(query), [query])
  const on = words.length > 0

  const stop = () => {
    clearTimeout(pause.current)
    running.current?.abort()
    setWorking(false)
    setProblem(null)
  }
  useEffect(() => stop, [])

  const run = async (query: string, full: boolean) => {
    stop()
    const own = new AbortController()
    running.current = own
    setWorking(full)
    try {
      setAnswer({ query, full, found: await api.search(query, !full, own.signal) })
    } catch (cause) {
      if (!own.signal.aborted) setProblem(asProblem(cause))
    }
    if (running.current === own) setWorking(false)
  }

  const type = (next: string) => {
    stop()
    setText(next)
    const query = next.trim()
    if (!wordsOf(query).length) return setAnswer(null)
    pause.current = window.setTimeout(() => run(query, false), PAUSE)
  }
  const ask = () => {
    if (on) void run(query, true)
  }
  useEffect(() => {
    if (!first) return
    setText(first)
    void run(first, true)
  }, [first])

  const isAnswered = answer?.query === query
  const full = isAnswered && answer.full

  const projects = useMemo(
    () => findProjects(memory?.projects ?? [], names.project, words),
    [memory, names, words],
  )
  const notes = useMemo(() => findNotes(memory?.notes ?? [], words), [memory, words])
  /** What only the program found. After another key, what has the new words too is still right. */
  const hits = useMemo(() => {
    if (!answer || !on) return []
    const known = new Map(memory?.notes.map((note) => [note.id, note]))
    const shown = new Set(notes.map(({ note }) => note.id))
    return answer.found.hits.flatMap((hit): Hit[] => {
      const marks = isAnswered ? hit.marks : matchWords(hit.text, words)
      if (!marks) return []
      if (hit.note) {
        const note = known.get(hit.id)
        return note && !note.hidden && !shown.has(hit.id) ? [{ ...hit, note, marks }] : []
      }
      const isGone = gone.has(hit.session?.id ?? "") || gone.has(hit.project ?? "")
      return isGone ? [] : [{ ...hit, marks }]
    })
  }, [answer, isAnswered, on, words, notes, memory, gone])

  /** What the matches light up on the map. A message lights its project. */
  const lit = useMemo(() => {
    if (!on) return null
    const ofHits = hits.map((hit) => (hit.kind === "note" ? hit.id : (hit.project ?? "")))
    return new Set([
      ...projects.map(({ project }) => project.name),
      ...notes.map(({ note }) => note.id),
      ...ofHits,
    ])
  }, [on, projects, notes, hits])

  return {
    text,
    type,
    ask,
    clear: () => type(""),
    on,
    query,
    projects,
    notes,
    hits,
    lit,
    problem,
    /** The answer to what is written now is still on its way. */
    waiting: on && !problem && !isAnswered,
    /** Everything is read for the question. */
    working,
    full,
    /** What was found may not be the answer. */
    weak: full && answer.found.weak,
  }
}

export type Search = ReturnType<typeof useSearch>
