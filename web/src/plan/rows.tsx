import { useState, type CSSProperties, type ReactNode } from "react"
import { Place } from "../branch/branch"
import { inkOf } from "../map/colours"
import { Icon } from "../parts/icon"
import type { Row, Words } from "./plain"

type Shown = {
  /** Nothing in it can be pressed. */
  isStill?: boolean
  /** Somebody looks at a row, or at none any more. */
  onNear?: (n: number | null) => void
  /** Stands beside a row. */
  controlOf?: (row: Row) => ReactNode
  /** Is under it once it is open. */
  insideOf?: (row: Row) => ReactNode
  /** What its two sides are called. */
  sides?: [string, string]
}

/** What changed, a row for each. A press on one shows more of it. */
export function Rows({ of, ...shown }: Shown & { of: Row[] }) {
  return (
    <ul className="rows">
      {of.map((row) => (
        <One key={row.key} row={row} {...shown} />
      ))}
    </ul>
  )
}

function One({ row, isStill, onNear, controlOf, insideOf, sides = ["Before", "Now"] }: Shown & { row: Row }) {
  const { n, section, title, isGone, line, place, old, now, isOpen } = row
  const [wantsOpen, setOpen] = useState(isOpen)
  const inside = insideOf?.(row)
  const hasMore = old.length + now.length > 0 || Boolean(inside)
  const isShown = (isStill ? isOpen : wantsOpen) && hasMore
  const head = (
    <>
      <span className="row-title" dir="auto" data-gone={isGone || undefined}>
        {title}
      </span>
      <span className="row-line">
        <span dir="auto">{line}</span>
        {place.length > 0 && (
          <>
            {" "}
            <Place of={place} section={section} />
          </>
        )}
      </span>
    </>
  )
  return (
    <li
      data-undone={row.isUndone}
      style={{ "--ink": inkOf(section) } as CSSProperties}
      onPointerEnter={(event) => event.pointerType === "mouse" && onNear?.(n)}
      onPointerLeave={() => onNear?.(null)}
    >
      {hasMore && !isStill ? (
        <button
          className="row-head"
          data-n={n}
          aria-expanded={isShown}
          onClick={({ isTrusted }) => {
            setOpen(!isShown)
            // Not where a press on the map opened it: there all stay marked.
            if (isTrusted) onNear?.(isShown ? null : n)
          }}
        >
          <span>{head}</span>
          <Icon name="open" size={14} />
        </button>
      ) : (
        <div className="row-head" data-n={n}>
          <span>{head}</span>
        </div>
      )}
      {controlOf?.(row)}
      {isShown && <Side of={old} name={now.length ? sides[0] : null} />}
      {isShown && <Side of={now} name={old.length ? sides[1] : null} />}
      {isShown && inside}
    </li>
  )
}

const Side = ({ of, name }: { of: Words[]; name: string | null }) =>
  of.length > 0 && (
    <div className="row-words">
      {name && <small>{name}</small>}
      {of.map(({ title, place, text }, i) => (
        <div key={i}>
          {title && <strong dir="auto">{title}</strong>}
          {place && <Place of={place} />}
          {text && <p dir="auto">{text}</p>}
        </div>
      ))}
    </div>
  )
