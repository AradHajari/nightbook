import { Fragment, useId, useState, type KeyboardEvent, type RefObject } from "react"
import type { Note } from "../api/types"
import { inkOf } from "../map/colours"
import { needsYou } from "../needs-you"
import { Icon } from "../parts/icon"
import { Failed, IconButton, Marked } from "../parts/parts"
import { reveal } from "../parts/scroll"
import { count, onDay, unmarked, wayOf } from "../words"
import { lastOf, type Search } from "./use-search"
import { excerpt, type Found } from "./words"

type Props = {
  search: Search
  field: RefObject<HTMLInputElement | null>
  /** The results are shown, and what was open waits behind them. */
  isOpen: boolean
  /** They take the place of the list. */
  isList: boolean
  /** Which result the arrow keys have reached. */
  at: number
  onAt: (at: number) => void
  onOpen: (isOpen: boolean) => void
  onPick: (id: string) => void
}

/** The field at the top. Below it stands what was found, for the keys and for a screen reader. */
export function SearchField({ search, field, isOpen, isList, at, onAt, onOpen, onPick }: Props) {
  const id = useId()
  const [isAsked, setAsked] = useState(false)
  const all = search.found
  const press = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (!all.length) return
      const by = event.key === "ArrowDown" ? 1 : -1
      if (isOpen) onAt((at + by + all.length) % all.length)
      else onOpen(true)
    } else if (event.key === "Enter") {
      // Whoever is faster than the answer still gets the best one.
      if (!search.on && !isOpen) return
      if (all[at]) onPick(all[at].note.id)
      else setAsked(true)
    } else if (event.key === "Escape") {
      if (search.text) search.clear()
      else field.current?.blur()
      onOpen(false)
    } else return
    event.preventDefault()
    event.stopPropagation()
  }
  if (isAsked && all.length) {
    setAsked(false)
    queueMicrotask(() => onPick(all[0].note.id))
  }
  const row = (found: Found, i: number) => (
    <li
      id={`${id}${i}`}
      role="option"
      aria-selected={i === at}
      ref={(line) => {
        if (i === at && isOpen && line) reveal(line.closest(".results")!, line)
      }}
      onPointerDown={(event) => event.preventDefault()}
      onPointerMove={() => i !== at && onAt(i)}
      onClick={() => onPick(found.note.id)}
    >
      {search.on ? <Result found={found} /> : <Latest note={found.note} />}
    </li>
  )
  const nothing = search.on && !search.waiting && !all.length
  return (
    <div
      className="search"
      role="search"
      data-over
      onBlur={({ currentTarget, relatedTarget }) => {
        if (!currentTarget.contains(relatedTarget) && !search.on) onOpen(false)
      }}
    >
      <Icon name="search" size={18} />
      <input
        ref={field}
        role="combobox"
        aria-label="Search your memories"
        aria-expanded={isOpen && all.length > 0}
        aria-controls={`${id}list`}
        aria-autocomplete="list"
        aria-activedescendant={isOpen && all.length ? `${id}${at}` : undefined}
        placeholder="Search"
        autoComplete="off"
        spellCheck={false}
        value={search.text}
        onChange={(event) => {
          search.type(event.target.value)
          setAsked(false)
          onAt(0)
          onOpen(true)
        }}
        // Not with the focus, which also comes back here from something that was open.
        onClick={() => onOpen(true)}
        onKeyDown={press}
      />
      {search.text && (
        <IconButton
          icon="close"
          label="Clear the search"
          size={16}
          onClick={() => {
            search.clear()
            onOpen(false)
            field.current?.focus()
          }}
        />
      )}
      <div
        className="results"
        data-covers={search.on || undefined}
        data-instead={(search.on && isList) || undefined}
        hidden={!isOpen || (!search.on && !all.length)}
      >
        <p className="unseen" role="status">
          {isOpen &&
            search.on &&
            !search.waiting &&
            (all.length ? `${count(all.length, "memory", "memories")} found` : "")}
        </p>
        <ul id={`${id}list`} role="listbox" aria-label={search.on ? "Found" : "Last saved or used"}>
          {all.map((found, i) => (
            <Fragment key={found.note.id}>
              {i === (search.on ? search.nearAt : 0) && (
                <li className="results-head" role="presentation">
                  {search.on ? "Close in meaning" : "Last saved or used"}
                </li>
              )}
              {row(found, i)}
            </Fragment>
          ))}
        </ul>
        {search.waiting && !all.length && <p className="quiet results-none">Searching</p>}
        {nothing && !search.problem && (
          <p className="quiet results-none" role="status">
            Nothing saved about this.
          </p>
        )}
        {search.problem && !all.length && <Failed problem={search.problem} />}
      </div>
    </div>
  )
}

/** One that was saved or used lately, and when. */
function Latest({ note }: { note: Note }) {
  const { made, used, place } = note
  const isUsed = used !== null && used.at > made
  return (
    <>
      <span className={needsYou(note) ? "dot ring" : "dot"} style={{ color: inkOf(place[0]) }} />
      <span className="result-title" dir="auto">
        {note.title}
      </span>
      <small className="result-place">
        {isUsed ? "Used" : "Saved"} {onDay(lastOf(note))} in {wayOf(place)}
      </small>
    </>
  )
}

function Result({ found: { note, title, text } }: { found: Found }) {
  // The sentence only if the words are there and not in the title.
  const sentence = !title.length && text.length ? excerpt(unmarked(note.text), text) : null
  return (
    <>
      <span className={needsYou(note) ? "dot ring" : "dot"} style={{ color: inkOf(note.place[0]) }} />
      <span className="result-title" dir="auto">
        <Marked text={note.title} marks={title} />
      </span>
      {sentence && (
        <small className="result-text" dir="auto">
          <Marked {...sentence} />
        </small>
      )}
      <small className="result-place" style={{ color: inkOf(note.place[0]) }}>
        {wayOf(note.place)}
      </small>
    </>
  )
}
