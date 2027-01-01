import { useRef, useState, type KeyboardEvent } from "react"
import { asProblem, type Problem } from "../api/client"
import type { Note, NoteChange } from "../api/types"
import { inkOf } from "../map/colours"
import type { Tree } from "../map/tree"
import { useNightbook } from "../nightbook"
import { Choice } from "../parts/choice"
import { Icon } from "../parts/icon"
import { Failed } from "../parts/parts"
import { go } from "../route"
import { matchWords, wordsOf } from "../search/words"
import { count } from "../words"
import { setDraft, type Draft } from "./drafts"
import { asWritten, placesFor, readPlace, type Option } from "./place"

/** The program takes no more. */
const LONGEST_TITLE = 60
const LONGEST_TEXT = 1000
/** How much is left is only said near the end. */
const NEAR = 60

/** Another sentence makes another memory, and the old one stays readable as what it replaced. */
export function EditMemory({ note, draft, tree }: { note: Note; draft: Draft; tree: Tree }) {
  const { actions, tell } = useNightbook()
  const [problem, setProblem] = useState<Problem | null>(null)
  const [isSaving, setSaving] = useState(false)
  // Two keys in a row are faster than the next picture.
  const sent = useRef(false)
  const change = (part: Partial<Draft>) => setDraft(note.id, { ...draft, ...part })
  const next = changeOf(note, draft, tree)
  const left = LONGEST_TEXT - [...draft.text.trim()].length
  const mayNot = !draft.text.trim() || left < 0 || !readPlace(draft.place).length

  const close = () => {
    if (sent.current) return
    setDraft(note.id, null)
    if (Object.keys(next).length) tell("Your changes were left out", () => setDraft(note.id, draft))
  }
  const save = async () => {
    if (sent.current || mayNot) return
    if (!Object.keys(next).length) return setDraft(note.id, null)
    sent.current = true
    setSaving(true)
    setProblem(null)
    try {
      const saved = await actions.edit(note, next)
      tell("Saved", () => {
        void actions.takeBack(note, saved)
        go({ page: "note", id: note.id })
      })
      go({ page: "note", id: saved.id })
      setDraft(note.id, null)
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
      className="edit"
      aria-label="Edit this memory"
      onKeyDown={press}
      onSubmit={(event) => {
        event.preventDefault()
        void save()
      }}
    >
      <label>
        Title
        <input
          dir="auto"
          value={draft.title}
          maxLength={LONGEST_TITLE}
          autoFocus
          autoComplete="off"
          onChange={(event) => change({ title: event.target.value })}
        />
      </label>
      <label>
        Sentence
        <textarea
          dir="auto"
          value={draft.text}
          rows={4}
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
        text={draft.place}
        options={placesFor(draft.place === note.place.join(" › ") ? "" : draft.place, tree, note.place)}
        show={(option) => <PlaceOption option={option} />}
        onType={(place) => change({ place })}
        onPick={(option) => change({ place: option.text })}
      />
      <About about={draft.about} tree={tree} own={note.place} onChange={(about) => change({ about })} />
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

/** Only what is something else than before. */
function changeOf(note: Note, draft: Draft, tree: Tree): NoteChange {
  const [title, text] = [draft.title.trim(), draft.text.trim()]
  const place = readPlace(draft.place)
  const written = place.length ? asWritten(place, tree) : note.place
  return {
    ...(title && title !== note.title && { title }),
    ...(text !== note.text && { text }),
    ...(written.join("\n") !== note.place.join("\n") && { place: written }),
    ...(draft.about.join("\n") !== note.about.join("\n") && { about: draft.about }),
  }
}

type AboutProps = { about: string[]; tree: Tree; own: string[]; onChange: (about: string[]) => void }

/** Other topics that it also concerns. */
function About({ about, tree, own, onChange }: AboutProps) {
  const [text, setText] = useState("")
  const words = wordsOf(text)
  const names = new Set(tree.topics.filter(({ depth }) => depth).map(({ name }) => name))
  const isFree = (name: string) => ![...about, ...own].some((one) => one.toLowerCase() === name.toLowerCase())
  const known = [...names]
    .filter((name) => isFree(name) && (!words.length || matchWords(name, words)))
    .slice(0, 6)
  const typed = text.trim()
  const isNew = typed && isFree(typed) && !known.some((name) => name.toLowerCase() === typed.toLowerCase())
  const options = [...known, ...(isNew ? [typed] : [])].map((id) => ({ id, isNew: !names.has(id) }))
  return (
    <Choice
      label="Also about"
      hint={about.length ? undefined : "Another topic"}
      text={text}
      options={options}
      show={({ id, isNew }) => (
        <>
          <span className="option-text">{id}</span>
          {isNew && <small>New</small>}
        </>
      )}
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
