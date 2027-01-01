import { useState, type CSSProperties, type ReactNode } from "react"
import type { Group, Seen } from "../api/types"
import { Place } from "../branch/branch"
import { kindInk } from "../map/colours"
import { topicId } from "../map/tree"
import { Icon } from "../parts/icon"
import { count, isOwnTitle, unmarked } from "../words"
import { differing, type Piece } from "./words"

const NAMES: Record<Group["kind"], string> = {
  topic: "Rename",
  merge: "Merge",
  reword: "Reword",
  move: "Move",
  split: "Split",
  forget: "Let go",
  add: "New",
}

const isMoved = ({ before: [old], after: [next] }: Group) => topicId(old.place) !== topicId(next.place)

/** The word for what it does. One that only has another name does not move. */
export const wordFor = (group: Group) =>
  NAMES[group.kind === "move" && !isMoved(group) ? "topic" : group.kind]

type LineProps = {
  /** What a press on its dot on the map leads to. */
  n?: number
  kind: Group["kind"]
  /** The word for it, if that is not the one of its kind. */
  name?: string
  /** Where it is. */
  about?: ReactNode
  isOff?: boolean
  /** Turns it on and off. */
  control?: ReactNode
  /** Somebody looks at it, and the map shows it alone. */
  onNear?: (is: boolean) => void
  children: ReactNode
}

/** One thing that would happen: the word for it in its colour, and what it is about. */
export function Line({ n, kind, name = NAMES[kind], about, isOff, control, onNear, children }: LineProps) {
  return (
    <li
      className="change"
      style={{ "--kind": kindInk(kind) } as CSSProperties}
      data-n={n}
      data-off={isOff || undefined}
      onPointerEnter={(event) => event.pointerType === "mouse" && onNear?.(true)}
      onPointerLeave={() => onNear?.(false)}
    >
      <div className="change-top">
        <strong>{name}</strong>
        {about}
        {control}
      </div>
      <div className="change-body">{children}</div>
    </li>
  )
}

/** One of several below each other, in less room. */
export function Inner({ n, isOff, control, children }: Omit<LineProps, "kind" | "name" | "about">) {
  return (
    <li className="inner" data-n={n} data-off={isOff || undefined}>
      <div className="change-body">{children}</div>
      {control}
    </li>
  )
}

/** A sentence, with the words marked that the other one does not have. */
export function Said({ pieces, isOld }: { pieces: Piece[]; isOld?: boolean }) {
  const Mark = isOld ? "del" : "ins"
  return pieces.map(([text, isOther], i) => (isOther ? <Mark key={i}>{text}</Mark> : text))
}

type MemoryProps = {
  of: Omit<Seen, "id" | "state"> & Partial<Seen>
  /** The sentence, with the words that changed. */
  pieces?: Piece[]
  isOld?: boolean
  /** A long sentence is cut. */
  isCut?: boolean
  /** Said below it. */
  place?: string[] | null
}

/** One memory with its title and its sentence. */
export function Memory({ of, pieces, isOld, isCut, place }: MemoryProps) {
  const said = pieces ?? [[unmarked(of.text), false] as Piece]
  const isMarked = said.some(([, isOther]) => isOther)
  return (
    <div className="memory-seen">
      <h2 dir="auto">
        {unmarked(of.title)}
        {of.state === "approved" && (
          <span className="approved" title="You approved this" role="img" aria-label="approved">
            <Icon name="check" size={14} />
          </span>
        )}
      </h2>
      {(isMarked || !isOwnTitle(of)) && (
        <p dir="auto" data-cut={isCut || undefined}>
          <Said pieces={said} isOld={isOld} />
        </p>
      )}
      {place && <Place of={place} />}
    </div>
  )
}

const Ways = ({ from, to }: { from: string[]; to: string[] }) => (
  <div className="from-to">
    <Place of={from} />
    <Icon name="arrow" size={14} />
    <Place of={to} />
  </div>
)

/** A longer sentence is cut, until somebody wants all of it. */
const LONG = 260

type WhatProps = {
  group: Group
  /** Where something is when only the topics have their other names. */
  placeOf?: (place: string[]) => string[]
}

