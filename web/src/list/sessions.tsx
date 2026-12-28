import { useState } from "react"
import { api } from "../api/client"
import type { Memory, Session } from "../api/types"
import { usePages } from "../api/use-pages"
import { useNightbook } from "../nightbook"
import { Icon } from "../parts/icon"
import { Empty, Failed, Loading } from "../parts/parts"
import { MoreLine, SessionRow } from "./rows"

export function Sessions({ memory, open }: { memory: Memory; open: string | null }) {
  const projects = memory.projects
    .filter(({ hidden, sessions }) => !hidden && sessions > 0)
    .sort((a, b) => b.last - a.last)
  const first = projects.find(({ name }) => name === open) ?? projects[0]
  const [chosen, setChosen] = useState<string | null>(first?.name ?? null)
  const { names, state } = useNightbook()
  if (!projects.length) {
    return state.value?.forgotten.sessions ? (
      <Empty title="Nothing left here">What you forgot is at the end of Notes.</Empty>
    ) : (
      <Empty title="No conversations yet">They appear here as your agents work.</Empty>
    )
  }
  return (
    <ul className="folds">
      {projects.map((project) => (
        <li key={project.name}>
          <button
            className="fold"
            aria-expanded={chosen === project.name}
            onClick={() => setChosen(chosen === project.name ? null : project.name)}
          >
            <Icon name="open" size={16} />
            <span dir="auto">{names.project(project.name)}</span>
            <small>{project.sessions.toLocaleString("en")}</small>
          </button>
          {chosen === project.name && <ProjectSessions project={project.name} />}
        </li>
      ))}
    </ul>
  )
}

/** The newest conversations of a project, and older ones on request. */
export function ProjectSessions({ project, forgotten = false }: { project: string; forgotten?: boolean }) {
  const { gone } = useNightbook()
  const { items, more, problem, again, further } = usePages<Session>(
    `sessions:${project}:${forgotten}`,
    async (page) => {
      const { sessions, more } = await api.sessions({ project, hidden: forgotten || undefined, ...page })
      return { items: sessions, more }
    },
    (session) => session.started,
  )
  if (!items) return problem ? <Failed problem={problem} again={again} /> : <Loading />
  const left = items.filter((session) => forgotten || !gone.has(session.id))
  if (!left.length && !more) return <p className="quiet no-rows">No conversations</p>
  return (
    <ul>
      {left.map((session) => (
        <SessionRow key={session.id} session={session} />
      ))}
      {more && <MoreLine onClick={further}>Earlier conversations</MoreLine>}
      {problem && (
        <li>
          <Failed problem={problem} again={again} />
        </li>
      )}
    </ul>
  )
}
