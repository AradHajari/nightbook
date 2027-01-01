import { useId, useState, type KeyboardEvent, type RefObject } from "react"
import { inkOf } from "../map/colours"
import { needsYou } from "../needs-you"
import { Icon } from "../parts/icon"
import { Failed, IconButton, Marked } from "../parts/parts"
import { reveal } from "../parts/scroll"
import { count, unmarked, wayOf } from "../words"
import type { Search } from "./use-search"
import { excerpt, type Found } from "./words"

type Props = {
  search: Search
  field: RefObject<HTMLInputElement | null>
  /** The results are shown, and what was open waits behind them. */
  isOpen: boolean
  /** Which result the arrow keys have reached. */
  at: number
  onAt: (at: number) => void
  onOpen: (isOpen: boolean) => void
  onPick: (id: string) => void
}

/** The field at the top. Below it stands what was found, for the keys and for a screen reader. */
export function SearchField({ search, field, isOpen, at, onAt, onOpen, onPick }: Props) {
  const id = useId()
  const [isAsked, setAsked] = useState(false)
  const all = [...search.exact, ...search.near]
  const press = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (!all.length) return
      const by = event.key === "ArrowDown" ? 1 : -1
      if (isOpen) onAt((at + by + all.length) % all.length)
      else onOpen(true)
    } else if (event.key === "Enter") {
      // Whoever is faster than the answer still gets the best one.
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
      key={found.note.id}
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
      <Result found={found} />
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
          onOpen(event.target.value.trim() !== "")
        }}
        onFocus={() => search.on && onOpen(true)}
        onClick={() => search.on && onOpen(true)}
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
      <div className="results" data-covers hidden={!isOpen || !search.on}>
        <p className="unseen" role="status">
          {isOpen &&
            search.on &&
            !search.waiting &&
            (all.length ? `${count(all.length, "memory", "memories")} found` : "")}
        </p>
        <ul id={`${id}list`} role="listbox" aria-label="Found">
          {search.exact.map(row)}
          {search.near.length > 0 && (
            <li className="results-head" role="presentation">
              Close in meaning
            </li>
          )}
          {search.near.map((found, i) => row(found, search.exact.length + i))}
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