/** What one group does: what is there now, and what takes its place. */
export function What({ group, placeOf = (place) => place }: WhatProps) {
  const { kind, before, after, from, to, count: moved = 0 } = group
  const [isWhole, setWhole] = useState(false)
  if (kind === "topic")
    return (
      <>
        <Ways from={from!} to={to!} />
        {moved > 0 && (
          <small>
            {moved === 1 ? "One memory goes" : `${moved.toLocaleString("en")} memories go`} with it
          </small>
        )}
      </>
    )
  const [[old], [next]] = [before, after]
  if (kind === "move")
    return (
      <>
        <Memory of={{ ...old, text: old.title }} />
        {old.title !== next.title && <Memory of={{ ...next, text: next.title }} />}
        {isMoved(group) && <Ways from={old.place} to={next.place} />}
        {String(old.about) !== String(next.about) && (
          <small>{next.about.length ? `Also about ${next.about.join(", ")}` : "About no other topic"}</small>
        )}
      </>
    )
  const [inOld, inNext] = kind === "reword" ? differing(unmarked(old.text), unmarked(next.text)) : []
  const isLong = [...before, ...after].some(({ text }) => text.length > LONG)
  const isCut = isLong && !isWhole
  const isElsewhere = ({ place }: Seen) => next && topicId(placeOf(place)) !== topicId(next.place)
  return (
    <>
      <div className="sides" data-kind={kind}>
        {old && (
          <div className="old">
            {before.map((one) => (
              <Memory
                key={one.id}
                of={one}
                pieces={inOld}
                isOld
                isCut={isCut}
                place={isElsewhere(one) ? one.place : null}
              />
            ))}
          </div>
        )}
        {old && next && <Icon name="arrow" size={16} />}
        {next && (
          <div className="next">
            {after.map((one, i) => (
              <Memory key={i} of={one} pieces={inNext} isCut={isCut} />
            ))}
          </div>
        )}
      </div>
      {isLong && (
        <button className="link change-more" aria-expanded={isWhole} onClick={() => setWhole(!isWhole)}>
          {isWhole ? "Show less" : "Show all of it"}
        </button>
      )}
    </>
  )
}

/** So many moves stand there one by one. More are one line that opens. */
const FEW = 2
/** So many of the topics they go to are named. */
const NAMED = 3

type MovesProps = {
  groups: Group[]
  /** They go where they were before. */
  isBack?: boolean
  isOn?: (group: Group) => boolean
  controlOf?: (groups: Group[], label?: string) => ReactNode
  onNear: (groups: Group[] | null) => void
}

/** What only goes to another place, or has another name there. */
export function Moves({ groups, isBack, isOn = () => true, controlOf, onNear }: MovesProps) {
  const [isOpen, setOpen] = useState(false)
  const aboutOf = (group: Group) => {
    const name = isBack ? (isMoved(group) ? "Moves back" : "Renamed back") : wordFor(group)
    return { kind: "move", name } as const
  }
  if (groups.length <= FEW)
    return groups.map((group) => (
      <Line
        key={group.n}
        {...aboutOf(group)}
        n={group.n}
        isOff={!isOn(group)}
        control={controlOf?.([group])}
        onNear={(is) => onNear(is ? [group] : null)}
      >
        <What group={group} />
      </Line>
    ))
  const moved = groups.filter(isMoved)
  const places = [...new Map(moved.map(({ after: [{ place }] }) => [topicId(place), place])).values()]
  const renamed = groups.length - moved.length
  return (
    <Line
      {...aboutOf(moved[0] ?? groups[0])}
      isOff={!groups.some(isOn)}
      control={controlOf?.(groups, "All moves")}
      onNear={(is) => onNear(is ? groups : null)}
    >
      <button className="fold" aria-expanded={isOpen} onClick={() => setOpen(!isOpen)}>
        <span className="fold-said">
          {moved.length > 0 && `${count(moved.length, "memory", "memories")} to`}
          {places.slice(0, NAMED).map((place) => (
            <Place key={topicId(place)} of={place} />
          ))}
          {places.length > NAMED && ` and ${places.length - NAMED} more`}
          {renamed > 0 && <span>{count(renamed, "memory", "memories")} with another name</span>}
        </span>
        <Icon name="open" size={16} />
      </button>
      {isOpen && (
        <ul className="inners">
          {groups.map((group) => (
            <Inner key={group.n} n={group.n} isOff={!isOn(group)} control={controlOf?.([group])}>
              <What group={group} />
            </Inner>
          ))}
        </ul>
      )}
    </Line>
  )
}
