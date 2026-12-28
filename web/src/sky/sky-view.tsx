import { useEffect, useId, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react"
import type { Session } from "../api/types"
import { coversList } from "../details/covers"
import { IconButton } from "../parts/parts"
import { useSkyColour, useTheme } from "../theme"
import { NO_PROJECT } from "../words"
import type { Box } from "./boxes"
import { NAME_FONT } from "./paint"
import { followPointer } from "./pointer"
import { loadPlaces, savePlaces } from "./remember"
import { EMPTY, isLarge, talkOf, type Graph, type Mark } from "./graph"
import { place, type Places } from "./places"
import { Sky, type Look, type Pointed } from "./sky"

const NOT_COVERED = { left: 0, right: 0, top: 0, bottom: 0 }
/** From this part of the width on, a panel divides the map into above and below instead of left and right. */
const WIDE = 0.65
/** The edges of a card fade out, so nothing that matters lies there. */
const FADING = { left: 10, right: 10, top: 10, bottom: 10 }
/** In a chat the sentence stands above the map, and the button of the chat that leads to its end lies over the map. */
const IN_CHAT = { left: 10, right: 10, top: 0, bottom: 56 }

type Props = {
  /** Without it there is only the sky: behind the first steps and before the map is known. */
  graph: Graph | null
  /** The conversations of the open project. */
  talks: Session[]
  look: Look
  /** Sessions are still being read for the first time. */
  filling: boolean
  /** Buttons for it are shown. */
  canZoom: boolean
  onPick: (mark: Mark | null) => void
  /** Says elsewhere what is pointed at. Without it that is written on the map. */
  onPoint?: (mark: Mark | null) => void
}

export function SkyView({ graph, talks, look, filling, canZoom, onPick, onPoint }: Props) {
  const bare = graph === null
  const box = useRef<HTMLElement>(null)
  const canvas = useRef<HTMLCanvasElement>(null)
  const [sky, setSky] = useState<Sky | null>(null)
  const [canDraw, setCanDraw] = useState(true)
  const [pointed, setPointed] = useState<Pointed | null>(null)
  const [said, setSaid] = useState("")
  const theme = useTheme()
  const colour = useSkyColour()
  const keys = useId()

  // The panels lie over the map, so what they cover is measured after every change of the page.
  const measure = (over: Sky) => {
    over.setControls(controlsOver(box.current!))
    over.setCovered(bare ? NOT_COVERED : coveredBy(box.current!, onPoint && IN_CHAT))
  }
  const point = (at: Pointed | null) => (onPoint ? onPoint(at?.mark ?? null) : setPointed(at))
  const moved = (places: Places) => graph && savePlaces(graph, places)
  const latest = useRef({ onPick, measure, point, moved })
  useLayoutEffect(() => {
    latest.current = { onPick, measure, point, moved }
  })

  useLayoutEffect(() => {
    if (!canvas.current!.getContext("2d")) return setCanDraw(false)
    const made = new Sky(
      canvas.current!,
      {
        pick: (mark) => latest.current.onPick(mark),
        point: (at) => latest.current.point(at),
        moved: (places) => latest.current.moved(places),
      },
      !onPoint,
    )
    const calm = matchMedia("(prefers-reduced-motion: reduce)")
    const setStill = () => made.setStill(calm.matches)
    setStill()
    calm.addEventListener("change", setStill)
    const release = followPointer(canvas.current!, made)
    const resized = new ResizeObserver(([entry]) => {
      latest.current.measure(made)
      made.resize(entry.contentRect.width, entry.contentRect.height, devicePixelRatio)
    })
    resized.observe(box.current!)
    void Promise.all([450, 560].map((weight) => document.fonts.load(`${weight} 13px ${NAME_FONT}`))).then(
      () => made.setFontsReady(),
    )
    setSky(made)
    return () => {
      calm.removeEventListener("change", setStill)
      resized.disconnect()
      release()
      made.destroy()
    }
  }, [])

  const places = useMemo(() => (graph ? place(graph, loadPlaces(graph)) : {}), [graph])
  useLayoutEffect(() => {
    if (graph) savePlaces(graph, places)
  }, [graph, places])

  useLayoutEffect(() => {
    sky?.setTheme(theme, colour)
  }, [sky, theme, colour])
  useLayoutEffect(() => {
    if (sky) measure(sky)
  })
  useLayoutEffect(() => {
    sky?.show(graph ?? EMPTY, places, talks.map(talkOf), filling)
  }, [sky, graph, places, talks])
  useLayoutEffect(() => {
    sky?.setLook(look)
  }, [sky, look])
  const isReady = !bare && graph.large.length > 0
  useEffect(() => {
    if (isReady && look.selected) sky?.reveal(look.selected)
  }, [sky, look.selected, isReady])

  // Firefox takes a map that was clicked for one of the mouse, also when the keys are used after that.
  const byKeys = useRef(false)
  const leave = () => {
    byKeys.current = false
    sky?.point(null)
    setSaid("")
  }
  /** Whoever comes with the keyboard sees at once at which star they are. */
  const enter = (at: string | null) => {
    const isSeen = byKeys.current || box.current!.querySelector(".sky-map:focus-visible")
    const mark = isSeen && sky?.start(at)
    if (mark) setSaid(speak(mark))
  }
  // The arrow keys go on at the star that was opened or left.
  const { open } = look
  const last = useRef(open)
  useEffect(() => {
    if (last.current !== open) enter(open ?? last.current)
    last.current = open
  }, [open])
  const press = (event: KeyboardEvent) => {
    byKeys.current = true
    if (!sky || event.metaKey || event.ctrlKey || event.altKey) return
    const steps: Record<string, [number, number]> = {
      ArrowLeft: [-1, 0],
      ArrowRight: [1, 0],
      ArrowUp: [0, -1],
      ArrowDown: [0, 1],
    }
    if (steps[event.key]) {
      const mark = sky.step(...steps[event.key])
      if (mark) setSaid(speak(mark))
    } else if ((event.key === "Enter" || event.key === " ") && sky.pointedMark) onPick(sky.pointedMark)
    else if (event.key === "+" || event.key === "=") sky.zoom(1.35)
    else if (event.key === "-") sky.zoom(1 / 1.35)
    else if (event.key === "0") sky.fit()
    else return
    event.preventDefault()
    event.stopPropagation()
  }

  const isGathered = open !== null
  return (
    <main className="sky" ref={box} data-bare={bare || undefined}>
      <div
        className="sky-map"
        role="application"
        aria-label="Map of your projects and notes"
        aria-describedby={keys}
        tabIndex={isReady ? 0 : -1}
        onKeyDown={press}
        onPointerDown={() => (byKeys.current = false)}
        onFocus={() => enter(look.selected)}
        onBlur={leave}
      >
        <canvas ref={canvas} aria-hidden="true" />
      </div>
      <p id={keys} className="unseen">
        Arrow keys move between stars, Enter opens one, plus and minus zoom, zero shows everything.
      </p>
      <p className="unseen" role="status">
        {said}
      </p>
      {!canDraw && <p className="sky-missing">This browser cannot draw the map. The list has everything.</p>}
      {pointed && !isLarge(pointed.mark) && (pointed.caption || !pointed.isSaid) && <Hint {...pointed} />}
      {isReady && canZoom && !isGathered && (
        <div className="sky-tools" data-control>
          <IconButton icon="plus" label="Closer" onClick={() => sky?.zoom(1.5)} size={18} />
          <IconButton icon="minus" label="Farther" onClick={() => sky?.zoom(1 / 1.5)} size={18} />
          <IconButton icon="whole" label="Show everything" onClick={() => sky?.fit()} size={18} />
        </div>
      )}
    </main>
  )
}

/** The whole sentence of what is pointed at: beside its star, or below the names that stand around an open one. */
function Hint({ mark, x, y, r, name, caption }: Pointed) {
  const box = useRef<HTMLParagraphElement>(null)
  useLayoutEffect(() => {
    if (caption) return
    const { offsetWidth: w, offsetHeight: h, parentElement } = box.current!
    const covered = coveredBy(parentElement!)
    const right = parentElement!.clientWidth - covered.right
    const left = Math.max(covered.left + 12, Math.min(right - w - 12, x - w / 2))
    // Clear of the star with its ring, and of the name that is there already.
    const below = Math.max(y + r + 22, name ? name.y + name.h + 8 : 0)
    const above = Math.min(y - r - 22, name ? name.y - 8 : Infinity) - h
    const top = below + h > parentElement!.clientHeight - covered.bottom - 12 ? above : below
    box.current!.style.translate = `${left}px ${top}px`
  })
  const place = caption && {
    translate: `${caption.x}px ${caption.y}px`,
    width: caption.w,
    height: caption.h,
  }
  return (
    <p className={caption ? "hint caption" : "hint"} ref={box} style={place ?? undefined} aria-hidden="true">
      <span dir="auto">{mark.hint}</span>
    </p>
  )
}

function speak(mark: Mark) {
  if (mark.kind === "project" && mark.id !== NO_PROJECT) return `Project ${mark.name}. ${mark.hint}`
  if (mark.kind === "project" || mark.kind === "subject") return `${mark.name}. ${mark.hint}`
  if (mark.kind === "session") return `Conversation. ${mark.hint}`
  return `Note${mark.needs ? " that needs you" : ""}. ${mark.hint}`
}

/** Where something lies on the map. */
function boxOn(sky: HTMLElement, element: HTMLElement): Box {
  const [map, { x, y, width, height }] = [sky.getBoundingClientRect(), element.getBoundingClientRect()]
  return { x: x - map.x, y: y - map.y, w: width, h: height }
}

function boxesOver(sky: HTMLElement, which: string) {
  return [...sky.parentElement!.querySelectorAll<HTMLElement>(which)].map((element) => boxOn(sky, element))
}

/** The buttons and the field over the map, which names stay clear of. */
const controlsOver = (sky: HTMLElement) => boxesOver(sky, "[data-control]")

/** How much of each side of the map lies under a panel, or under a control that takes the whole width. */
function coveredBy(sky: HTMLElement, rim = sky.closest("[data-card]") ? FADING : NOT_COVERED) {
  const { offsetWidth: width, offsetHeight: height } = sky
  const covered = { ...rim }
  const cover = (side: keyof typeof covered, size: number) => (covered[side] = Math.max(covered[side], size))
  const isWide = ({ w }: Box) => w > width * WIDE
  const panels = boxesOver(sky, coversList() ? ".details" : "[data-panel]")
  for (const box of [...panels, ...controlsOver(sky).filter(isWide)]) {
    if (!box.w || box.y >= height || box.y + box.h <= 0) continue
    if (isWide(box)) {
      if (box.y + box.h / 2 < height / 2) cover("top", box.y + box.h)
      else cover("bottom", height - box.y)
    } else if (box.x + box.w / 2 < width / 2) cover("left", box.x + box.w)
    else cover("right", width - box.x)
  }
  return covered
}
