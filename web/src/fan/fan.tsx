import { useRef, type CSSProperties } from "react"
import { rowHeight } from "../parts/row-height"
import { Shortened } from "../parts/shortened"
import type { FanOf, Star } from "./fan-of"

/** The names in view have so much room. The others come when somebody goes on to them. */
const ROOM = 102
const HUB = { x: 40, r: 8, name: 78 }
/** The name and the count below the hub need this, however few rows there are. */
const LEAST = 84
/** How far the stars stand from the hub in the middle, and how much of a circle they make. */
const REACH = 72
const ARC = 1.7

type Props = {
  of: FanOf
  /** The one whose words are shown. What comes before and after it is in view too. */
  at: number
  room?: number
  /** The lines and stars come one after the other, once. */
  arrives?: boolean
  pointed?: string | null
  onPoint: (id: string | null) => void
  onOpen: (id: string) => void
}

/** The first name in view: the one before the current one, or else as many of the last ones as there is room for. */
export const firstInView = (at: number, all: number, rows: number) =>
  Math.max(0, Math.min(at - 1, all - rows))

/** A project and what hangs on it, each in a row of its own, so that every star has a name. */
export function Fan({ of, at, room = ROOM, arrives, pointed, onPoint, onOpen }: Props) {
  const row = rowHeight()
  const rows = Math.min(Math.floor(room / row), of.stars.length)
  const height = Math.max(LEAST, rows * row)
  const first = firstInView(at, of.stars.length, rows)
  const stars = of.stars.slice(first, first + rows)
  const read = pointed ?? of.stars[at]?.id
  // What comes into view later is there at once.
  const began = useRef(at)
  if (began.current !== at) began.current = -1
  const isArriving = arrives && began.current === at
  const hub = { x: HUB.x, y: height / 2 - 14 }
  const spot = (i: number) => {
    const off = i - (rows - 1) / 2
    // One alone stands right beside the hub.
    const middle = rows === 1 ? hub.y : height / 2
    return { x: hub.x + 10 + REACH * Math.sqrt(1 - (off / ARC) ** 2), y: middle + off * row }
  }
  const style = (i: number) => {
    const { x, y } = spot(i)
    return { left: x - 12, top: y - row / 2, height: row, "--i": i } as CSSProperties
  }
  return (
    <div className="fan" style={{ height }} data-arrives={isArriving || undefined}>
      <p className="fan-hub" style={{ left: hub.x - HUB.name / 2, top: hub.y + 13, width: HUB.name }}>
        <b>
          <Shortened text={of.hub} lines={2} />
        </b>
        {of.stars.length < 2 && of.count}
      </p>
      <ul>
        {stars.map((star, i) => (
          <li
            key={star.id}
            style={style(i)}
            data-lit={star.lit || undefined}
            data-gone={star.gone || undefined}
          >
            <button
              data-read={star.id === read || undefined}
              aria-current={star.id === of.stars[at]?.id || undefined}
              aria-description={star.whole}
              disabled={star.gone}
              onClick={() => onOpen(star.id)}
              // Not on entering: a row that comes under a mouse at rest was not pointed at.
              onPointerMove={() => onPoint(star.id)}
              onPointerLeave={() => onPoint(null)}
              onFocus={() => onPoint(star.id)}
              onBlur={() => onPoint(null)}
            >
              <Shortened text={star.name} shared={star.shared} lines={1} />
              {star.after && <small>{star.after}</small>}
            </button>
          </li>
        ))}
      </ul>
      <svg width={hub.x + 10 + REACH + 20} height={height} aria-hidden="true">
        <radialGradient id="fan-light">
          <stop offset="0" stopColor="var(--accent)" stopOpacity="0.55" />
          <stop offset="1" stopColor="var(--accent)" stopOpacity="0" />
        </radialGradient>
        <circle cx={hub.x} cy={hub.y} r={HUB.r} />
        {/* The lines stay where they are, and the stars move along them. */}
        {stars.map(
          (star, i) =>
            !star.away && (
              <g key={i} style={{ "--i": i } as CSSProperties} {...lookOf(star)}>
                <path className="fan-line" d={line(hub, spot(i))} pathLength={1} />
              </g>
            ),
        )}
        {stars.map((star, i) => (
          <Dot key={star.id} star={star} {...spot(i)} i={i} />
        ))}
      </svg>
    </div>
  )
}

type Spot = { x: number; y: number }

const lookOf = ({ lit, waits, gone }: Star) => ({
  "data-lit": lit || undefined,
  "data-waits": waits || undefined,
  "data-gone": gone || undefined,
})

function Dot({ star, x, y, i }: Spot & { star: Star; i: number }) {
  const place = { transform: `translate(${x}px, ${y}px)`, "--i": i } as CSSProperties
  return (
    <g style={place} {...lookOf(star)}>
      <g className="fan-star">
        <circle className="fan-halo" r={16} fill="url(#fan-light)" />
        <circle className="fan-ring" r={star.size + 4.5} />
        <circle data-kind={star.kind} r={star.size} opacity={star.bright} />
      </g>
    </g>
  )
}

/** It leaves the hub sideways, clear of the name below, and stops short of the star. */
function line(from: Spot, to: Spot) {
  const [start, end] = [from.x + HUB.r + 5, to.x - 11]
  const late = start + (end - start) * 0.6
  return `M${start} ${from.y}C${end} ${from.y} ${late} ${to.y} ${end} ${to.y}`
}
