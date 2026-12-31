import { Fragment, useId, useLayoutEffect, useRef, useState, type CSSProperties, type RefObject } from "react"
import { inkOf } from "../map/colours"
import { Icon } from "../parts/icon"
import type { Act, Below, Branch, Leaf, Neighbour } from "./branch-of"
import { taper, type Spot } from "./taper"

type Shown = {
  /** Those whose sentence is shown. */
  open: ReadonlySet<string>
  onPress?: (id: string) => void
  onAct?: (id: string, act: Act) => void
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
  const [pointed, setPointed] = useState<Neighbour | null>(null)
  return (
    <section className="branch" ref={box} style={{ "--ink": inkOf(branch.place[0]) } as CSSProperties}>
      {drawn && <Drawing branch={branch} at={drawn} pointed={pointed} onPoint={setPointed} />}
      <Place of={branch.place} beside={pointed?.title} />
      <ul>
        {branch.leaves.map((leaf) => (
          <Memory key={leaf.id} leaf={leaf} {...shown} />
        ))}
      </ul>
    </section>
  )
}

/** "Projects › Harbour", in the colour of its section. */
export function Place({ of, beside }: { of: string[]; beside?: string }) {
  return (
    <p className="place" style={{ "--ink": inkOf(of[0]) } as CSSProperties}>
      {of.map((name, i) => (
        <Fragment key={i}>
          {i > 0 && " › "}
          <bdi>{name}</bdi>
        </Fragment>
      ))}
      {beside && <span className="beside"> · {beside}</span>}
    </p>
  )
}

function Memory({ leaf, open, onPress, onAct, lines, onCut, oneByOne }: Shown & { leaf: Leaf }) {
  const { id, title, text, isStart, below } = leaf
  const isOpen = open.has(id)
  const say = (words: string) =>
    lines && isOpen ? <Cut text={words} lines={lines} onCut={onCut} /> : <span dir="auto">{words}</span>
  const name = isStart && isOpen ? say(text!) : <span dir="auto">{title}</span>
  const hasMore = text !== null || (below !== null && !below.loud)
  return (
    <li
      className="memory"
      data-id={id}
      data-open={isOpen || undefined}
      data-gone={leaf.gone || undefined}
      data-whole={(isStart && isOpen) || undefined}
    >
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
      {isOpen && text && !isStart && <p className="memory-text">{say(text)}</p>}
      {below && (isOpen || below.loud) && (
        <Small
          below={below}
          role={oneByOne && isOpen ? "status" : undefined}
          onAct={(act) => onAct?.(id, act)}
        />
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

type SmallProps = { below: Below; role?: "status"; onAct: (act: Act) => void }

function Small({ below: { text, place, acts = [], loud }, role, onAct }: SmallProps) {
  return (
    <div className="memory-below" role={role} data-loud={loud || undefined}>
      {text && <span dir="auto">{text}</span>}
      {place && <Place of={place} />}
      {acts.map((act) => (
        <button key={act.label} data-act={act.label} onClick={() => onAct(act)}>
          {act.label}
        </button>
      ))}
    </div>
  )
}

/** Where the lines have to go: beside the middle of the first line of each title. */
type Drawn = { unit: number; hub: Spot; tips: Spot[]; height: number }

const HUB = 7
const TIP = 21
/** Where neighbours stand, from the topic: around it, as on the map, and beside the sentence. They need so much room. */
const ASIDE = [
  { x: -13, y: 21 },
  { x: -3, y: 40 },
  { x: -12, y: 34 },
  { x: 8, y: 43 },
]
const ROOM = 34
/** None comes nearer to the dot of a memory. */
const CLEAR = 13

function useDrawn(box: RefObject<HTMLElement | null>) {
  const [drawn, setDrawn] = useState<Drawn | null>(null)
  const measure = () => {
    if (!box.current) return
    const { top, height } = box.current.getBoundingClientRect()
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
      height,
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

type DrawingProps = {
  branch: Branch
  at: Drawn
  pointed: Neighbour | null
  onPoint: (neighbour: Neighbour | null) => void
}

function Drawing({
  branch: { leaves, near },
  at: { unit, hub, tips, height },
  pointed,
  onPoint,
}: DrawingProps) {
  const glow = useId()
  const spots = ASIDE.map(({ x, y }) => ({ x: hub.x + x * unit, y: hub.y + y * unit })).filter((spot) =>
    tips.every((tip) => Math.hypot(tip.x - spot.x, tip.y - spot.y) > CLEAR * unit),
  )
  const twigs = height - tips.at(-1)!.y < ROOM * unit ? [] : near.slice(0, spots.length)
  const from = { transformOrigin: `${hub.x}px ${hub.y}px` }
  return (
    <svg className="branch-drawing" aria-hidden="true">
      <radialGradient id={glow}>
        <stop offset="0" stopColor="var(--ink)" stopOpacity="0.3" />
        <stop offset="1" stopColor="var(--ink)" stopOpacity="0" />
      </radialGradient>
      <linearGradient id={`${glow}in`}>
        <stop offset="0" stopColor="var(--line-ink)" stopOpacity="0" />
        <stop offset="1" stopColor="var(--line-ink)" />
      </linearGradient>
      <path className="twig-in" d={comingIn(hub, unit)} fill={`url(#${glow}in)`} />
      {twigs.map((one, i) => {
        const at = spots[i]
        return (
          <g key={one.id} className="near" data-pointed={one === pointed || undefined}>
            <path
              d={`M${hub.x} ${hub.y}Q${hub.x + (at.x - hub.x) * 0.2} ${(hub.y + at.y) / 2} ${at.x} ${at.y}`}
            />
            <circle cx={at.x} cy={at.y} r={1.9 * unit} />
            <circle
              className="near-room"
              cx={at.x}
              cy={at.y}
              r={7 * unit}
              onPointerEnter={() => onPoint(one)}
              onPointerLeave={() => onPoint(null)}
            />
          </g>
        )
      })}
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
