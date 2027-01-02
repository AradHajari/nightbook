import { Fragment, useId, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react"
import { inkOf } from "../map/colours"
import { isInMustKnow } from "../panel/place"
import { Icon } from "../parts/icon"
import type { Below, Branch, Leaf } from "./branch-of"
import { taper, type Spot } from "./taper"

type Shown = {
  /** Those whose sentence is shown. */
  open: ReadonlySet<string>
  onPress?: (id: string) => void
  onAct?: (id: string) => void
  /** A longer sentence is cut after so many lines. */
  lines?: number
  onCut?: (isCut: boolean) => void
  /** The branches grow, once. */
  arrives?: boolean
  /** One is read at a time, and what becomes of it is said aloud. Every title leads somewhere then. */
  oneByOne?: boolean
}

/** A piece of the map: a few memories, each at the tip of the branch of its topic. */
export function Branches({ of, ...shown }: Shown & { of: Branch[] }) {
  return (
    <div className="branches" data-arrives={shown.arrives || undefined}>
      {of.map((branch) => (
        <Topic key={branch.place.join("\n")} branch={branch} {...shown} />
      ))}
    </div>
  )
}

function Topic({ branch, ...shown }: Shown & { branch: Branch }) {
  const box = useRef<HTMLElement>(null)
  const drawn = useDrawn(box)
  return (
    <section className="branch" ref={box} style={{ "--ink": inkOf(branch.place[0]) } as CSSProperties}>
      {drawn && <Drawing leaves={branch.leaves} at={drawn} />}
      <Place of={branch.place} />
      <ul>
        {branch.leaves.map((leaf) => (
          <Memory key={leaf.id} leaf={leaf} {...shown} />
        ))}
      </ul>
    </section>
  )
}

/** "Projects › Harbour", in the colour of its section. That is the first name, unless a part of the place is said. */
export function Place({ of, section = of[0] }: { of: string[]; section?: string }) {
  return (
    <span className="place" style={{ "--ink": inkOf(section) } as CSSProperties}>
      {of.map((name, i) => (
        <Fragment key={i}>
          {i > 0 && " › "}
          <bdi>{name}</bdi>
        </Fragment>
      ))}
    </span>
  )
}

function Memory({ leaf, open, onPress, onAct, lines, onCut, oneByOne }: Shown & { leaf: Leaf }) {
  const { id, title, text, isStart, below, old } = leaf
  const [isBefore, setBefore] = useState(isInMustKnow(leaf.place))
  const isOpen = open.has(id)
  const say = (words: string) =>
    lines && isOpen ? <Cut text={words} lines={lines} onCut={onCut} /> : <span dir="auto">{words}</span>
  const name = isStart && isOpen ? say(text!) : <span dir="auto">{title}</span>
  const hasMore = text !== null || (below !== null && !below.loud)
  return (
    <li className="memory" data-id={id} data-open={isOpen || undefined} data-gone={leaf.gone || undefined}>
      <p className="memory-title">
        {onPress && (hasMore || oneByOne) ? (
          <button
            aria-expanded={oneByOne ? undefined : isOpen}
            aria-current={(oneByOne && isOpen) || undefined}
            title={(!isOpen && text) || undefined}
            onClick={() => onPress(id)}
          >
            {name}
            {!oneByOne && <Icon name="open" size={14} />}
          </button>
        ) : (
          name
        )}
      </p>
      {isOpen && text && !isStart && !old && <p className="memory-text">{say(text)}</p>}
      {old && (
        <div className="memory-text">
          <button aria-expanded={isBefore} onClick={() => setBefore(!isBefore)}>
            {say(text ?? title)}
          </button>
          {isBefore && (
            <p className="memory-old" dir="auto">
              Before: {old}
            </p>
          )}
        </div>
      )}
      {below && (isOpen || below.loud) && (
        <Small below={below} role={oneByOne && isOpen ? "status" : undefined} onAct={() => onAct?.(id)} />
      )}
    </li>
  )
}

type CutProps = { text: string; lines: number; onCut?: (isCut: boolean) => void }

/** Text in at most so many lines. */
function Cut({ text, lines, onCut }: CutProps) {
  const box = useRef<HTMLSpanElement>(null)
  useLayoutEffect(() => {
    const look = () => box.current && onCut?.(box.current.scrollHeight > box.current.clientHeight + 1)
    look()
    void document.fonts.ready.then(look)
    const resized = new ResizeObserver(look)
    resized.observe(box.current!)
    return () => resized.disconnect()
  }, [text, lines])
  return (
    <span className="cut" dir="auto" ref={box} style={{ WebkitLineClamp: lines }}>
      {text}
    </span>
  )
}

type SmallProps = { below: Below; role?: "status"; onAct: () => void }

function Small({ below: { text, place = [], section, act, loud }, role, onAct }: SmallProps) {
  return (
    <div className="memory-below" role={role} data-loud={loud || undefined}>
      {text && <span dir="auto">{text}</span>}
      {place.length > 0 && <Place of={place} section={section} />}
      {act && <button onClick={onAct}>{act}</button>}
    </div>
  )
}

/** Where the lines have to go: beside the middle of the first line of each title. */
type Drawn = { unit: number; hub: Spot; tips: Spot[] }

const HUB = 7
const TIP = 21

function useDrawn(box: RefObject<HTMLElement | null>) {
  const [drawn, setDrawn] = useState<Drawn | null>(null)
  const measure = () => {
    if (!box.current) return
    const { top } = box.current.getBoundingClientRect()
    const unit = Number.parseFloat(getComputedStyle(document.documentElement).fontSize) / 16
    const middle = (element: Element) =>
      element.getBoundingClientRect().top - top + Number.parseFloat(getComputedStyle(element).lineHeight) / 2
    const now: Drawn = {
      unit,
      hub: { x: HUB * unit, y: middle(box.current.querySelector(".place")!) },
      tips: [...box.current.querySelectorAll(".memory-title span")].map((title) => ({
        x: TIP * unit,
        y: middle(title),
      })),
    }
    setDrawn((before) => (JSON.stringify(before) === JSON.stringify(now) ? before : now))
  }
  // Each time something else is shown, before anybody sees it.
  useLayoutEffect(measure)
  useLayoutEffect(() => {
    const resized = new ResizeObserver(measure)
    resized.observe(box.current!)
    return () => resized.disconnect()
  }, [])
  return drawn
}

function Drawing({ leaves, at: { unit, hub, tips } }: { leaves: Leaf[]; at: Drawn }) {
  const glow = useId()
  const from = { transformOrigin: `${hub.x}px ${hub.y}px` }
  return (
    <svg className="branch-drawing" aria-hidden="true">
      <radialGradient id={glow} className="glow">
        <stop offset="0" />
        <stop offset="1" stopOpacity="0" />
      </radialGradient>
      <linearGradient id={`${glow}in`}>
        <stop offset="0" stopColor="var(--line-ink)" stopOpacity="0" />
        <stop offset="1" stopColor="var(--line-ink)" />
      </linearGradient>
      <path className="twig-in" d={comingIn(hub, unit)} fill={`url(#${glow}in)`} />
      {tips.map((tip, i) => (
        <path key={i} className="twig" style={from} d={taper(hub, tip, 2.6 * unit, 1.1 * unit)} />
      ))}
      <circle cx={hub.x} cy={hub.y} r={12 * unit} fill={`url(#${glow})`} />
      <circle className="hub" cx={hub.x} cy={hub.y} r={5 * unit} />
      {/* One that has just come is measured now, and drawn before anybody sees this. */}
      {leaves.slice(0, tips.length).map((leaf, i) => {
        const place = { cx: tips[i].x, cy: tips[i].y }
        const r = (2.7 + 1.5 * leaf.strength) * unit
        return (
          <g
            key={leaf.id}
            className="dot"
            data-waits={leaf.waits || undefined}
            data-gone={leaf.gone || undefined}
          >
            <circle {...place} r={r * 3} fill={`url(#${glow})`} />
            <circle {...place} r={r} />
          </g>
        )
      })}
    </svg>
  )
}

/** The branch that the topic itself hangs on. It comes from where the rest of the map would be. */
function comingIn({ x, y }: Spot, unit: number) {
  const [w, h] = [3.6 * unit, 2.6 * unit]
  const start = { x: x - 26 * unit, y: y - 9 * unit }
  return `M${start.x} ${start.y - w / 2}Q${x - 12 * unit} ${y - w / 2} ${x} ${y - h / 2}V${y + h / 2}Q${x - 12 * unit} ${y + w / 2} ${start.x} ${start.y + w / 2}Z`
}
