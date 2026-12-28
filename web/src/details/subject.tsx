import { NoteRow, Rows } from "../list/rows"
import { useNightbook } from "../nightbook"
import { Empty } from "../parts/parts"
import { mapOf, notesOn, subjectId, YOU } from "../sky/graph"
import { count } from "../words"
import { Waiting } from "./details"

const FIRST = 12

/** Everything the memory holds about one subject. */
export function SubjectDetails({ name }: { name: string }) {
  const { memory } = useNightbook()
  if (!memory.value) return <Waiting problem={memory.problem} again={memory.again} />
  const id = subjectId(name)
  const star = mapOf(memory.value).large.find((mark) => mark.id === id)
  if (!star) return <Empty title="Nothing is left about this" />
  return (
    <article className="details-body">
      <h2 className="sentence" dir="auto">
        {star.name}
      </h2>
      <p className="said-by">
        {count(star.notes, "note")} {id === YOU ? "that hold everywhere" : "about it"}.
      </p>
      <section className="part rows">
        <h3>Notes</h3>
        <Rows items={notesOn(memory.value, id)} first={FIRST} called={["more note", "more notes"]}>
          {(note) => <NoteRow key={note.id} note={note} />}
        </Rows>
      </section>
    </article>
  )
}
