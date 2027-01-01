import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent } from "react"
import { useHost } from "../host/use-host"
import { Icon } from "../parts/icon"
import { IconButton } from "../parts/parts"
import { usePageColour, useTheme } from "../theme"
import type { Box } from "./camera"
import type { Look } from "./look"
import { FADED, MemoryMap } from "./map"
import type { Way } from "./picking"
import { followPointer } from "./pointer"
import { BODY, TITLE } from "./text"
import type { Node, Tree } from "./tree"
import { sayNode } from "./say"

type Props = {
  tree: Tree
  look: Look
  /** Something was pressed, or the empty map. */
  onPick: (node: Node | null) => void
  /** The person went away from what is open. */
  onLeave: () => void
  onHelp?: () => void
}

export function MapView({ tree, look, onPick, onLeave, onHelp }: Props) {
  const { card } = useHost()
  const box = useRef<HTMLDivElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [map, setMap] = useState<MemoryMap | null>(null)
  const [said, setSaid] = useState("")
  /** How many rows had no room, whether some of them are above, and where the map ends. */
  const [{ below, isAbove }, setMore] = useState({ below: 0, isAbove: false })
  const [free, setFree] = useState<Box | null>(null)
  const theme = useTheme()
  const colour = usePageColour()
  const help = useId()
  const latest = useRef({ onPick, onLeave })
  useLayoutEffect(() => {
    latest.current = { onPick, onLeave }
  })

  useLayoutEffect(() => {
    const made = new MemoryMap(canvas.current!, {
      pick: (node) => latest.current.onPick(node),
      leave: () => latest.current.onLeave(),
      more: (below, isAbove) => setMore({ below, isAbove }),
    })
    const calm = matchMedia("(prefers-reduced-motion: reduce)")
    const setStill = () => made.setStill(calm.matches)
    setStill()
    calm.addEventListener("change", setStill)
    const release = followPointer(canvas.current!, made)
    const resized = new ResizeObserver(([entry]) => {
      made.setFree(...freeOf(box.current!))
      made.resize(entry.contentRect.width, entry.contentRect.height, devicePixelRatio)
    })
    resized.observe(box.current!)
    const fonts = [`620 17px ${TITLE}`, `560 13px ${TITLE}`, `440 13px ${BODY}`]
    void Promise.all(fonts.map((font) => document.fonts.load(font))).then(() => made.setFontsReady())
    setMap(made)
    return () => {
      calm.removeEventListener("change", setStill)
      resized.disconnect()
      release()
      made.destroy()
    }
  }, [])

  useLayoutEffect(() => {
    if (!map) return
    map.setInk(theme, colour)
    map.show(tree)
    map.setLook(look)
  }, [map, theme, colour, tree, look])
  // What lies over the map is measured after every change of the page.
  useLayoutEffect(() => {
    const measure = () => {
      const [free, covered] = freeOf(box.current!)
      map?.setFree(free, covered)
      setFree((before) => (JSON.stringify(free) === JSON.stringify(before) ? before : free))
    }
    measure()
    // A panel can grow by itself, when the rest of what it says arrives.
    const grown = new ResizeObserver(measure)
    for (const one of box.current!.closest(".frame")!.querySelectorAll(COVERS)) grown.observe(one)
    return () => grown.disconnect()
  })

  /** Only who uses the keys sees where they are. */
  const enter = () => {
    if (!box.current!.matches(":focus-visible")) return
    const node = map?.start()
    if (node) setSaid(sayNode(node))
  }
  // After Enter or Escape the keys go on at what is open now.
  const { open, chosen } = look
  useLayoutEffect(() => {
    if (document.activeElement === box.current) enter()
  }, [open, chosen])
  const press = (event: KeyboardEvent) => {
    if (!map || event.metaKey || event.ctrlKey || event.altKey) return
    if (event.key.startsWith("Arrow")) {
      const node = map.step(event.key as Way)
      if (node) setSaid(sayNode(node))
    } else if ((event.key === "Enter" || event.key === " ") && map.standsAt) onPick(map.standsAt)
    else if (event.key === "+" || event.key === "=") map.zoom(1.35)
    else if (event.key === "-") map.zoom(1 / 1.35)
    else if (event.key === "0") map.fit()
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  return (
    <>
      <div
        className="map"
        ref={box}
        role="application"
        aria-label="Map of your memories"
        aria-describedby={help}
        tabIndex={0}
        onKeyDown={press}
        onFocus={enter}
        onBlur={() => {
          map?.leaveKeys()
          setSaid("")
        }}
      >
        <canvas ref={canvas} aria-hidden="true" />
      </div>
      <p id={help} className="unseen">
        Arrow keys move between topics, Enter opens one, Escape goes back. The list has the same in words.
      </p>
      <p className="unseen" role="status">
        {said}
      </p>
      {isAbove && free && (
        <div className="more-above" style={{ left: free.x, width: free.w, height: free.y + 14 }} />
      )}
      {below > 0 && free && (
        <div
          className="more-below"
          style={{ top: free.y + free.h - FADED, left: free.x, width: free.w, height: FADED }}
        >
          <button onClick={() => map?.showMore()}>
            {below} more below
            <Icon name="down" size={15} />
          </button>
        </div>
      )}
      <div className="map-tools" data-over>
        {!card && (
          <>
            <IconButton icon="plus" label="Closer" onClick={() => map?.zoom(1.5)} size={18} />
            <IconButton icon="minus" label="Farther" onClick={() => map?.zoom(1 / 1.5)} size={18} />
          </>
        )}
        <IconButton icon="whole" label="Show everything" onClick={() => map?.fit()} size={18} />
        {!card && onHelp && <IconButton icon="help" label="How to read the map" onClick={onHelp} size={18} />}
      </div>
    </>
  )
}

const COVERS = "[data-covers]"

/** The part of the map that nothing covers, and all that lies over it, which names stay clear of. */
function freeOf(map: HTMLElement): [Box, Box[]] {
  const outer = map.getBoundingClientRect()
  const boxOf = (element: Element): Box => {
    const { x, y, width: w, height: h } = element.getBoundingClientRect()
    // While a panel comes in it counts where it will stand.
    const [right = 0, down = 0] = (getComputedStyle(element).translate.match(/-?[\d.]+px/g) ?? []).map(
      Number.parseFloat,
    )
    const [left, top] = [x - right - outer.x, y - down - outer.y].map(Math.round)
    return { x: left, y: top, w, h }
  }
  const page = map.closest(".frame")!
  const boxes = (which: string) => [...page.querySelectorAll(which)].map(boxOf).filter(({ w, h }) => w && h)
  const top = page.querySelector(".bar")?.clientHeight ?? 0
  const free = { x: 0, y: top, w: outer.width, h: outer.height - top }
  for (const { x, y, w, h } of boxes(COVERS)) {
    if (w > outer.width * 0.65) {
      // Over the whole width: from above or from below.
      if (y + h / 2 < outer.height / 2) {
        free.h -= Math.max(0, y + h - free.y)
        free.y = Math.max(free.y, y + h)
      } else free.h = Math.min(free.h, y - free.y)
    } else if (x + w / 2 > outer.width / 2) free.w = Math.min(free.w, x - free.x)
    else {
      free.w -= Math.max(0, x + w - free.x)
      free.x = Math.max(free.x, x + w)
    }
  }
  return [free, boxes("[data-covers], [data-over]")]
}
