import { useEffect, useLayoutEffect, useRef, useState, type RefObject } from "react"
import { api } from "../api/client"
import type { Message, Session } from "../api/types"
import { useLive } from "../api/use-live"
import { useHost } from "../host/use-host"
import { useNightbook } from "../nightbook"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed } from "../parts/parts"
import { bringIntoView } from "../parts/scroll"
import { go } from "../route"
import { clock, day, short, titleOf } from "../words"
import { BringBack } from "./bring-back"
import { Waiting } from "./details"
import { Elsewhere } from "./elsewhere"
import { EraseDialog } from "./erase"
import { Prose } from "./prose"

const SPAN = 100

type Props = { id: string; message: string | null; onSession: (session: Session | null) => void }

export function SessionDetails({ id, message, onSession }: Props) {
  const list = useRef<HTMLOListElement>(null)
  const { value, problem, again, moveTo } = useConversation(id, message, list)
  const { names, isOffline } = useNightbook()
  const read = value?.session ?? null

  useEffect(() => {
    onSession(read)
    return () => onSession(null)
  }, [read])

  // Opens at the message that was hit.
  useLayoutEffect(() => {
    const chosen = list.current?.querySelector("[data-chosen]")
    if (chosen) bringIntoView(chosen, "center")
  }, [value !== null])

  if (!value) return <Waiting problem={problem} again={again} />
  const { session, messages } = value
  return (
    <article className="details-body talk">
      <Top session={session} message={message} />
      {value.before && <LoadMore label="Earlier messages" load={() => moveTo(messages[0])} />}
      <ol className="messages" ref={list}>
        {messages.map((one, i) => (
          <Said
            key={one.id}
            message={one}
            name={names.speaker(one, session)}
            showTime={i === 0 || one.said - messages[i - 1].said > 600_000}
            chosen={one.id === message}
            alone={one.hidden && !session.hidden}
          />
        ))}
      </ol>
      {value.after && <LoadMore label="Later messages" load={() => moveTo(messages.at(-1)!)} />}
      {problem && !isOffline && <Failed problem={problem} again={again} />}
    </article>
  )
}

/** What the conversation is and what can be done with it. Its title stays in sight, and leads back up here. */
function Top({ session, message }: { session: Session; message: string | null }) {
  const { id } = session
  const { names, actions } = useNightbook()
  const { canChange } = useHost()
  const [erasing, setErasing] = useState(false)
  const [passed, setPassed] = useState(false)
  const header = useInView<HTMLElement>((inView) => setPassed(!inView), "-60px 0px 0px")

  const forget = () => {
    void actions.forget(id)
    go({ page: "home" })
  }
  const toStart = () => {
    if (message) go({ page: "session", id, message: null })
    else header.current?.closest(".details")?.scrollTo(0, 0)
  }
  return (
    <>
      <div className="bar-title">
        {passed && (
          <button title="To the beginning" dir="auto" onClick={toStart}>
            {titleOf(session)}
          </button>
        )}
      </div>
      <header ref={header}>
        <h2 className="sentence" dir="auto">
          {titleOf(session)}
        </h2>
        <p className="said-by">
          {names.agent(session.agent)} in{" "}
          <button className="link" onClick={() => go({ page: "project", id: session.project })}>
            {names.project(session.project)}
          </button>
          , {day(session.started)}
          {names.on(session.computer)}
        </p>
        {!canChange ? (
          <Elsewhere />
        ) : session.hidden ? (
          <BringBack id={id} project={session.project} onErase={() => setErasing(true)} />
        ) : (
          <MemoryButtons>
            <button className="button" onClick={forget}>
              Forget conversation
            </button>
            <button className="button" onClick={() => setErasing(true)}>
              Erase for good
            </button>
          </MemoryButtons>
        )}
      </header>
      {erasing && (
        <EraseDialog
          id={id}
          title="Erase this conversation for good?"
          what="conversation"
          words={titleOf(session)}
          onClose={() => setErasing(false)}
        />
      )}
    </>
  )
}

type SaidProps = {
  message: Message
  name: string
  showTime: boolean
  chosen: boolean
  /** Forgotten by itself, while the rest of the conversation is not. */
  alone: boolean
}

function Said({ message, name, showTime, chosen, alone }: SaidProps) {
  const { actions } = useNightbook()
  const { canChange } = useHost()
  return (
    <li
      id={message.id}
      className={`said-by-${message.who}`}
      data-chosen={chosen || undefined}
      data-forgotten={alone || undefined}
    >
      <p className="speaker">
        {name}
        {alone && ", forgotten"}
        {alone && canChange && (
          <button
            className="link"
            aria-label={`Bring back: ${short(message.text)}`}
            onClick={() => actions.bringBack(message.id)}
          >
            Bring back
          </button>
        )}
        {showTime && <time>{clock(message.said)}</time>}
      </p>
      <Prose text={message.text} />
    </li>
  )
}

/** Loads by itself when it comes into view, and stays a button for the keyboard. */
function LoadMore({ label, load }: { label: string; load: () => void }) {
  const button = useInView<HTMLButtonElement>((inView) => inView && load(), "200px")
  return (
    <button className="link load-more" ref={button} onClick={load}>
      {label}
    </button>
  )
}

function useInView<T extends Element>(tell: (inView: boolean) => void, rootMargin: string) {
  const element = useRef<T>(null)
  const latest = useRef(tell)
  useEffect(() => {
    latest.current = tell
  })
  useEffect(() => {
    const root = element.current!.closest(".details")
    const seen = new IntersectionObserver(([entry]) => latest.current(entry.isIntersecting), {
      root,
      rootMargin,
    })
    seen.observe(element.current!)
    return () => seen.disconnect()
  }, [])
  return element
}

/**
 * The part of a conversation around the reader. It is read again when something changed, so what was added, forgotten
 * or brought back meanwhile shows by itself.
 */
function useConversation(id: string, message: string | null, list: RefObject<HTMLOListElement | null>) {
  const around = useRef(message)
  const reading = useRef<{ id: string; top: number } | null>(null)
  const { value, problem, again } = useLive(`session:${id}`, ["memory"], async () => {
    const part = await api.session(id, { around: around.current, limit: SPAN })
    reading.current = list.current && firstInView(list.current)
    return part
  })

  // Messages come and go above the one that is read. It stays where it is.
  useLayoutEffect(() => {
    const row = reading.current && document.getElementById(reading.current.id)
    if (!row) return
    row.closest(".details")!.scrollTop += row.getBoundingClientRect().top - reading.current!.top
  }, [value])

  const moveTo = (next: Message) => {
    around.current = next.id
    again()
  }
  return { value, problem, again, moveTo }
}

function firstInView(list: HTMLElement) {
  const { top } = list.closest(".details")!.getBoundingClientRect()
  const row = [...list.children].find((one) => one.getBoundingClientRect().bottom > top)
  return row ? { id: row.id, top: row.getBoundingClientRect().top } : null
}
