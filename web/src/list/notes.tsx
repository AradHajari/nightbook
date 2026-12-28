import type { Memory, Note } from "../api/types"
import { useHost } from "../host/use-host"
import { useNightbook } from "../nightbook"
import { Empty } from "../parts/parts"
import { go } from "../route"
import { Forgotten } from "./forgotten"
import { Group, NoteRow, Rows } from "./rows"

const FIRST = 4

export function byProject(notes: Note[]) {
  const groups = new Map<string | null, Note[]>([[null, []]])
  for (const note of [...notes].sort((a, b) => b.made - a.made)) {
    const group = groups.get(note.project)
    if (group) group.push(note)
    else groups.set(note.project, [note])
  }
  return [...groups].filter(([, group]) => group.length)
}

export function Notes({ memory }: { memory: Memory }) {
  const { names, state } = useNightbook()
  const { canChange } = useHost()
  const { counts, agents, forgotten } = state.value ?? {}
  const hasForgotten = Object.values(forgotten ?? {}).some(Boolean)
  const hadSomething = !counts || hasForgotten || counts.notes + counts.sessions > 0
  const isAlone = agents?.every((agent) => !agent.connected) ?? false
  return (
    <>
      {!memory.notes.length && (
        <Empty title="No notes yet">
          {isAlone
            ? "Connect your agents, and they save what will matter later."
            : "Your agents save one when something will matter later."}
        </Empty>
      )}
      {!memory.notes.length && isAlone && canChange && (
        <button className="button strong" onClick={() => go({ page: "settings", at: null })}>
          Connect your agents
        </button>
      )}
      {byProject(memory.notes).map(([project, notes]) => (
        <Group
          key={project ?? ""}
          title={names.project(project)}
          onOpen={project === null ? undefined : () => go({ page: "project", id: project })}
        >
          <Rows items={notes} first={FIRST} called={["more note", "more notes"]}>
            {(note) => <NoteRow key={note.id} note={note} />}
          </Rows>
        </Group>
      ))}
      {canChange && hadSomething && (
        <Forgotten projects={memory.projects.filter((project) => project.hidden)} />
      )}
    </>
  )
}
