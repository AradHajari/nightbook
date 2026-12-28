import { useEffect, useMemo, useRef, useState } from "react"
import { api } from "../api/client"
import type { Around } from "../api/types"
import { useLive } from "../api/use-live"
import type { FanOf } from "../fan/fan-of"
import { Steps } from "../fan/steps"
import { useHost } from "../host/use-host"
import { takeMap } from "../kept"
import { IconButton } from "../parts/parts"
import type { Route } from "../route"
import { mapOf, subjectId, YOU, type Mark } from "../sky/graph"
import { SkyView } from "../sky/sky-view"
import { sayNote, sayProject, saySession, saySubject, type Act, type Saying } from "./say"
import { calledBy, titles } from "../words"
import { Words } from "./words"

type Props = {
  around: Around
  /** The same as in the card, in the same order. */
  fan: FanOf
  /** The star it opens at. */
  start: string
  /** What the card says of its own first star, with what can be done there. */
  first: { id: string; saying: Saying }
  onAct: (act: Act) => void
  onWindow: (route: Route) => void
  /** Another one of the card is shown. */
  onShow: (id: string) => void
  onClose: () => void
}

/**
 * The map itself inside the card. It opens where the card was: what the call touched, around the project it belongs
 * to. What is pointed at or chosen is read above it, and the arrows lead to everything the card has.
 */
export function CallMap({ around, fan, start, first, onAct, onWindow, onShow, onClose }: Props) {
  const { canGrow } = useHost()
  const memory = useLive("map", ["memory"], async () => {
    const [memory, { settings }] = await Promise.all([api.memory(), api.state()])
    takeMap(settings.window)
    return memory
  })
  const graph = memory.value && mapOf(memory.value)
  const { project, subject } = around.place
  const [wanted, setOpen] = useState<string | null>(project ?? (subject ? subjectId(subject) : YOU))
  // A subject of one or two notes has no star of its own. The first note still belongs somewhere.
  const isStar = (star: string | null | undefined) => graph?.large.some(({ id }) => id === star)
  const home = around.notes[0]?.note.project
  const open = wanted && graph && !isStar(wanted) ? (isStar(home) && home) || YOU : wanted
  const [chosen, setChosen] = useState<string | null>(start)
  const [pointed, setPointed] = useState<string | null>(null)
  const sessions = useMemo(() => {
    const from = around.notes[0]?.from
    const isNew = from && !around.sessions.some(({ id }) => id === from.id)
    return isNew ? [...around.sessions, from] : around.sessions
  }, [around])
  const talks = useMemo(() => sessions.filter(({ project }) => project === open), [sessions, open])
  const touched = useMemo(() => {
    const notes = around.notes.map(({ note, newer }) => (newer ?? note).id)
    return new Set([...notes, ...around.sessions.map((session) => session.id)])
  }, [around])
  const order = useMemo(() => fan.stars.map(({ id }) => id), [fan])
  const look = useMemo(
    () => ({ selected: chosen, lit: null, first: touched, order, open }),
    [chosen, touched, order, open],
  )

  // What the card grew by is often below the end of the chat, or behind the field one writes in.
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const isCalm = matchMedia("(prefers-reduced-motion: reduce)").matches
    box.current!.scrollIntoView({ block: "center", behavior: isCalm ? "auto" : "smooth" })
  }, [])

  const called = memory.value
    ? calledBy(
        memory.value.projects.map(({ name }) => ({ name, title: titles(memory.value!.projects)(name) })),
      )
    : calledBy(around.projects)
  const say = (id: string | null) => {
    const note = memory.value?.notes.find((one) => one.id === id)
    if (id === first.id || !id) return first.saying
    if (note) return sayNote(note, called)
    const session = sessions.find((one) => one.id === id)
    if (session) return saySession(session, called)
    const star = graph?.large.find((mark) => mark.id === id)
    const project = memory.value?.projects.find((one) => one.name === id)
    if (star && project) return sayProject(star, project.sessions)
    return star ? saySubject(star) : first.saying
  }
  const at = order.indexOf(chosen ?? "")
  const step = (by: 1 | -1) => {
    const { id } = fan.stars.at(at < 0 && by < 0 ? -1 : (at + by) % fan.stars.length)!
    setChosen(id)
    setPointed(null)
    onShow(id)
    // One from elsewhere is shown where it belongs.
    const on = graph?.small.find((mark) => mark.id === id)?.on ?? []
    const talk = sessions.find((session) => session.id === id)
    if (on.length && !on.includes(open!)) setOpen(on.at(-1)!)
    if (talk && talk.project !== open) setOpen(talk.project)
  }
  const pick = (mark: Mark | null) => {
    setChosen(mark?.id ?? null)
    if (mark && order.includes(mark.id)) onShow(mark.id)
    if (!mark) setOpen(null)
    else if (mark.kind === "project" || mark.kind === "subject") setOpen(mark.id)
  }
  const routeOf = (id: string | null): Route => {
    const subject = graph?.large.find((mark) => mark.id === id && mark.kind === "subject")
    if (id === null) return { page: "home" }
    if (subject) return { page: "subject", id: subject.name }
    if (memory.value?.projects.some((one) => one.name === id)) return { page: "project", id }
    const isSession = sessions.some((one) => one.id === id)
    return isSession ? { page: "session", id, message: null } : { page: "note", id }
  }

  return (
    <div
      className="call-map"
      ref={box}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return
        if (open) pick(null)
        else onClose()
      }}
    >
      <header>
        <div className="call-side" role="status">
          <Words saying={say(pointed ?? chosen)} whole onAct={onAct} />
        </div>
        {canGrow && (
          <IconButton icon="grow" label="Open in Nightbook" onClick={() => onWindow(routeOf(chosen))} />
        )}
        <button className="button small" onClick={onClose}>
          Close
        </button>
      </header>
      <div className="call-sky" data-card>
        {memory.problem && !memory.value ? (
          <p className="quiet">{memory.problem.message}</p>
        ) : (
          <SkyView
            graph={graph}
            talks={talks}
            look={look}
            filling={false}
            canZoom
            onPick={pick}
            onPoint={(mark) => setPointed(mark?.id ?? null)}
          />
        )}
        {open && graph && <Steps fan={fan} at={at} pointed={pointed} onStep={step} />}
      </div>
    </div>
  )
}
