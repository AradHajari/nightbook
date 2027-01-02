import { useState, type CSSProperties } from "react"
import { Place } from "../branch/branch"
import { inkOf } from "../map/colours"
import type { Row } from "./plain"

/** What changed, a row for each. A press on one shows the words before and now. */
export function Rows({ of }: { of: Row[] }) {
  return (
    <ul className="rows">
      {of.map((row) => (
        <One key={row.key} row={row} />
      ))}
    </ul>
  )
}

function One({ row: { n, section, title, isGone, line, place, old, now, isOpen } }: { row: Row }) {
  const [isShown, setShown] = useState(isOpen)
  const hasMore = old.length + now.length > 0
  const head = (
    <>
      <span className="row-title" dir="auto" data-gone={isGone || undefined}>
        {title}
      </span>
      <span className="row-line">
        <span dir="auto">{line}</span> {place.length > 0 && <Place of={place} section={section} />}
      </span>
    </>
  )
  return (
    <li style={{ "--ink": inkOf(section) } as CSSProperties}>
      {hasMore ? (
        <button data-n={n} aria-expanded={isShown} onClick={() => setShown(!isShown)}>
          {head}
        </button>
      ) : (
        <div data-n={n}>{head}</div>
      )}
      {isShown && <Words of={old} name="Before" />}
      {isShown && <Words of={now} name="Now" />}
    </li>
  )
}

const Words = ({ of, name }: { of: string[]; name: string }) =>
  of.length > 0 && (
    <div className="row-words">
      <small>{name}</small>
      {of.map((text, i) => (
        <p key={i} dir="auto">
          {text}
        </p>
      ))}
    </div>
  )
