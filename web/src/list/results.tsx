import { useState } from "react"
import type { Hit, State } from "../api/types"
import { useNightbook } from "../nightbook"
import { Empty, Failed, KindMark, Loading, Marked } from "../parts/parts"
import { useRoute } from "../route"
import type { Search } from "../search/use-search"
import { excerpt, marksInNote, type FoundNote, type FoundProject } from "../search/words"
import { notesOn } from "../sky/graph"
import { count, holds, NO_PROJECT, shortDay, unmarked } from "../words"
import { MoreLine, NoteRow, Row } from "./rows"

const STEP = 20

/** What Enter does. */
export const askWords = (state: State | null) =>
  state?.models.state === "ready" ? "Search by meaning" : "Search every conversation"

export function Results({ search, state }: { search: Search; state: State | null }) {
  const { projects, notes, hits, waiting, working, full, weak, problem } = search
  const found = projects.length + notes.length + hits.length
  const isDone = !waiting && !working && !problem
  return (
    <>
      {working ? (
        <Loading>Reading every conversation</Loading>
      ) : (
        !full && (
          <button className="button ask" onClick={search.ask}>
            {askWords(state)}
            <kbd>Enter</kbd>
          </button>
        )
      )}
      <ul aria-label="Results">
        {projects.map((found) => (
          <ProjectRow key={found.project.id} found={found} />
        ))}
        <NoteRows key={search.query} found={notes} />
        {weak && hits.length > 0 && (
          <li className="quiet unsure">
            {hits.length > 1 ? "Not sure about these:" : "Not sure about this one:"}
          </li>
        )}
        {hits.map((hit) => (
          <HitRow key={hit.id} hit={hit} />
        ))}
      </ul>
      {waiting && !working && <Loading>Looking through your conversations</Loading>}
      {problem && <Failed problem={problem} again={search.ask} />}
      {isDone &&
        !found &&
        (full ? <Nothing state={state} /> : <p className="quiet no-words">Nothing has these words.</p>)}
      <p className="unseen" role="status">
        {isDone && count(found, "result")}
      </p>
    </>
  )
}

function Nothing({ state }: { state: State | null }) {
  const { memory } = useNightbook()
  const notes = memory.value?.notes.length ?? 0
  return (
    <Empty title="Nothing relevant">
      {state &&
        `Not in ${count(state.counts.sessions, "conversation")} and ${count(notes, "note")}. Other words may help.`}
    </Empty>
  )
}

function ProjectRow({ found: { project, title, marks } }: { found: FoundProject }) {
  const { memory } = useNightbook()
  const notes = memory.value ? notesOn(memory.value, project.name).length : project.notes
  const inside = holds(notes, project.sessions)
  return (
    <Row
      opens={{ page: "project", id: project.name }}
      mark={<KindMark kind="project" />}
      text={<Marked text={title} marks={marks} />}
      small={project.name === NO_PROJECT ? inside : `Project, ${inside}`}
    />
  )
}

function NoteRows({ found }: { found: FoundNote[] }) {
  const { names } = useNightbook()
  const [shown, setShown] = useState(STEP)
  const left = found.length - shown
  return (
    <>
      {found.slice(0, shown).map(({ note, marks }) => (
        <NoteRow
          key={note.id}
          note={note}
          {...excerpt(unmarked(note.text), marks)}
          more={names.project(note.project)}
        />
      ))}
      {left > 0 && (
        <MoreLine onClick={() => setShown(shown + STEP)}>{count(left, "more note", "more notes")}</MoreLine>
      )}
    </>
  )
}

function HitRow({ hit }: { hit: Hit }) {
  const route = useRoute()
  const { names } = useNightbook()
  const { note, session } = hit
  if (note) {
    return (
      <NoteRow
        note={note}
        {...excerpt(unmarked(note.text), marksInNote(note, hit))}
        more={names.project(hit.project)}
      />
    )
  }
  if (!session) return null
  const { text, marks } = excerpt(hit.text, hit.marks)
  const who = names.speaker({ who: hit.who! }, session)
  return (
    <Row
      opens={{ page: "session", id: session.id, message: hit.id }}
      chosen={route.page === "session" && route.message === hit.id}
      mark={<KindMark kind="conversation" />}
      text={<Marked text={text} marks={marks} />}
      small={`${names.project(hit.project)} · ${who} · ${shortDay(hit.at)}`}
    />
  )
}
