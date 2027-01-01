import { useDeferredValue, useEffect, useState, type ReactNode } from "react"
import { api } from "../api/client"
import type { Hit, Project, Session } from "../api/types"
import { useLive } from "../api/use-live"
import { useVixiMemory } from "../vixi-memory"
import { Icon } from "../parts/icon"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Loading, Marked, Progress } from "../parts/parts"
import { wordsOf } from "../search/words"
import { count, day, join, messageOf, short, titleOf, titles } from "../words"
import { EraseDialog, type Erased } from "./erase"
import { Page, Section } from "./page"

/** So many at first, and so many letters of a message are enough to know it again. */
const FIRST = 12
const LONGEST = 160
const PAUSE = 250

type Do = { forget: (id: string) => void; bringBack: (id: string) => void; erase: (erased: Erased) => void }

/** The only place where a person sees that there are chats: to find something in them, and to be rid of it. */
export function Chats() {
  const { state, actions } = useVixiMemory()
  const [text, setText] = useState("")
  const query = useDeferredValue(text.trim())
  const [erased, setErased] = useState<Erased | null>(null)
  const { value, problem, again } = useLive("chats", ["memory"], async () => (await api.chats()).projects)
  const now = state.value
  const from = now?.agents.filter((agent) => agent.sessions) ?? []
  const all = now?.counts.sessions ?? 0
  const act: Do = {
    forget: (id) => void actions.forget(id),
    bringBack: (id) => void actions.bringBack(id),
    erase: setErased,
  }
  return (
    <Page
      title="Past chats"
      lead="Your AI only looks here when no memory answers it. You see them nowhere else."
      isInner
    >
      {now?.indexing.reading && (
        <div className="reading">
          <Progress label="Reading chats" done={now.indexing.done} total={now.indexing.total} />
          <small>Reading them now.</small>
        </div>
      )}
      <p className="numbers-read">
        <strong>{count(all, "chat")}</strong>
        {from.map((agent) => (
          <span key={agent.id}>
            {agent.name} {agent.sessions.toLocaleString("en")}
          </span>
        ))}
      </p>
      <label className="find">
        <Icon name="search" size={18} />
        <input
          type="search"
          aria-label="Search past chats"
          placeholder="Search past chats"
          value={text}
          onChange={(event) => setText(event.target.value)}
        />
      </label>
      {wordsOf(query).length > 0 ? (
        <Results query={query} act={act} />
      ) : problem ? (
        <Failed problem={problem} again={again} />
      ) : !value ? (
        <Loading />
      ) : (
        <>
          <Folders projects={value.filter((one) => !one.hidden && one.sessions > 0)} act={act} />
          {now && (now.forgotten.sessions || now.forgotten.messages || value.some((one) => one.hidden)) && (
            <ForgottenChats projects={value} act={act} />
          )}
        </>
      )}
      {erased && <EraseDialog {...erased} onClose={() => setErased(null)} />}
    </Page>
  )
}

function Folders({ projects, act }: { projects: Project[]; act: Do }) {
  const [shown, setShown] = useState(FIRST)
  const title = titles(projects)
  if (!projects.length) return <p className="nothing-here">No chat was read yet.</p>
  const inOrder = [...projects].sort((a, b) => b.last - a.last)
  const left = inOrder.length - shown
  // What was saved there goes with it, so that is said before anything is pressed.
  const holds = ({ sessions, notes }: Project) =>
    join([count(sessions, "chat"), ...(notes ? [count(notes, "memory", "memories")] : [])])
  return (
    <Section title="Where they took place">
      <ul className="lines">
        {inOrder.slice(0, shown).map((one) => (
          <Line key={one.id} text={title(one.name)} small={`${holds(one)}, last ${day(one.last)}`}>
            <button className="button small" onClick={() => act.forget(one.id)}>
              Forget {one.sessions === 1 ? "this chat" : "these chats"}
              {one.notes > 0 && ` and ${count(one.notes, "memory", "memories")}`}
            </button>
            <button
              className="button small"
              onClick={() =>
                act.erase({
                  id: one.id,
                  what: "folder",
                  words: `${title(one.name)}: ${holds(one)}`,
                })
              }
            >
              Erase for good
            </button>
          </Line>
        ))}
      </ul>
      {left > 0 && (
        <button className="link more" onClick={() => setShown(shown + 50)}>
          Show {left.toLocaleString("en")} more
        </button>
      )}
    </Section>
  )
}

