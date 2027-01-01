import { useRef, useState, type KeyboardEvent } from "react"
import { asProblem, type Problem } from "../api/client"
import type { Note, NoteChange } from "../api/types"
import { inkOf } from "../map/colours"
import { topicId, type Tree } from "../map/tree"
import { useNightbook } from "../nightbook"
import { Choice } from "../parts/choice"
import { Icon } from "../parts/icon"
import { Failed } from "../parts/parts"
import { go } from "../route"
import { matchWords, wordsOf } from "../search/words"
import { count } from "../words"
import { leaveOut, NEW, setDraft, type Draft } from "./drafts"
import { asWritten, DEEPEST, placesFor, readPlace, type Option } from "./place"

/** The program takes no more. */
const LONGEST_TITLE = 60
const LONGEST_TEXT = 1000
/** How much is left is only said near the end. */
const NEAR = 60

type Props = {
  /** Without one the person writes a new memory. */
  note: Note | null
  draft: Draft
  tree: Tree
}

/** Another sentence makes another memory, and the old one stays readable as what it replaced. */
export function EditMemory({ note, draft, tree }: Props) {
  const { actions, tell } = useNightbook()
  const id = note?.id ?? NEW
  const [problem, setProblem] = useState<Problem | null>(null)
  const [isSaving, setSaving] = useState(false)
  // Two keys in a row are faster than the next picture.
  const sent = useRef(false)
  const change = (part: Partial<Draft>) => setDraft(id, { ...draft, ...part })
  const place = readPlace(draft.place)
  const left = LONGEST_TEXT - [...draft.text.trim()].length
  const mayNot = !draft.text.trim() || left < 0 || (note !== null && !place.length)

  const next = note && changeOf(note, draft, tree)
  const isSame = next !== null && !Object.keys(next).length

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
      sent.current = false
      setProblem(asProblem(cause))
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
          {left < 0 ? `${count(-left, "letter")} too many` : `${count(left, "letter")} left`}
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

/** Only what is something else than before. An empty title is made from the sentence again. */
function changeOf(note: Note, draft: Draft, tree: Tree): NoteChange {
  const [title, text] = [draft.title.trim(), draft.text.trim()]
  const place = readPlace(draft.place)
  const written = place.length ? asWritten(place, tree) : note.place
  return {
    ...(title !== note.title && { title }),
    ...(text !== note.text && { text }),
    ...(written.join("\n") !== note.place.join("\n") && { place: written }),
    ...(draft.about.join("\n") !== note.about.join("\n") && { about: draft.about }),
  }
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
