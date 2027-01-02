import { useEffect, useMemo, useRef, useState, type ReactNode } from "react"
import { flushSync } from "react-dom"
import type { Problem } from "../api/client"
import type { Group } from "../api/types"
import { pressButton, useKeys } from "../keys"
import { AT_REST, type Look } from "../map/look"
import { MapView } from "../map/map-view"
import { useFocusStays } from "../parts/focus-stays"
import { Failed, IconButton, Loading } from "../parts/parts"
import { reveal } from "../parts/scroll"
import { marksOf, type Side } from "./plan"

/** A map, and what it is called. */
export type Named = Side & { name: string }

type Props = {
  title: string
  /** The map as it is and as it would be, or only as it is where nothing would change. */
  maps: [Named] | [Named, Named]
  /** What the list is about. */
  groups: Group[]
  /** Only these are marked on the map, while somebody looks at one line. */
  near: Group[] | null
  /** Under the title. */
  lead: ReactNode
  /** What can be done. */
  foot: ReactNode
  onClose: () => void
  children: ReactNode
}

/** A title that says so much is written smaller. */
const LONG = 70

/** The map as it is and as it would be, and beside it what makes the difference. */
export function Compare({ title, maps, groups, near, lead, foot, onClose, children }: Props) {
  const page = useRef<HTMLElement>(null)
  const heading = useRef<HTMLHeadingElement>(null)
  const [side, setSide] = useState(1)
  const at = Math.min(side, maps.length - 1)
  const { tree, changes: all } = maps[at]
  const changes = useMemo(() => {
    const lit = near && marksOf(near)[at]
    // What was undone, or is only on the other map, marks nothing here.
    return lit?.size ? lit : all
  }, [near, all, at])
  const look = useMemo((): Look => ({ ...AT_REST, changes }), [changes])
  useFocusStays(page)
  useKeys(true, ({ key, isCommand }) => {
    if (key === "Escape") onClose()
    else return (!isCommand || key === "z") && pressButton(".compare", key)
    return true
  })
  useEffect(() => heading.current?.focus({ preventScroll: true }), [])

  /** Pressed on the map it is shown in the list. */
  const pick = (id: string) => {
    const group = groups.find((one) => marksOf([one])[at].has(id))
    const find = () => page.current!.querySelector<HTMLElement>(`[data-n~="${group?.n}"]`)
    const fold = find()
    if (fold?.ariaExpanded === "false") flushSync(() => fold.click())
    const line = find()
    const box = line?.closest(".compare-list")
    if (!line || !box) return
    // On a phone the whole page moves, not only the list.
    reveal(box.scrollHeight > box.clientHeight ? box : page.current!, line)
    if (matchMedia("(prefers-reduced-motion: reduce)").matches) return
    line.animate({ backgroundColor: ["var(--raised)", "transparent"] }, 1200)
  }
  return (
    <main className="compare" ref={page} tabIndex={-1}>
      <header className="compare-head">
        <h1 ref={heading} tabIndex={-1} dir="auto" data-long={title.length > LONG || undefined}>
          {title}
        </h1>
        <IconButton icon="close" label="Close" onClick={onClose} />
        {lead}
      </header>
      <section
        className="frame compare-map"
        aria-label={maps.length > 1 ? `The map, ${maps.map(({ name }) => name).join(" and ")}` : "The map"}
      >
        {maps.length > 1 && (
          <div className="bar">
            <fieldset className="looks" data-over>
              <legend className="unseen">Map</legend>
              {maps.map(({ name }, i) => (
                <label key={name}>
                  <input type="radio" name="side" checked={at === i} onChange={() => setSide(i)} />
                  <span>{name}</span>
                </label>
              ))}
            </fieldset>
          </div>
        )}
        <MapView tree={tree} look={look} onPick={(node) => node && pick(node.id)} onLeave={() => {}} />
      </section>
      {/* It scrolls with the keys too, also where there is nothing to press in it. */}
      <section className="compare-list" tabIndex={0} aria-label="What changed">
        {children}
      </section>
      {foot && <footer className="compare-foot">{foot}</footer>}
    </main>
  )
}

type NotYetProps = { problem: Problem | null; again: () => void; onClose: () => void }

/** As long as there is nothing to compare, or if there never will be. */
export function NotYet({ problem, again, onClose }: NotYetProps) {
  useKeys(true, ({ key }) => key === "Escape" && (onClose(), true))
  return (
    <main className="page">
      <div className="page-body">
        {problem ? <Failed problem={problem} again={problem.gone ? undefined : again} /> : <Loading />}
        {problem && (
          <button className="button" onClick={onClose}>
            Back
          </button>
        )}
      </div>
    </main>
  )
}
