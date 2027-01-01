import type { CSSProperties, ReactNode } from "react"
import type { Group, Plan } from "../api/types"
import { Place } from "../branch/branch"
import { kindInk } from "../map/colours"
import { topicId } from "../map/tree"
import { Icon } from "../parts/icon"
import { unmarked } from "../words"
import { NAMES, Said } from "./change"
import { inOrder, lookOf } from "./plan"
import { differing } from "./words"

/** So many changes say what a plan is about. */
const FEW = 3

/** The changes of a plan that matter most, each in a line or two. */
export function Short({ of }: { of: Plan }) {
  const { first, moves } = inOrder(of.groups)
  const all = [...first, ...moves]
  // One of each kind says more than three of the same.
  const kinds = all.filter((one, i) => all.findIndex(({ kind }) => kind === one.kind) === i)
  const most = [...new Set([...kinds, ...all])].slice(0, FEW)
  // One more line would only say that there is one more.
  const shown = all.length === FEW + 1 ? all : all.filter((one) => most.includes(one))
  return (
    <>
      <ul className="shorts">
        {shown.map((group) => (
          <li key={group.n} style={{ "--kind": kindInk(lookOf(group)) } as CSSProperties}>
            <strong>{NAMES[lookOf(group)]}</strong>
            <span dir="auto">
              <Change {...group} />
            </span>
          </li>
        ))}
      </ul>
      {all.length > shown.length && <p className="shorts-more">and {all.length - shown.length} more</p>}
    </>
  )
}

const titles = (some: { title: string }[]) => some.map(({ title }) => unmarked(title)).join(" + ")

function Change({ kind, before, after, from, to }: Group) {
  if (kind === "topic") return <Becomes old={<Place of={from!} />} next={<Place of={to!} />} />
  if (kind === "add") return titles(after)
  if (kind === "forget") return <s>{titles(before)}</s>
  const [[old], [next]] = [before, after]
  if (titles(before) !== titles(after)) return <Becomes old={titles(before)} next={titles(after)} />
  if (topicId(old.place) !== topicId(next.place))
    return <Becomes old={titles(before)} next={<Place of={next.place} />} />
  return <Said pieces={differing(unmarked(old.text), unmarked(next.text))[1]} />
}

const Becomes = ({ old, next }: { old: ReactNode; next: ReactNode }) => (
  <>
    <span className="quiet">{old}</span> <Icon name="arrow" size={13} /> {next}
  </>
)
