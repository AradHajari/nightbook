import { useState } from "react"
import { api } from "../api/client"
import { useLive } from "../api/use-live"
import { ProjectSessions } from "../list/sessions"
import { NoteRow, Rows } from "../list/rows"
import { useHost } from "../host/use-host"
import { useNightbook } from "../nightbook"
import { MemoryButtons } from "../parts/memory-buttons"
import { Empty } from "../parts/parts"
import { go } from "../route"
import { notesOn } from "../sky/graph"
import { holds, NO_PROJECT, onDay } from "../words"
import { Waiting } from "./details"
import { Elsewhere } from "./elsewhere"
import { EraseDialog } from "./erase"

const FIRST = 6
const FORGOTTEN = {
  project: "You forgot this project, with everything in it.",
  chats: "You forgot these chats, with everything in them.",
}

export function ProjectDetails({ name }: { name: string }) {
  const { memory, actions, names } = useNightbook()
  const [erasing, setErasing] = useState(false)
  const { canChange } = useHost()
  if (!memory.value) return <Waiting problem={memory.problem} again={memory.again} />
  const project = memory.value.projects.find((one) => one.name === name)
  if (!project) return <Empty title={name === NO_PROJECT ? "These chats are gone" : "This project is gone"} />

  const { hidden } = project
  const notes = notesOn(memory.value, name)
  const forget = () => {
    void actions.forget(project.id)
    go({ page: "home" })
  }
  return (
    <article className="details-body">
      <h2 className="sentence" dir="auto">
        {names.project(name)}
      </h2>
      <p className="said-by">
        {holds(hidden ? project.notes : notes.length, project.sessions)}
        {project.last > 0 && `, last used ${onDay(project.last)}`}.
      </p>
      {hidden && canChange && (
        <>
          <p className="forgotten-why">{FORGOTTEN[name === NO_PROJECT ? "chats" : "project"]}</p>
          <MemoryButtons>
            <button className="button strong" onClick={() => actions.bringBack(project.id)}>
              Bring back
            </button>
            <button className="button" onClick={() => setErasing(true)}>
              Erase for good
            </button>
          </MemoryButtons>
        </>
      )}
      {hidden ? (
        <ForgottenNotes project={name} />
      ) : (
        notes.length > 0 && (
          <section className="part rows">
            <h3>Notes</h3>
            <Rows items={notes} first={FIRST} called={["more note", "more notes"]}>
              {(note) => <NoteRow key={note.id} note={note} />}
            </Rows>
          </section>
        )
      )}
      <section className="part rows">
        <h3>Conversations</h3>
        <ProjectSessions project={name} forgotten={hidden} />
      </section>
      {!canChange && <Elsewhere />}
      {canChange && !hidden && (
        <MemoryButtons className="actions last">
          <button className="button" onClick={forget}>
            {name === NO_PROJECT ? "Forget all" : "Forget project"}
          </button>
          <button className="button" onClick={() => setErasing(true)}>
            Erase for good
          </button>
        </MemoryButtons>
      )}
      {erasing && (
        <EraseDialog
          id={project.id}
          title={`Erase ${names.project(name)} for good?`}
          onClose={() => setErasing(false)}
        />
      )}
    </article>
  )
}

/** The notes that went with their project, to see what comes back. */
function ForgottenNotes({ project }: { project: string }) {
  const { value } = useLive(`forgotten:${project}`, ["memory"], () =>
    api.notes({ project, hidden: true, limit: 500 }),
  )
  if (!value?.notes.length) return null
  return (
    <section className="part rows">
      <h3>Notes</h3>
      <Rows items={value.notes} first={FIRST} called={["more note", "more notes"]}>
        {(note) => <NoteRow key={note.id} note={note} />}
      </Rows>
    </section>
  )
}
