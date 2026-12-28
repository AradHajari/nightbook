import type { KeyboardEvent } from "react"
import type { Note } from "../api/types"
import { useHost } from "../host/use-host"
import { Elsewhere } from "../details/elsewhere"
import { useNightbook } from "../nightbook"
import { MemoryButtons } from "../parts/memory-buttons"
import { Empty, NoteMark } from "../parts/parts"
import { go, useRoute } from "../route"
import { needsYou } from "../needs-you"
import { short, shortDay, unmarked } from "../words"
import { Row, Rows } from "./rows"

const FIRST = 50

/** Notes that wait for the person, newest first, and before them the ones that disagree. */
export function toReview(notes: Note[]) {
  const waiting = notes.filter(needsYou).sort((a, b) => b.made - a.made)
  const pairs: Note[][] = []
  const seen = new Set<string>()
  for (const note of waiting) {
    if (!note.conflictsWith.length || seen.has(note.id)) continue
    const group = waiting.filter((other) => other.id === note.id || note.conflictsWith.includes(other.id))
    for (const other of group) seen.add(other.id)
    pairs.push(group)
  }
  return { pairs, single: waiting.filter((note) => !seen.has(note.id)) }
}

export function Review({ notes }: { notes: Note[] }) {
  const { actions } = useNightbook()
  const { canChange } = useHost()
  const { pairs, single } = toReview(notes)

  if (!pairs.length && !single.length) {
    return <Empty title="Nothing waits for you">New notes from your agents come here first.</Empty>
  }
  return (
    <>
      {!canChange && <Elsewhere>Open Nightbook to approve or change notes: run</Elsewhere>}
      {pairs.map((pair) => (
        <section className="group" key={pair[0].id}>
          <h2 className="group-title">
            {canChange ? "These disagree. Which one is right?" : "These disagree"}
          </h2>
          <ul>
            {pair.map((note) => (
              <ReviewRow
                key={note.id}
                note={note}
                acts={[{ name: keepWords(note), run: () => actions.keep(note) }]}
              />
            ))}
          </ul>
        </section>
      ))}
      {single.length > 0 && (
        <section className="group">
          <h2 className="group-title">
            {canChange ? "Did you mean this?" : "Not approved yet"}
            {canChange && single.length > 1 && (
              <MemoryButtons className="all">
                <button className="link" onClick={() => actions.approve(single)}>
                  Approve all {single.length}
                </button>
              </MemoryButtons>
            )}
          </h2>
          <Rows items={single} first={FIRST} called={["more note", "more notes"]}>
            {(note) => (
              <ReviewRow
                key={note.id}
                note={note}
                acts={[
                  { name: "Approve", key: "a", run: () => actions.approve([note]) },
                  { name: "Forget", key: "f", run: () => actions.forget(note.id) },
                ]}
              />
            )}
          </Rows>
        </section>
      )}
    </>
  )
}

export const keepWords = ({ conflictsWith }: Note) =>
  `Keep this, forget the other${conflictsWith.length > 1 ? "s" : ""}`

type Act = { name: string; key?: string; run: () => void }

function ReviewRow({ note, acts }: { note: Note; acts: Act[] }) {
  const route = useRoute()
  const { names, isOffline } = useNightbook()
  const { canChange } = useHost()
  // The row with the focus is the only one that hears the key, whatever else is open. Two notes that disagree have no
  // key: it opens them, so that both are read first.
  const press = (event: KeyboardEvent) => {
    if (!canChange || isOffline || !["a", "f"].includes(event.key)) return
    if (event.metaKey || event.ctrlKey || event.altKey) return
    event.preventDefault()
    event.stopPropagation()
    const act = acts.find((one) => one.key === event.key)
    if (act) act.run()
    else go({ page: "note", id: note.id })
  }
  return (
    <Row
      opens={{ page: "note", id: note.id }}
      chosen={route.page === "note" && route.id === note.id}
      mark={<NoteMark needs twin={note.conflictsWith.length > 0} />}
      text={unmarked(note.text)}
      small={`${names.project(note.project)} · ${shortDay(note.made)}`}
      className="review"
      onKeyDown={press}
    >
      {canChange && (
        <MemoryButtons className="row-actions">
          {acts.map(({ name, run }) => (
            <button
              key={name}
              className="link"
              aria-label={`${name}: ${short(unmarked(note.text), 60)}`}
              onClick={run}
            >
              {name}
            </button>
          ))}
        </MemoryButtons>
      )}
    </Row>
  )
}
