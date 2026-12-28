import { useLayoutEffect, useRef, useState } from "react"
import { api } from "../api/client"
import type { ForgottenMessage, Note, Project, Session } from "../api/types"
import { usePages } from "../api/use-pages"
import { useNightbook } from "../nightbook"
import { Failed, Loading } from "../parts/parts"
import { bringIntoView } from "../parts/scroll"
import { useRoute } from "../route"
import { holds, messageOf, short, shortDay } from "../words"
import { Group, MoreLine, NoteRow, Row, Rows, SessionRow } from "./rows"

/** So many letters of a message are enough to know it again. */
const LONGEST = 160

/** The one place where everything that was forgotten can be found and brought back. */
export function Forgotten({ projects }: { projects: Project[] }) {
  const [open, setOpen] = useState(false)
  return (
    <details className="forgotten" onToggle={(event) => setOpen(event.currentTarget.open)}>
      <summary>Forgotten</summary>
      {open && <Everything projects={projects} />}
    </details>
  )
}

/** What went with its project comes back with it, and is not listed once more. */
function Everything({ projects }: { projects: Project[] }) {
  const { names } = useNightbook()
  const route = useRoute()
  const box = useRef<HTMLDivElement>(null)
  const key = projects.map((project) => project.id).join()
  const sessions = usePages<Session>(
    `forgotten sessions:${key}`,
    async (page) => {
      const { sessions, more } = await api.sessions({ hidden: true, ...page })
      return { items: sessions, more }
    },
    (session) => session.started,
  )
  const messages = usePages<ForgottenMessage>(
    `forgotten messages:${key}`,
    async (page) => {
      const { messages, more } = await api.messages(page)
      return { items: messages, more }
    },
    ({ message }) => message.said,
  )
  const notes = usePages<Note>(
    `forgotten notes:${key}`,
    async (page) => {
      const { notes, more } = await api.notes({ hidden: true, ...page })
      return { items: notes, more }
    },
    (note) => note.made,
  )

  const lists = [sessions, messages, notes]
  const loaded = lists.every(({ items }) => items !== null)
  useLayoutEffect(() => {
    if (loaded && box.current) bringIntoView(box.current.parentElement!)
  }, [loaded])

  const failed = lists.find((list) => list.problem)
  if (failed) return <Failed problem={failed.problem!} again={failed.again} />
  if (!sessions.items || !messages.items || !notes.items) return <Loading />
  if (!projects.length && lists.every(({ items }) => !items?.length)) {
    return <p className="quiet">You have not forgotten anything.</p>
  }
  return (
    <div ref={box}>
      {projects.length > 0 && (
        <Group title="Everything in">
          <Rows items={projects} first={20} called={["more project", "more projects"]}>
            {(project) => (
              <Row
                key={project.id}
                opens={{ page: "project", id: project.name }}
                chosen={route.page === "project" && route.id === project.name}
                text={names.project(project.name)}
                small={holds(project.notes, project.sessions)}
              />
            )}
          </Rows>
        </Group>
      )}
      {sessions.items.length > 0 && (
        <Group title="Conversations">
          <ul>
            {sessions.items.map((session) => (
              <SessionRow key={session.id} session={session} more={names.project(session.project)} />
            ))}
            {sessions.more && <MoreLine onClick={sessions.further}>Earlier conversations</MoreLine>}
          </ul>
        </Group>
      )}
      {messages.items.length > 0 && (
        <Group title="Messages">
          <ul>
            {messages.items.map(({ message, session }) => (
              <Row
                key={message.id}
                opens={{ page: "session", id: session.id, message: message.id }}
                chosen={route.page === "session" && route.message === message.id}
                text={short(messageOf(message), LONGEST)}
                small={[
                  names.project(session.project),
                  names.speaker(message, session),
                  shortDay(message.said),
                ].join(" · ")}
              />
            ))}
            {messages.more && <MoreLine onClick={messages.further}>Earlier messages</MoreLine>}
          </ul>
        </Group>
      )}
      {notes.items.length > 0 && (
        <Group title="Notes">
          <ul>
            {notes.items.map((note) => (
              <NoteRow key={note.id} note={note} more={names.project(note.project)} />
            ))}
            {notes.more && <MoreLine onClick={notes.further}>Earlier notes</MoreLine>}
          </ul>
        </Group>
      )}
    </div>
  )
}
