import type { CSSProperties, ReactNode } from "react"
import type { Group } from "../api/types"
import { Place } from "../branch/branch"
import { kindInk } from "../map/colours"
import { topicId } from "../map/tree"
import { Icon } from "../parts/icon"
import { unmarked } from "../words"
import { along, NAMES, Said, Titles } from "./change"
import { aboutSaid, inOrder, sentenceOf, type Now } from "./now"
import { goesWith, isMoved, lookOf, namesWith, type Names } from "./plan"

/** So many changes say what a plan is about. */
const FEW = 3

/** What a plan does, in the little room of a card: all of it, or else the changes that matter most. */
export function Short({ of: { chosen, isSmall } }: { of: Now }) {
  const { first, moves } = inOrder(chosen)
  const all = [...first, ...moves]
  // One of each kind says more than three of the same.
  const kinds = all.filter((one, i) => all.findIndex(({ kind }) => kind === one.kind) === i)
  const most = [...new Set([...kinds, ...all])].slice(0, FEW)
  // One more line would only say that there is one more.
  const isAll = isSmall || all.length === FEW + 1
  const shown = isAll ? all : all.filter((one) => most.includes(one))
  const names = namesWith(chosen)
  return (
    <>
      <ul className="shorts" data-whole={isSmall || undefined}>
        {shown.map((group) => (
          <li key={group.n} style={{ "--kind": kindInk(lookOf(group)) } as CSSProperties}>
            <strong>{NAMES[lookOf(group)]}</strong>
            <div dir="auto">{isSmall ? <Whole {...{ group, names }} /> : <Head {...{ group, names }} />}</div>
          </li>
        ))}
      </ul>
      {all.length > shown.length && <p className="shorts-more">and {all.length - shown.length} more</p>}
    </>
  )
}

type Props = { group: Group; names: Names }

/** In one line: which memory it is, and what becomes of it. */
function Head({ group, names }: Props) {
  const { kind, before, after, from, to } = group
  if (kind === "topic") return <Becomes old={<Place of={from!} />} next={<Place of={to!} />} />
  const old = <Titles of={before} />
  if (kind === "add") return <Titles of={after} />
  if (kind === "forget") return <s>{old}</s>
  const isRenamed = before.length + after.length > 2 || before[0].title !== after[0].title
  if (isRenamed) return <Becomes old={old} next={<Titles of={after} />} />
  if (kind === "move" && isMoved(group)) return <Becomes old={old} next={<Place of={after[0].place} />} />
  const about = aboutSaid(group, names)
  return (
    <>
      {old} {about && <span className="quiet">{about}</span>}
    </>
  )
}

/** All of it, so that a yes is a yes to what stands there. */
function Whole({ group, names }: Props) {
  const { kind, before, after, from, count = 0 } = group
  const goes = goesWith(group)
  const others = group.also.filter((one) => !goes.includes(one))
  const isSplit = after.length > 1
  const isCalledTheSame = before.length === 1 && after.length === 1 && before[0].title === after[0].title
  const about = aboutSaid(group, names)
  // Where something only goes along with its topic, nothing is said of it.
  const isElsewhere = ({ place }: Group["after"][0]) =>
    !before.length || before.some((one) => topicId(names.placeOf(one.place)) !== topicId(place))
  return (
    <>
      <p className="name">
        {isSplit || isCalledTheSame ? <Titles of={before} /> : <Head {...{ group, names }} />}
      </p>
      {from && count > 0 && <p className="quiet">{along(count)}</p>}
      {kind === "forget" && <Place of={before[0].place} />}
      {after.map((one, i) => {
        const said = sentenceOf(group, i)
        return (
          <div key={i}>
            {isSplit && (
              <p className="name">
                <Icon name="arrow" size={13} /> {unmarked(one.title)}
              </p>
            )}
            {said?.old && <p className="quiet">{said.old}</p>}
            {said && (
              <p>
                <Said pieces={said.pieces} />
              </p>
            )}
            {kind === "move" && isMoved(group) ? (
              <Becomes old={<Place of={before[0].place} />} next={<Place of={one.place} />} />
            ) : (
              isElsewhere(one) && <Place of={one.place} />
            )}
          </div>
        )
      })}
      {about && <p className="quiet">{about}</p>}
      {goes.length > 0 && (
        <p>
          <span className="goes">{goes.length === 1 ? "Goes too" : "Go too"}:</span>{" "}
          <s>
            <Titles of={goes} by=" · " />
          </s>
        </p>
      )}
      {others.length > 0 && (
        <p className="quiet">
          Changes with it: <Titles of={others} by=" · " />
        </p>
      )}
    </>
  )
}

const Becomes = ({ old, next }: { old: ReactNode; next: ReactNode }) => (
  <>
    <span className="quiet">{old}</span> <Icon name="arrow" size={13} /> {next}
  </>
)
