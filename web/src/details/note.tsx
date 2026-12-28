import { useRef, useState, type KeyboardEvent } from "react"
import { changed } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { Note, NoteStory } from "../api/types"
import { useLive } from "../api/use-live"
import { useHost } from "../host/use-host"
import { keepWords } from "../list/review"
import { NoteRow } from "../list/rows"
import { useNightbook } from "../nightbook"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed } from "../parts/parts"
import { go } from "../route"
import { needsYou } from "../needs-you"
import { count, date, day, NO_PROJECT, onDay, short, titleOf, unmarked } from "../words"
import { BringBack } from "./bring-back"
import { Waiting } from "./details"
import { setDraft, useDraft } from "./drafts"
import { Elsewhere } from "./elsewhere"
import { EraseDialog } from "./erase"
import { Written } from "./prose"

/** More than a sentence belongs in the project's own documents. The program takes no more. */
const LONGEST = 1000
/** How much is left is only said near the end. */
const NEAR = 100

export function NoteDetails({ id }: { id: string }) {
  const { memory, isOffline } = useNightbook()
  const { value: story, problem, again } = useLive(`note:${id}`, ["memory"], () => api.note(id))
  const draft = useDraft(id)
  const [erasing, setErasing] = useState(false)
  const { canChange } = useHost()
  // The list has the note already, so its words are there at once.
  const known = memory.value?.notes.find((note) => note.id === id)
  if (!story && !known) return <Waiting problem={problem} again={again} />

  const note = story && known ? { ...story.note, ...known } : (story?.note ?? known!)
  const others = memory.value?.notes.filter((other) => note.conflictsWith.includes(other.id)) ?? []
  const editing = canChange && draft !== null
  return (
    <article className="details-body">
      {editing ? (
        <NoteForm note={note} text={draft} />
      ) : (
        <h2 className="sentence" dir="auto" data-long={note.text.length > 180 || undefined}>
          <Written text={note.text} />
        </h2>
      )}
      <WhoSaidIt note={note} />
      {!canChange && <Elsewhere />}
      {canChange && !editing && (
        <NoteActions
          note={note}
          isNewest={others.every((other) => other.made <= note.made)}
          onEdit={() => setDraft(id, note.text)}
          onErase={() => setErasing(true)}
        />
      )}
      {!editing && others.length > 0 && <Others note={note} others={others} />}
      {!story && problem && !isOffline && <Failed problem={problem} again={again} />}
      {story?.newer && <Newer note={story.newer} />}
      {story && <Quote story={story} />}
      {story && <Before story={story} />}
      {erasing && (
        <EraseDialog
          id={note.id}
          title="Erase this note for good?"
          what="note"
          words={note.text}
          onClose={() => setErasing(false)}
        />
      )}
    </article>
  )
}

function WhoSaidIt({ note }: { note: Note }) {
  const { names } = useNightbook()
  const { canChange } = useHost()
  const disputed = note.conflictsWith.length > 0
  const { project } = note
  return (
    <p className="said-by">
      {note.agent === null
        ? "You wrote this"
        : `${names.agent(note.agent)}${note.agent === "import" ? "" : " saved this"}`}{" "}
      {onDay(note.made)}
      {names.on(note.computer)}
      {project === null ? (
        ". It holds everywhere"
      ) : (
        <>
          , {project === NO_PROJECT ? "in" : "for"}{" "}
          <button className="link" onClick={() => go({ page: "project", id: project })}>
            {names.project(project)}
          </button>
        </>
      )}
      . {note.agent !== null && note.confirmed && !disputed && "You approved it."}
      {!disputed && !note.confirmed && note.accepted && (
        <>Approved by itself.{canChange && " Approve it yourself, and no agent can hide or replace it."}</>
      )}
      {!disputed && needsYou(note) && <span className="needs-text">You have not approved it yet.</span>}
      {note.used && ` ${foundAgain(note.used)}`}
    </p>
  )
}

/** How often agents came back to it. */
const foundAgain = ({ times, at }: { times: number; at: number }) =>
  times === 1 ? `Found once, ${onDay(at)}.` : `Found ${times.toLocaleString("en")} times, last ${onDay(at)}.`

type ActionsProps = { note: Note; isNewest: boolean; onEdit: () => void; onErase: () => void }

function NoteActions({ note, isNewest, onEdit, onErase }: ActionsProps) {
  const { actions } = useNightbook()
  if (note.hidden) return <BringBack id={note.id} project={note.project} onErase={onErase} />
  const forget = () => {
    void actions.forget(note.id)
    go({ page: "home" })
  }
  return (
    <MemoryButtons>
      {note.conflictsWith.length > 0 && <Keep note={note} isNewest={isNewest} />}
      {!note.confirmed && !note.conflictsWith.length && (
        <button
          className={note.accepted ? "button" : "button strong"}
          onClick={() => actions.approve([note])}
        >
          Approve
        </button>
      )}
      {!note.replacedBy && (
        <button className="button" onClick={onEdit}>
          Edit
        </button>
      )}
      <button className="button" onClick={forget}>
        Forget
      </button>
      <button className="button" onClick={onErase}>
        Erase for good
      </button>
    </MemoryButtons>
  )
}

