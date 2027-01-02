import { useEffect, useRef, useState, type KeyboardEvent } from "react"
import { api, asProblem, type Problem } from "../api/client"
import type { Note, NoteChange } from "../api/types"
import { inkOf } from "../map/colours"
import { topicId, type Tree } from "../map/tree"
import { useVixiMemory } from "../vixi-memory"
import { Choice } from "../parts/choice"
import { Icon } from "../parts/icon"
import { Failed } from "../parts/parts"
import { Written } from "../parts/written"
import { go } from "../route"
import { matchWords, wordsOf } from "../search/words"
import { count, isOwnTitle, wayOf } from "../words"
import { changeOf, leaveOut, NEW, onNewer, placeOf, setDraft, type Draft } from "./drafts"
import { asWritten, DEEPEST, placesFor, type Option } from "./place"

/** The program takes no more. */
const LONGEST_TITLE = 60
const LONGEST_TEXT = 1000
/** How much is left is only said near the end. */
const NEAR = 60

/** Another sentence makes another memory, and the old one stays readable as what it replaced. */
export function EditMemory({ draft, tree }: { draft: Draft; tree: Tree }) {
  const { actions, tell } = useVixiMemory()
  const note = draft.from
  const id = note?.id ?? NEW
  const [problem, setProblem] = useState<Problem | null>(null)
  const [isSaving, setSaving] = useState(false)
  // Two keys in a row are faster than the next picture.
  const sent = useRef(false)
  const change = (part: Partial<Draft>) => setDraft(id, { ...draft, ...part })
  const place = placeOf(draft)
  const left = LONGEST_TEXT - [...draft.text.trim()].length
  const mayNot = !draft.text.trim() || left < 0 || (note !== undefined && !place.length)

  const next = note && changeOf(draft, note, tree)
  const isSame = next !== undefined && !Object.keys(next).length

  const close = () => {
    if (sent.current) return
    if (isSame) setDraft(id, null)
    else leaveOut(id, draft, tell)
  }
  const add = async () => {
    const saved = await actions.add(draft.text.trim(), place.length ? asWritten(place, tree) : [])
    tell("Saved", () => {
      void actions.forget(saved.id)
      go({ page: "topic", place: saved.place })
    })
    return saved
  }
  const edit = async (note: Note, next: NoteChange) => {
    const saved = await actions.edit(note, next)
    tell("Saved", () => {
      void actions.takeBack(note, saved)
      go({ page: "note", id: note.id })
    })
    return saved
  }
  /** Somebody else was faster: shows how it is now, and keeps what the person typed. */
  const meet = async (note: Note) => {
    const story = await api.note(note.id)
    const now = story.newer ?? story.note
    setDraft(now.id, onNewer(draft, note, now))
    if (now.id === note.id) return
    go({ page: "note", id: now.id })
    setDraft(note.id, null)
  }
  const save = async () => {
    if (sent.current || mayNot) return
    if (isSame) return setDraft(id, null)
    sent.current = true
    setSaving(true)
    setProblem(null)
    try {
      const saved = await (note && next ? edit(note, next) : add())
      go({ page: "note", id: saved.id })
      setDraft(id, null)
    } catch (cause) {
      const problem = asProblem(cause)
      if (note && problem.conflict) await meet(note).catch((cause) => setProblem(asProblem(cause)))
      else setProblem(problem)
      sent.current = false
      setSaving(false)
    }
  }
  // Somebody who comes to the field sees all places, and not only the one that is there.
  const isKnown = tree.byId.has(topicId(place))
  const here = note?.place ?? (isKnown ? place : [])
  const press = (event: KeyboardEvent) => {
    if (event.key === "Escape") close()
    else if (event.key === "Enter" && (event.metaKey || event.ctrlKey)) void save()
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  return (
    <form
      className="edit"
      aria-label={note ? "Edit this memory" : "A new memory"}
      onKeyDown={press}
      onSubmit={(event) => {
        event.preventDefault()
        void save()
      }}
    >
      {note && (
        <label>
          Title
          <input
            dir="auto"
            value={draft.title}
            maxLength={LONGEST_TITLE}
            placeholder="From the sentence"
            autoFocus
            autoComplete="off"
            onChange={(event) => change({ title: event.target.value })}
          />
        </label>
      )}
      <label>
        Sentence
        <textarea
          dir="auto"
          value={draft.text}
          rows={4}
          autoFocus={!note}
          onChange={(event) => change({ text: event.target.value })}
        />
      </label>
      {left <= NEAR && (
        <p className={left < 0 ? "too-long" : "quiet"} role="status">
          {left < 0 ? `${count(-left, "character")} too many` : `${count(left, "character")} left`}
        </p>
      )}
      <Choice
        label="Place"
        hint={note ? undefined : "Unsorted"}
        text={draft.place}
        options={placesFor(isKnown ? "" : draft.place, tree, { here, room: DEEPEST, topic: null })}
        show={(option) => <PlaceOption option={option} />}
        onType={(place) => change({ place })}
        onPick={(option) => change({ place: option.text })}
      />
      {note && (
        <About about={draft.about} tree={tree} own={note.place} onChange={(about) => change({ about })} />
      )}
      {note && draft.isNewer && <Meanwhile note={note} />}
      {problem && <Failed problem={problem} />}
      <div className="actions">
        <button className="button strong" disabled={isSaving || mayNot}>
          {isSaving ? "Saving" : "Save"}
        </button>
        <button className="button" type="button" disabled={isSaving} onClick={close}>
          Cancel
        </button>
      </div>
    </form>
  )
}

export function PlaceOption({ option }: { option: Option }) {
  return (
    <>
      <span className="dot" style={{ color: inkOf(option.place[0]) }} />
      <span className="option-text">{option.text}</span>
      {option.isNew && <small>New</small>}
    </>
  )
}

/** How the memory is since somebody else has changed it. */
function Meanwhile({ note }: { note: Note }) {
  const box = useRef<HTMLDivElement>(null)
  useEffect(() => {
    // On a phone the end of the form is further down now, with the buttons.
    const panel = box.current!.closest(".panel")!
    panel.scrollTop = panel.scrollHeight
  }, [note])
  return (
    <div className="attention" role="alert" ref={box}>
      <p>This memory was changed meanwhile.</p>
      <h3 dir="auto">{note.title}</h3>
      {!isOwnTitle(note) && (
        <p dir="auto">
          <Written text={note.text} />
        </p>
      )}
      <small dir="auto">{wayOf(note.place)}</small>
    </div>
  )
}

type AboutProps = { about: string[]; tree: Tree; own: string[]; onChange: (about: string[]) => void }

/** Other topics that it also concerns. Only those that are there, because the map shows no others. */
function About({ about, tree, own, onChange }: AboutProps) {
  const [text, setText] = useState("")
  const words = wordsOf(text)
  const names = new Set(tree.topics.filter(({ depth }) => depth).map(({ name }) => name))
  const isFree = (name: string) => ![...about, ...own].some((one) => one.toLowerCase() === name.toLowerCase())
  const options = [...names]
    .filter((name) => isFree(name) && (!words.length || matchWords(name, words)))
    .slice(0, 8)
    .map((id) => ({ id }))
  return (
    <Choice
      label="Also about"
      hint={about.length ? undefined : "Another topic"}
      text={text}
      options={options}
      show={({ id }) => <span className="option-text">{id}</span>}
      onType={setText}
      onPick={({ id }) => {
        onChange([...about, id])
        setText("")
      }}
      onBack={() => onChange(about.slice(0, -1))}
    >
      {about.map((name) => (
        <button
          key={name}
          type="button"
          className="chip"
          aria-label={`Not about ${name}`}
          onClick={() => onChange(about.filter((one) => one !== name))}
        >
          {name}
          <Icon name="close" size={12} />
        </button>
      ))}
    </Choice>
  )
}
