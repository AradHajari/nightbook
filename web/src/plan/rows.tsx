import { useState, type CSSProperties, type ReactNode } from "react"
import { Place } from "../branch/branch"
import { inkOf } from "../map/colours"
import type { Row } from "./plain"

type Shown = {
  /** Somebody looks at a row, or at none any more. */
  onNear?: (n: number | null) => void
  /** Stands beside a row. */
  controlOf?: (row: Row) => ReactNode
  /** Is under it once it is open. */
  insideOf?: (row: Row) => ReactNode
}

/** What changed, a row for each. A press on one shows the words before and now. */
export function Rows({ of, ...shown }: Shown & { of: Row[] }) {
  return (
    <ul className="rows">
      {of.map((row) => (
        <One key={row.key} row={row} {...shown} />
      ))}
    </ul>
  )
}

function One({ row, onNear, controlOf, insideOf }: Shown & { row: Row }) {
  const { n, section, title, isGone, line, place, old, now, isOpen } = row
  const [wantsOpen, setOpen] = useState(isOpen)
  const inside = insideOf?.(row)
  const canOpen = old.length + now.length > 0 || Boolean(inside)
  const isShown = wantsOpen && canOpen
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
    <li
      data-undone={row.isUndone}
      style={{ "--ink": inkOf(section) } as CSSProperties}
      onPointerEnter={(event) => event.pointerType === "mouse" && onNear?.(n)}
      onPointerLeave={() => onNear?.(null)}
    >
      {canOpen ? (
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
          {head}
        </button>
      ) : (
        <div className="row-head" data-n={n}>
          {head}
        </div>
      )}
      {controlOf?.(row)}
      {isShown && <Words of={old} name="Before" />}
      {isShown && <Words of={now} name="Now" />}
      {isShown && inside}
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