function Results({ query, act }: { query: string; act: Do }) {
  const { names } = useVixiMemory()
  // Not with every key.
  const [asked, setAsked] = useState(query)
  useEffect(() => {
    const wait = setTimeout(() => setAsked(query), PAUSE)
    return () => clearTimeout(wait)
  }, [query])
  const { value, problem, again } = useLive(`chats:${asked}`, ["memory"], () =>
    api.search(asked, { chats: true }, new AbortController().signal),
  )
  if (problem) return <Failed problem={problem} again={again} />
  if (!value) return <Loading>Searching</Loading>
  const hits = value.hits.filter((hit): hit is Hit & { session: Session } => hit.session !== null)
  if (!hits.length) return <p className="nothing-here">Nothing was said about this.</p>
  const speaker = ({ who, session }: Hit & { session: Session }) =>
    who === "person" ? "You" : names.agent(session.agent)
  return (
    <ul className="lines" aria-label="Found in past chats">
      {hits.map((hit) => (
        <Line
          key={hit.id}
          text={<Marked text={hit.text} marks={hit.marks} />}
          small={`${speaker(hit)}, ${day(hit.at)}, in “${short(titleOf(hit.session), 60)}”`}
        >
          <button className="button small" onClick={() => act.forget(hit.id)}>
            Forget this
          </button>
          <button className="button small" onClick={() => act.forget(hit.session.id)}>
            Forget the chat
          </button>
          <button
            className="button small"
            onClick={() => act.erase({ id: hit.id, what: "message", words: hit.text })}
          >
            Erase this
          </button>
          <button
            className="button small"
            onClick={() => act.erase({ id: hit.session.id, what: "chat", words: titleOf(hit.session) })}
          >
            Erase the chat
          </button>
        </Line>
      ))}
    </ul>
  )
}

function ForgottenChats({ projects, act }: { projects: Project[]; act: Do }) {
  const { value, problem, again } = useLive("forgotten chats", ["memory"], async () => {
    const [{ sessions }, { messages }] = await Promise.all([
      api.forgottenChats({ limit: 100 }),
      api.forgottenMessages({ limit: 100 }),
    ])
    return { sessions, messages }
  })
  if (problem) return <Failed problem={problem} again={again} />
  if (!value) return null
  const title = titles(projects)
  const rows: Erased[] = [
    ...projects
      .filter((one) => one.hidden)
      .map(({ id, name }): Erased => ({ id, what: "folder", words: `All chats in ${title(name)}` })),
    ...value.sessions.map((one): Erased => ({ id: one.id, what: "chat", words: titleOf(one) })),
    ...value.messages.map(({ message }): Erased => ({
      id: message.id,
      what: "message",
      words: messageOf(message),
    })),
  ]
  if (!rows.length) return null
  return (
    <Section title="Forgotten">
      <ul className="lines">
        {rows.map((one) => (
          <Line
            key={one.id}
            text={short(one.words, LONGEST)}
            small={{ memory: "", message: "A message", chat: "A chat", folder: "A folder" }[one.what]}
          >
            <button className="button small" onClick={() => act.bringBack(one.id)}>
              Bring back
            </button>
            <button className="button small" onClick={() => act.erase(one)}>
              Erase for good
            </button>
          </Line>
        ))}
      </ul>
    </Section>
  )
}

/** What can be done with it stands below it, once it is pressed. */
function Line({ text, small, children }: { text: ReactNode; small: string; children: ReactNode }) {
  const [isOpen, setOpen] = useState(false)
  return (
    <li className="line opens">
      <button className="line-open" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
        <span className="line-text">
          <span dir="auto">{text}</span>
          <small>{small}</small>
        </span>
        <Icon name="open" size={16} />
      </button>
      {isOpen && <MemoryButtons>{children}</MemoryButtons>}
    </li>
  )
}