/** Editing saves a new note in the person's own words. The old one stays readable as what it replaced. */
function NoteForm({ note, text }: { note: Note; text: string }) {
  const { id } = note
  const [problem, setProblem] = useState<Problem | null>(null)
  const [saving, setSaving] = useState(false)
  // Two keys in a row are faster than the next picture.
  const sent = useRef(false)
  const { actions, tell } = useNightbook()
  const next = text.trim()
  const left = LONGEST - [...next].length

  const close = () => {
    if (sent.current) return
    setDraft(id, null)
    if (next && next !== note.text) tell("Your changes were left out", () => setDraft(id, text))
  }
  const save = async () => {
    if (sent.current || !next || left < 0) return
    if (next === note.text) return setDraft(id, null)
    sent.current = true
    setSaving(true)
    setProblem(null)
    try {
      const saved = await api.save({ text: next, about: note.about, project: note.project, replaces: id })
      changed("memory")
      tell("Saved", () => {
        void actions.takeBack(saved.id)
        go({ page: "note", id })
      })
      go({ page: "note", id: saved.id })
      setDraft(id, null)
    } catch (cause) {
      sent.current = false
      setProblem(asProblem(cause))
      setSaving(false)
    }
  }
  const press = (event: KeyboardEvent) => {
    if (event.key === "Escape") close()
    else if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) void save()
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  return (
    <form
      className="note-form"
      onKeyDown={press}
      onSubmit={(event) => {
        event.preventDefault()
        void save()
      }}
    >
      <h2 className="unseen">Edit this note</h2>
      <textarea
        className="sentence"
        aria-label="The note"
        dir="auto"
        data-long={text.length > 180 || undefined}
        autoFocus
        readOnly={saving}
        value={text}
        onFocus={(event) => event.target.setSelectionRange(text.length, text.length)}
        onChange={(event) => setDraft(id, event.target.value)}
      />
      {problem && <Failed problem={problem} />}
      <div className="actions">
        <button className="button strong" disabled={saving || !next || left < 0}>
          {saving ? "Saving" : "Save"}
        </button>
        <button className="button" type="button" disabled={saving} onClick={close}>
          Cancel
        </button>
        <span className={left < 0 ? "needs-text" : "quiet"} role="status">
          {left <= NEAR &&
            (left < 0 ? `${count(-left, "letter")} too many` : `${count(left, "letter")} left`)}
        </span>
      </div>
    </form>
  )
}

/** What the other side says, each with its own choice. */
function Others({ note, others }: { note: Note; others: Note[] }) {
  const { names } = useNightbook()
  const { canChange } = useHost()
  if (!canChange) {
    return (
      <section className="part rows">
        <h3>This one disagrees</h3>
        <ul>
          {others.map((other) => (
            <NoteRow key={other.id} note={other} />
          ))}
        </ul>
      </section>
    )
  }
  const newest = Math.max(note.made, ...others.map((other) => other.made))
  return others.map((other) => (
    <section className="part other-side" key={other.id}>
      <h3>{others.length > 1 ? "This one says something else" : "The other one says"}</h3>
      <p className="sentence" dir="auto" data-long={other.text.length > 180 || undefined}>
        <Written text={other.text} />
      </p>
      <small>
        {other.agent ? names.agent(other.agent) : "You"}
        {names.on(other.computer)}, {day(other.made)}
      </small>
      <MemoryButtons>
        <Keep note={other} isNewest={other.made === newest && note.made < newest} />
      </MemoryButtons>
    </section>
  ))
}

/** Only one of them can be the obvious choice, and that is what was said last. */
function Keep({ note, isNewest }: { note: Note; isNewest: boolean }) {
  const { actions } = useNightbook()
  const keep = () => {
    void actions.keep(note)
    go({ page: "note", id: note.id })
  }
  return (
    <button
      className={isNewest ? "button strong choose" : "button choose"}
      aria-label={`${keepWords(note)}: ${short(unmarked(note.text), 60)}`}
      onClick={keep}
    >
      {keepWords(note)}
    </button>
  )
}

function Quote({ story: { note, message, session } }: { story: NoteStory }) {
  const { names } = useNightbook()
  if (!note.quote) return null
  const from = message && message.text.includes(note.quote) ? message.text : note.quote
  const at = from.indexOf(note.quote)
  return (
    <section className="part">
      <h3>{message ? `You said ${onDay(message.said)}` : "In these words"}</h3>
      <blockquote dir="auto">
        {from.slice(0, at)}
        <mark>{note.quote}</mark>
        {from.slice(at + note.quote.length)}
      </blockquote>
      {message && session && (
        <button
          className="link talk-link"
          onClick={() => go({ page: "session", id: session.id, message: message.id })}
        >
          <span>Open the conversation</span>
          <small>
            <bdi>{titleOf(session)}</bdi>, {names.agent(session.agent)}
          </small>
        </button>
      )}
    </section>
  )
}

function Newer({ note }: { note: Note }) {
  return (
    <section className="part">
      <h3>Replaced {onDay(note.made)}</h3>
      <button className="link newer" dir="auto" onClick={() => go({ page: "note", id: note.id })}>
        <Written text={note.text} />
      </button>
    </section>
  )
}

function Before({ story: { history } }: { story: NoteStory }) {
  const { names } = useNightbook()
  if (!history.length) return null
  return (
    <section className="part">
      <h3>Before</h3>
      <ol className="history">
        {history.map(({ note: old, until }) => (
          <li key={old.id}>
            <p dir="auto">
              <Written text={old.text} />
            </p>
            <small>
              Until {date(until)}, {old.agent ? names.agent(old.agent) : "you"}
            </small>
          </li>
        ))}
      </ol>
    </section>
  )
}
