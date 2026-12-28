import { useEffect, useLayoutEffect, useRef, useState } from "react"
import type { Problem } from "../api/client"
import type { Session } from "../api/types"
import { useNightbook } from "../nightbook"
import { useFocusStays } from "../parts/focus-stays"
import { Empty, Failed, IconButton, Loading } from "../parts/parts"
import { depth, goBack, type Route } from "../route"
import { coversList } from "./covers"
import { NoteDetails } from "./note"
import { ProjectDetails } from "./project"
import { SessionDetails } from "./session"
import { SubjectDetails } from "./subject"

export type DetailsRoute = Extract<Route, { id: string }>

const LABELS = { note: "Note", project: "Project", subject: "Subject", session: "Conversation" }
const OPENERS = ".row-open:focus-visible, .link:focus-visible, .sky-map"
const FIRST_ROW = "#list .row-open"

export function Details({
  route,
  onSession,
  onClose,
}: {
  route: DetailsRoute
  onSession: (session: Session | null) => void
  onClose: () => void
}) {
  const panel = useRef<HTMLElement>(null)

  const [before] = useState(() => ({ current: null as HTMLElement | null }))
  useFocusStays(panel)

  const { page, id } = route
  // Each one begins at its top. A conversation goes to the words that are meant.
  useLayoutEffect(() => {
    if (page !== "session") panel.current!.scrollTo(0, 0)
  }, [page, id])

  // The focus goes into the panel where it covers the list, and for everybody who opened it with the keyboard.
  useEffect(() => {
    const active = document.activeElement as HTMLElement | null
    // Whoever walks over the map goes on to the names around the star, and comes back to them from a note.
    if (page === "project" || page === "subject") {
      if (active?.matches(".sky-map")) return
      if (before.current?.matches(".sky-map")) return before.current.focus()
    }
    if (panel.current!.contains(active)) return
    if (!coversList() && !active?.matches(OPENERS)) return
    // Not from nowhere, as after an edit, when what had the focus is gone.
    if (active !== document.body) before.current = active
    panel.current!.focus({ preventScroll: true })
  }, [page, id])
  // And back to where it was when it closes.
  useEffect(
    () => () => {
      if (document.activeElement !== document.body) return
      const from = before.current?.isConnected ? before.current : document.querySelector(FIRST_ROW)
      ;(from as HTMLElement | null)?.focus({ preventScroll: true })
    },
    [],
  )

  const wide = route.page === "session"
  return (
    <section
      ref={panel}
      className={wide ? "details wide" : "details"}
      data-panel
      tabIndex={-1}
      aria-label={LABELS[route.page]}
    >
      <nav className="details-bar" aria-label="Details">
        {depth() > 1 && <IconButton icon="back" label="Back" onClick={goBack} />}
        <IconButton icon="close" label="Close" onClick={onClose} />
      </nav>
      {route.page === "note" && <NoteDetails key={route.id} id={route.id} />}
      {route.page === "project" && <ProjectDetails key={route.id} name={route.id} />}
      {route.page === "subject" && <SubjectDetails key={route.id} name={route.id} />}
      {route.page === "session" && (
        <SessionDetails
          key={`${route.id}/${route.message}`}
          id={route.id}
          message={route.message}
          onSession={onSession}
        />
      )}
    </section>
  )
}

/** What is there before there is anything to show: a word while loading, or why there is nothing. */
export function Waiting({ problem, again }: { problem: Problem | null; again: () => void }) {
  const { isOffline } = useNightbook()
  if (problem?.gone) return <Empty title={problem.message} />
  // Above everything it says why, and once is enough.
  if (problem?.offline && isOffline)
    return <Empty title="Not here yet">It shows as soon as Nightbook answers again.</Empty>
  return problem ? <Failed problem={problem} again={again} /> : <Loading />
}
