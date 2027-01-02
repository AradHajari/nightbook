import { Fragment, useState, type CSSProperties, type ReactNode } from "react"
import type { Group, Seen } from "../api/types"
import { Place } from "../branch/branch"
import { kindInk } from "../map/colours"
import type { Kind } from "../map/look"
import { topicId } from "../map/tree"
import { Icon } from "../parts/icon"
import { count, isOwnTitle, unmarked } from "../words"
import { aboutSaid, isApproved } from "./now"
import { goesWith, isMoved, lookOf, namesWith, type Names } from "./plan"
import { differing, type Piece } from "./words"

export const NAMES: Record<Kind, string> = {
  topic: "Rename",
  about: "Topics",
  merge: "Merge",
  reword: "Reword",
  move: "Move",
  split: "Split",
  forget: "Let go",
  add: "New",
}

type LineProps = {
  /** What a press on its dot on the map leads to. */
  n?: number
  kind: Kind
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

/** A sentence, with its words marked that are only in the old one or only in the new one. */
export const Said = ({ pieces }: { pieces: Piece[] }) =>
  pieces.map(([text, mark], i) => {
    if (!mark) return text
    return mark === "old" ? <del key={i}>{text}</del> : <ins key={i}>{text}</ins>
  })

/** A longer word can be parted from its mark. */
const WORD = 24

/** What a memory is called, and whether the person approved it. */
export function Title({ of: { title, state } }: { of: Some }) {
  const text = unmarked(title)
  if (state !== "approved") return <bdi>{text}</bdi>
  const last = text.lastIndexOf(" ") + 1
  return (
    <bdi>
      {text.slice(0, last)}
      <span className={text.length - last < WORD ? "last" : undefined}>
        {text.slice(last)}
        <span className="approved" title="You approved this" role="img" aria-label="approved">
          <Icon name="check" size={14} />
        </span>
      </span>
    </bdi>
  )
}

type Some = Pick<Seen, "title"> & Partial<Seen>

/** Several next to each other. */
export const Titles = ({ of, by = " + " }: { of: Some[]; by?: string }) =>
  of.map((one, i) => (
    <Fragment key={i}>
      {i > 0 && by}
      <Title of={one} />
    </Fragment>
  ))

type MemoryProps = {
  of: Omit<Seen, "id" | "state"> & Partial<Seen>
  /** The sentence, with the words that changed. */
  pieces?: Piece[]
  /** A long sentence is cut. */
  isCut?: boolean
  /** Said below it. */
  place?: string[] | null
}

/** One memory with its title and its sentence. */
export function Memory({ of, pieces, isCut, place }: MemoryProps) {
  const text = unmarked(of.text)
  const said = pieces ?? [[text, null] as Piece]
  const isMarked = said.some(([, mark]) => mark)
  return (
    <div className="memory-seen">
      <h2 dir="auto">
        <Title of={of} />
      </h2>
      {(isMarked || !isOwnTitle({ ...of, text })) && (
        <p dir="auto" data-cut={isCut || undefined}>
          <Said pieces={said} />
        </p>
      )}
      {place && <Place of={place} />}
    </div>
  )
}

/** `from`: `null` if it is said below, for each of them. */
const Ways = ({ from, to, isGoing = true }: { from: string[] | null; to: string[]; isGoing?: boolean }) => (
  <div className="from-to">
    {from && <Place of={from} />}
    {isGoing && <Icon name="arrow" size={14} />}
    <Place of={to} />
  </div>
)

/** How many memories change their place with their topic. */
export const along = (moved: number) =>
  moved === 1 ? "One memory goes with it" : `${moved.toLocaleString("en")} memories go with it`

/** An old sentence that is longer is cut, until somebody wants all of it. The new ones never are. */
const LONG = 260

const NAMED = namesWith([])

/** What one group does: what is there now, and what takes its place. `names`: what topics are called by then. */
export function What({ group, names = NAMED }: { group: Group; names?: Names }) {
  const { kind, before, after, from, to, count: moved = 0 } = group
  const [isWhole, setWhole] = useState(false)
  if (kind === "topic")
    return (
      <>
        <Ways from={from!} to={to!} />
        {moved > 0 && <small>{along(moved)}</small>}
        <Also of={group} />
      </>
    )
  const [next] = after
  const [inOld, inNext] = kind === "reword" ? differing(unmarked(before[0].text), unmarked(next.text)) : []
  const isLong = before.some(({ text }) => text.length > LONG)
  const isCut = isLong && !isWhole
  // What takes its place is said above, if it is one place.
  const isOnePlace = new Set(after.map(({ place }) => topicId(place))).size === 1
  const isElsewhere = ({ place }: Seen) => isOnePlace && topicId(names.placeOf(place)) !== topicId(next.place)
  const about = aboutSaid(group, names)
  return (
    <>
      <div className="sides" data-kind={kind}>
        {before.length > 0 && (
          <div className="old">
            {before.map((one) => (
              <Memory
                key={one.id}
                of={one}
                pieces={inOld}
                isCut={isCut}
                place={isElsewhere(one) ? one.place : null}
              />
            ))}
            {isLong && (
              <button className="link change-more" aria-expanded={isWhole} onClick={() => setWhole(!isWhole)}>
                {isWhole ? "Show less" : "Show all of it"}
              </button>
            )}
          </div>
        )}
        {before.length > 0 && next && <Icon name="arrow" size={16} />}
        {next && (
          <div className="next">
            {after.map((one, i) => (
              <Memory key={i} of={one} pieces={inNext} place={isOnePlace ? null : one.place} />
            ))}
          </div>
        )}
      </div>
      {about && <small>{about}</small>}
      <Also of={group} />
    </>
  )
}

/** So many that only change with something else are named. */
const FEW_ALSO = 3

/** What nobody would expect: an approved memory that goes with one that had taken its place, for example. */
function Also({ of: group }: { of: Group }) {
  const goes = goesWith(group)
  const others = group.also.filter((one) => !goes.includes(one))
  const [first] = goes
  return (
    <>
      {first && (
        <div className="goes-too" style={{ "--kind": kindInk("forget") } as CSSProperties}>
          <div className="change-top">
            <strong>{goes.length === 1 ? "Goes too" : "Go too"}</strong>
            {goes.length === 1 && <Place of={first.place} />}
          </div>
          <div className="sides" data-kind="forget">
            <div className="old">
              {goes.map((one) => (
                <Memory key={one.id} of={one} place={goes.length > 1 ? one.place : null} />
              ))}
            </div>
          </div>
        </div>
      )}
      {others.length > FEW_ALSO ? (
        <Fold said={`${count(others.length, "other", "others")} change with it`}>
          <ul className="also">
            {others.map((one) => (
              <li key={one.id}>
                <Title of={one} />
              </li>
            ))}
          </ul>
        </Fold>
      ) : (
        others.length > 0 && (
          <p className="quiet">
            <small>
              Changes with it: <Titles of={others} by=" · " />
            </small>
          </p>
        )
      )}
    </>
  )
}

type FoldProps = {
  said: ReactNode
  /** What is in it, for a press on the map that opens it. */
  groups?: Group[]
  children: ReactNode
}

/** One line that opens. */
export function Fold({ said, groups, children }: FoldProps) {
  const [isOpen, setOpen] = useState(false)
  return (
    <>
      <button
        className="fold"
        data-n={isOpen ? undefined : groups?.map(({ n }) => n).join(" ")}
        aria-expanded={isOpen}
        onClick={() => setOpen(!isOpen)}
      >
        <span className="fold-said">{said}</span>
        <Icon name="open" size={16} />
      </button>
      {isOpen && children}
    </>
  )
}

/** So many moves stand there one by one. More are one line that opens. */
const FEW = 2
/** So many of the topics they go to are named. */
const FEW_PLACES = 3

const ALL: Partial<Record<Kind, string>> = {
  move: "All moves",
  topic: "All new names",
  about: "All with other topics",
}
const BACK: Partial<Record<Kind, string>> = { move: "Moves back", topic: "Renamed back" }

type MovesProps = {
  groups: Group[]
  /** They go where they were before. */
  isBack?: boolean
  isOn?: (group: Group) => boolean
  controlOf?: (groups: Group[], label?: string) => ReactNode
  onNear: (groups: Group[] | null) => void
  names?: Names
}

/** What only goes to another place, has another name there, or is about something else too. Each of these is one line. */
export function Moves({ groups, ...shown }: MovesProps) {
  return (["move", "topic", "about"] as const).map((kind) => {
    const some = groups.filter((group) => lookOf(group) === kind)
    return some.length > 0 && <Alike key={kind} groups={some} kind={kind} {...shown} />
  })
}

function Alike({
  groups,
  kind,
  isBack,
  isOn = () => true,
  controlOf,
  onNear,
  names,
}: MovesProps & { kind: Kind }) {
  // The person is told by name what happens to a memory that they approved.
  const isNamed = groups.length <= FEW ? () => true : isApproved
  const [named, others] = [groups.filter(isNamed), groups.filter((one) => !isNamed(one))]
  const isFolded = others.length > FEW
  const rows = { isOn, controlOf: groups.length > 1 ? controlOf : undefined, names }
  return (
    <Line
      kind={kind}
      name={isBack ? BACK[kind] : undefined}
      isOff={!groups.some(isOn)}
      control={controlOf?.(groups, groups.length > 1 ? ALL[kind] : undefined)}
      onNear={(is) => onNear(is ? groups : null)}
    >
      <Rows groups={isFolded ? named : groups} {...rows} />
      {isFolded && (
        <Fold said={<Places of={others} isMore={named.length > 0} />} groups={others}>
          <Rows groups={others} {...rows} />
        </Fold>
      )}
    </Line>
  )
}

/** How many go where. */
function Places({ of, isMore }: { of: Group[]; isMore: boolean }) {
  const places = [...new Map(of.map(({ after: [{ place }] }) => [topicId(place), place])).values()]
  const memories = isMore ? `${of.length.toLocaleString("en")} more` : count(of.length, "memory", "memories")
  return (
    <>
      {memories} {isMoved(of[0]) ? "to" : "in"}
      {places.slice(0, FEW_PLACES).map((place) => (
        <Place key={topicId(place)} of={place} />
      ))}
      {places.length > FEW_PLACES && ` and ${places.length - FEW_PLACES} more`}
    </>
  )
}

/** Those that go to the same topic stand below it. */
function Rows({ groups, isOn, controlOf, names = NAMED }: Omit<MovesProps, "onNear" | "isBack">) {
  const goals = new Map<string, Group[]>()
  for (const group of groups) {
    const goal = topicId(group.after[0].place)
    goals.set(goal, [...(goals.get(goal) ?? []), group])
  }
  return [...goals].map(([goal, some]) => {
    const [{ before, after }] = some
    const isGoing = isMoved(some[0])
    const isOneWay = some.every((one) => topicId(one.before[0].place) === topicId(before[0].place))
    return (
      <div className="goal" key={goal}>
        <Ways from={isGoing && isOneWay ? before[0].place : null} to={after[0].place} isGoing={isGoing} />
        <ul className="inners">
          {some.map((group) => (
            <Inner key={group.n} n={group.n} isOff={!isOn!(group)} control={controlOf?.([group])}>
              <Moved {...{ group, names }} from={isOneWay ? null : group.before[0].place} />
            </Inner>
          ))}
        </ul>
      </div>
    )
  })
}

function Moved({ group, names, from }: { group: Group; names: Names; from: string[] | null }) {
  const [[old], [next]] = [group.before, group.after]
  const about = aboutSaid(group, names)
  return (
    <div className="memory-seen">
      <h2 dir="auto">
        <Title of={old} />
        {old.title !== next.title && (
          <>
            {" "}
            <Icon name="arrow" size={14} /> <Title of={next} />
          </>
        )}
      </h2>
      {from && (
        <small>
          from <Place of={from} />
        </small>
      )}
      {about && <small>{about}</small>}
      <Also of={group} />
    </div>
  )
}
