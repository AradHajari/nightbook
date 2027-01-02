import { useEffect, useMemo, useRef, useState, type ReactNode } from "react"
import { flushSync } from "react-dom"
import type { Problem } from "../api/client"
import type { Group } from "../api/types"
import { pressButton, useKeys } from "../keys"
import { kindInk } from "../map/colours"
import { AT_REST, type Look } from "../map/look"
import { MapView } from "../map/map-view"
import { useFocusStays } from "../parts/focus-stays"
import { Failed, IconButton, Loading } from "../parts/parts"
import { reveal } from "../parts/scroll"
import { sumOf, type Now } from "./now"
import { marksOf, type Side } from "./plan"

/** A map, what it is called, and how many memories it has. */
export type Named = Side & { name: string; count: number }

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
  const changes = useMemo(() => (near ? marksOf(near)[at] : all), [near, all, at])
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
              {maps.map(({ name, count }, i) => (
                <label key={name}>
                  <input type="radio" name="side" checked={at === i} onChange={() => setSide(i)} />
                  <span>
                    {name} <b>{count.toLocaleString("en")}</b>
                  </span>
                </label>
              ))}
            </fieldset>
          </div>
        )}
        <MapView tree={tree} look={look} onPick={(node) => node && pick(node.id)} onLeave={() => {}} />
      </section>
      {/* It scrolls with the keys too, also where there is nothing to press in it. */}
      <ul className="compare-list" tabIndex={0} aria-label="What changes">
        {children}
      </ul>
      <footer className="compare-foot">{foot}</footer>
    </main>
  )
}

/** In one line: "22 memories become 19", and what makes that. */
export const Sum = ({ of }: { of: Now }) => (
  <p className="sum">
    {sumOf(of).map(({ kind, text }, i) => (
      <span key={i} style={{ color: kind ? kindInk(kind) : undefined }}>
        {text}
      </span>
    ))}
  </p>
)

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
