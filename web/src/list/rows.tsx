import { useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react"
import type { Note, Session } from "../api/types"
import { useNightbook } from "../nightbook"
import { Marked, NoteMark } from "../parts/parts"
import { go, useRoute, type Route } from "../route"
import type { Marks } from "../search/words"
import { needsYou } from "../needs-you"
import { count, shortDay, titleOf, unmarked } from "../words"

const STEP = 50

export function Group({
  title,
  children,
  onOpen,
}: {
  title: string
  children: ReactNode
  onOpen?: () => void
}) {
  return (
    <section className="group">
      <h2 className="group-title">
        {onOpen ? (
          <button className="link" onClick={onOpen}>
            {title}
          </button>
        ) : (
          title
        )}
      </h2>
      {children}
    </section>
  )
}

type RowsProps<T> = {
  items: T[]
  /** So many at first. */
  first: number
  /** What they are called, one and many. */
  called: [one: string, many: string]
  children: (item: T) => ReactNode
}

/** The first rows of a list, and more of them on request. */
export function Rows<T>({ items, first, called: [one, many], children }: RowsProps<T>) {
  const [shown, setShown] = useState(first)
  const list = useRef<HTMLUListElement>(null)
  // A line that says "1 more note" would take the place of the note itself.
  const left = items.length - shown > 1 ? items.length - shown : 0

  // Whoever asked for more goes on with the first of them.
  useLayoutEffect(() => {
    if (shown > first) list.current?.children[shown - STEP]?.querySelector<HTMLElement>(".row-open")?.focus()
  }, [shown])
  return (
    <ul ref={list}>
      {(left ? items.slice(0, shown) : items).map(children)}
      {left > 0 && <MoreLine onClick={() => setShown(shown + STEP)}>{count(left, one, many)}</MoreLine>}
    </ul>
  )
}

export function MoreLine({ onClick, children }: { onClick: () => void; children: ReactNode }) {
  return (
    <li>
      <button className="link more" onClick={onClick}>
        {children}
      </button>
    </li>
  )
}

/** One row of a list. All of it opens something, except what lies below its text. */
export function Row(props: {
  opens: Route
  chosen?: boolean
  mark?: ReactNode
  text: ReactNode
  small: string
  className?: string
  onKeyDown?: (event: KeyboardEvent) => void
  children?: ReactNode
}) {
  const { opens, chosen, mark, text, small, className = "", onKeyDown, children } = props
  return (
    <li
      className={`row ${mark ? "" : "plain"} ${className}`}
      data-chosen={chosen || undefined}
      onKeyDown={onKeyDown}
    >
      {mark}
      <div className="row-body">
        <button className="row-open" onClick={() => go(opens)}>
          <span className="row-text" dir="auto">
            {text}
          </span>
          {!children && <small>{small}</small>}
        </button>
        {children && (
          <div className="row-foot">
            <small>{small}</small>
            {children}
          </div>
        )}
      </div>
    </li>
  )
}

/** `text` is the part of a long note that is shown, and `marks` are places in it. */
export function NoteRow(props: { note: Note; text?: string; marks?: Marks; more?: string }) {
  const { note, text = unmarked(note.text), marks = [], more } = props
  const route = useRoute()
  const { names } = useNightbook()
  const facts = [more, note.agent ? names.agent(note.agent) : "You", shortDay(note.made)]
  return (
    <Row
      opens={{ page: "note", id: note.id }}
      chosen={route.page === "note" && route.id === note.id}
      mark={<NoteMark needs={needsYou(note)} twin={note.conflictsWith.length > 0} />}
      text={<Marked text={text} marks={marks} />}
      small={facts.filter(Boolean).join(" · ")}
    />
  )
}

export function SessionRow({ session, more }: { session: Session; more?: string }) {
  const route = useRoute()
  const { names } = useNightbook()
  const facts = [more, names.agent(session.agent), shortDay(session.started)]
  return (
    <Row
      opens={{ page: "session", id: session.id, message: null }}
      chosen={route.page === "session" && route.id === session.id}
      text={titleOf(session)}
      small={facts.filter(Boolean).join(" · ")}
      className="short"
    />
  )
}
