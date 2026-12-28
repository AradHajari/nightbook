import { grow, overlap, type Box } from "./boxes"
import * as cam from "./camera"
import type { Camera } from "./camera"
import { step, type Body, type Pull } from "./forces"
import { gather, GAP as ROW_GAP, roomFor, rowsOf, type Spot } from "./gather"
import { rowHeight } from "../parts/row-height"
import { EMPTY, isLarge, type Graph, type Mark } from "./graph"
import { night, paper } from "./ink"
import { hasLine, leader, placeLabels, type Kind, type Place, type Thread, type Wish } from "./labels"
import { balance, isLikeAnother } from "./names"
import * as draw from "./paint"
import type { Dot } from "./paint"
import { bodiesOf, CORE, placesOf, type Places } from "./places"

const GROW = 280
const DIM = 180
const MOVE = 280
const NAME = 140
/** Above and below everything there is room for a name, and more at the sides. */
const MARGIN = { x: 80, y: 34 }
/** A small star needs so many square pixels. Closer there are more of them. */
const SMALL_ROOM = 10_000
const LEAST_SMALL = 16
/** On a map that is no wider the names are written smaller. */
const NARROW = 520
/** On a phone notes have no names, except for what is found or waits. */
const PHONE = 700
const MOST_NAMES = 110
/** From a name to every edge. */
const RIM = 13
/** A line stops so far before a name, so that it runs through no word. */
const GAP = { x: 5, y: 1 }
/** In each picture of a movement only one of so many groups of names without a place looks for one. */
const GROUPS = { calm: 8, others: 4 }
/** A large star needs so many square pixels, with its name and some of its notes. */
const LARGE_ROOM = 15_000
/** A name of a note that waits needs so many, with the large stars between them. */
const NAMED_ROOM = 16_000
const LEAST_LARGE = 6
/** The room for a whole sentence below the names around an open star, on maps that are high enough. */
const CAPTION = { w: 620, h: 88, from: 420 }
/** From here on a part of the window is higher than it is wide. */
const UPRIGHT = 1.3
const WARM = 0.55
const COLD = 0.02
const BEAT = 1000 / 60
/** Ways around its star that a note tries when another star is within `BESIDE` pixels, the shortest first. */
const TURNS = Array.from({ length: 19 }, (_, i) => ((i % 2 ? 1 : -1) * Math.ceil(i / 2) * Math.PI) / 9)
const BESIDE = 40
/** Closer than this the rings of two notes would touch. */
const RINGS = 30
const EDGE = 16
/** So far the chart goes on behind the outermost large star, for its notes. */
const AROUND = 120
/** Half the width of a star that waits, with its ring. */
const CUT = 12
/** So wide is the edge of the list where it fades into the sky. */
const FADE = 28
const APART = 14
const REACH = { mouse: 14, touch: 22 }
/** How wide a name is and how many lines it has, and how it is written where there is no room for that. */
const FORMS = {
  large: [{ widest: 180, lines: 2 }],
  small: [
    { widest: 168, lines: 2 },
    { widest: 122, lines: 2 },
    { widest: 122, lines: 1 },
  ],
}

/** A mark with everything about how it looks now. */
type Star = {
  mark: Mark
  body: Body
  /** Its place among the large or among the small ones, by importance. */
  rank: number
  stays: boolean
  grown: number
  /** 1 is a large star, and 0 one that waits until there is room for its name. */
  big: number
  alpha: number
  /** From 0 to 1, how much of its name is there. Without one it does not glow and stays in the background. */
  named: number
  /** How far it went around its star to be clear of others, and how far it goes. */
  turn: number
  turned: number
  /** Where it was when something was opened or closed. */
  from: { x: number; y: number } | null
}
type Name = Place & { id: string; dx: number; dy: number; w: number; h: number; lines: string[] }
type Written = { lines: string[]; w: number; h: number }
/** `waits`: one that leaves is still in its place. */
type Shown = { name: Name; alpha: number; stays: boolean; waits: boolean }

export type Look = {
  selected: string | null
  /** The marks that are meant. The others step back. */
  lit: ReadonlySet<string> | null
  /** These get their names before others, while everything stays as bright as it is. */
  first?: ReadonlySet<string>
  /** The order of what hangs on the open star. */
  order?: string[]
  /** The large star whose notes stand around it. */
  open: string | null
}

export type Pointed = {
  mark: Mark
  x: number
  y: number
  r: number
  /** Its name on the map says everything already. */
  isSaid: boolean
  /** Where its name stands on the map, as far as it has one. */
  name: Box | null
  /** Where its whole sentence is written while it stands in a row of names. */
  caption: Box | null
}

type Told = {
  point: (at: Pointed | null) => void
  pick: (mark: Mark | null) => void
  /** Stars were dragged, and everything has come to rest. */
  moved: (places: Places) => void
}

/**
 * Draws the map. It lives outside React: a frame is only drawn when something changed, and the camera moves only when
 * the person asks, or to keep everything in view until they have moved it themselves.
 */
export class Sky {
  private readonly canvas: HTMLCanvasElement
  private readonly paint: CanvasRenderingContext2D
  private readonly told: Told
  /** Sentences are written on the map itself. */
  private readonly hasCaption: boolean
  private ink = night
  private dust: HTMLCanvasElement | null = null
  private halo: HTMLCanvasElement
  private still = false

  private graph = EMPTY
  private talks: Mark[] = []
  private stars = new Map<string, Star>()
  private pulls: Pull[] = []
  private look: Look = { selected: null, lit: null, open: null }
  /** The best of what is found or was touched. They get their names before others. */
  private best: ReadonlySet<string> = new Set()
  private pointed: string | null = null
  /** What there is room for. The rest comes when the map is closer. */
  private shown: ReadonlySet<string> = new Set()
  /** What is pointed at and what it hangs together with. */
  private near: ReadonlySet<string> | null = null

  private width = 0
  private height = 0
  private density = 1
  private covered = { left: 0, right: 0, top: 0, bottom: 0 }
  private controls: Box[] = []
  private camera: Camera = { x: 0, y: 0, scale: 1, tall: 1, apart: 0 }
  /** How near the camera is when everything is in view. */
  private whole = 1
  private flight: { from: Camera; to: Camera; part: number } | null = null
  private moved = false
  /** The map is wider than it is high. In a high window it stands on its side. */
  private isUpright = false

  /** Where everything stands around the open star, and how far it is on the way there. */
  private spots = new Map<string, Spot>()
  /** Where there is no room for all, the first one that has a row, and how many come after the last one. */
  private firstRow = 0
  private more = 0
  private change = 1

  private held: Star | null = null
  private heat = 0
  private beat = 0

  private frame = 0
  /** The camera of the last frame. */
  private last = this.camera
  private before = 0
  private wrapped = new Map<string, { lines: string[]; w: number }>()
  /** By star and side, because a name that changes its side fades there and comes here. */
  private names = new Map<string, Shown>()
  private missed = new Map<string, number>()
  /** The names of the last time that the map came to rest. Pointing at a star does not move the others. */
  private rest: { where: number; places: Map<string, Place> } | null = null
  private pictures = 0
  /** Where the names stand, as long as nothing moves. */
  private placed: Name[] | null = null

  constructor(canvas: HTMLCanvasElement, told: Told, hasCaption: boolean) {
    this.canvas = canvas
    this.hasCaption = hasCaption
    this.paint = canvas.getContext("2d")!
    this.told = told
    this.halo = draw.makeHalo(this.ink)
  }

  // What to show

  /** `sky` is the colour the map lies on. */
  setTheme(theme: "dark" | "light", sky: string) {
    this.ink = { ...(theme === "dark" ? night : paper), sky }
    this.halo = draw.makeHalo(this.ink)
    this.dust = null
    this.draw()
  }

  setStill(still: boolean) {
    this.still = still
  }

  /** Names are measured in the real typeface, so they are measured again when it has loaded. */
  setFontsReady() {
    this.wrapped.clear()
    this.draw()
  }

  /** Shows other marks. `talks` are the conversations of the open project. */
  show(graph: Graph, places: Places, talks: Mark[], filling: boolean) {
    const isFirst = this.stars.size === 0
    const { selected } = this.look
    const comes = selected !== null && !this.stars.has(selected)
    this.graph = graph
    this.talks = talks
    const { bodies, pulls } = bodiesOf(graph, places)
    for (const star of this.stars.values()) star.stays = false
    const arrivals = new Set<string>()
    const put = (mark: Mark, rank: number, body: Body) => {
      const star = this.stars.get(mark.id)
      if (star) Object.assign(star, { mark, rank, body, stays: true })
      else {
        arrivals.add(mark.id)
        this.stars.set(mark.id, {
          mark,
          rank,
          body,
          stays: true,
          grown: 0,
          big: 1,
          alpha: 1,
          named: 0,
          turn: 0,
          turned: 0,
          from: null,
        })
      }
    }
    graph.large.forEach((mark, i) => put(mark, i, bodies.get(mark.id)!))
    graph.small.forEach((mark, i) => put(mark, i, bodies.get(mark.id)!))
    // A conversation comes out of its project and goes back into it.
    for (const mark of talks) {
      const home = bodies.get(mark.on[0])
      if (home) put(mark, 0, { ...home, large: false })
    }
    this.pulls = pulls
    this.findNear()
    this.regather(false, comes || this.hasRow)
    if (!this.moved && (isFirst || (arrivals.size > 0 && (filling || this.outOfSight()))))
      this.fitAll(!isFirst)
    else if (arrivals.size > 0)
      this.makeWay(this.findShown(1), this.flight?.to ?? this.camera, this.free, arrivals)
    this.draw()
  }

  setLook(look: Look) {
    const isOther = look.open !== this.look.open
    const isNext = look.selected !== this.look.selected
    this.look = look
    this.findBest()
    if (isOther) this.point(null)
    this.findNear()
    this.regather(isOther, isOther || isNext || this.hasRow)
    this.draw()
  }

  private findBest() {
    const { lit, first } = this.look
    const isNote = (id: string) => this.stars.get(id)?.mark.kind !== "project"
    this.best = new Set([...(lit ?? first ?? [])].filter(isNote).slice(0, this.early))
  }

  /** So many notes that wait, or were found, are named, and those well. The rest is in the list. */
  private get early() {
    const { w, h } = this.free
    return this.width < PHONE ? 6 : Math.max(6, Math.round((w * h) / NAMED_ROOM))
  }

  private get hasRow() {
    return this.look.selected !== null && this.spots.has(this.look.selected)
  }

  /** Finds a place for what hangs on the open star. What was chosen has a row until the person goes on to others. */
  private regather(isOther: boolean, isChosenShown = this.hasRow) {
    const { open, selected } = this.look
    const star = open === null ? undefined : this.stars.get(open)
    const places = new Map([...this.stars].map(([id, one]) => [id, this.where(one)]))
    const before = this.spots
    this.spots = new Map()
    if (isOther) this.firstRow = 0
    if (star?.stays) {
      const meant = this.look.order ?? [...(this.look.lit ?? this.look.first ?? [])]
      const ids = rowsOf([...this.graph.small, ...this.talks], open!, meant).map(({ id }) => id)
      const free = this.table
      const room = roomFor(free, rowHeight())
      // The last row leads to the others.
      const rows = ids.length > room ? Math.max(1, room - 1) : ids.length
      const at = isChosenShown && selected ? ids.indexOf(selected) : -1
      if (at >= 0) this.firstRow = Math.max(at - rows + 1, Math.min(at, this.firstRow))
      this.firstRow = Math.max(0, Math.min(this.firstRow, ids.length - rows))
      const shown = ids.slice(this.firstRow, this.firstRow + rows)
      this.more = ids.length - this.firstRow - rows
      this.spots = gather(open!, rows < ids.length ? [...shown, MORE] : shown, free)
    }
    if (isOther || (this.spots.size > 0 && !isSame(before, this.spots))) {
      for (const [id, one] of this.stars) one.from = places.get(id)!
      this.change = this.still || !this.width ? 1 : 0
    }
    if (isOther) this.names.clear()
  }

  /** The room for the names around an open star, clear of the buttons over the map. */
  private get table(): Box {
    const free = this.free
    const middle = free.y + free.h / 2
    const top = Math.max(
      free.y,
      ...this.controls.filter((box) => box.y + box.h < middle).map((box) => box.y + box.h),
    )
    const beside = this.controls.filter((box) => box.y > middle && box.x > free.x + free.w / 2)
    const right = Math.min(free.x + free.w, ...beside.map((box) => box.x))
    const below = this.hasCaption && free.h > CAPTION.from ? CAPTION.h : 0
    return { x: free.x, y: top, w: right - free.x, h: free.y + free.h - top - below }
  }

  private get caption(): Box | null {
    if (!this.spots.size || !this.hasCaption) return null
    const { x, y, w, h } = this.table
    const wide = Math.min(CAPTION.w, w - 32)
    return { x: x + (w - wide) / 2, y: y + h, w: wide, h: CAPTION.h }
  }

  resize(width: number, height: number, density: number) {
    if (!width || !height) return
    this.width = width
    this.height = height
    if (density !== this.density) this.dust = null
    this.density = density
    this.canvas.width = Math.round(width * density)
    this.canvas.height = Math.round(height * density)
    this.findBest()
    this.settle(false)
    this.change = 1
    this.placed = null
    this.render(performance.now())
  }

  setCovered(covered: { left: number; right: number; top: number; bottom: number }) {
    const same = (Object.keys(covered) as (keyof typeof covered)[]).every(
      (side) => covered[side] === this.covered[side],
    )
    if (same) return
    const { left, top, bottom } = this.covered
    const shifted = covered.left !== left || covered.top !== top || covered.bottom !== bottom
    this.covered = covered
    if (shifted) this.settle(this.stars.size > 0)
    else this.regather(false)
    this.draw()
  }

  /** The buttons over the map, which names stay clear of. */
  setControls(controls: Box[]) {
    this.controls = controls
  }

  // The camera

  private get free(): Box {
    const { left, right, top, bottom } = this.covered
    return {
      x: left,
      y: top,
      w: Math.max(80, this.width - left - right),
      h: Math.max(80, this.height - top - bottom),
    }
  }

  private fly(to: Camera, smooth = true) {
    if (cam.same(this.camera, to)) return
    if (smooth && !this.still) this.flight = { from: this.camera, to, part: 0 }
    else {
      this.flight = null
      this.camera = to
    }
    this.draw()
  }

  /** After the room for the map changed everything is in view again. */
  private settle(smooth: boolean) {
    if (!this.moved) this.fitAll(smooth)
    this.regather(false)
    if (!this.moved && this.look.selected && !this.spots.size) this.reveal(this.look.selected)
    if (smooth || !this.flight) return
    this.camera = this.flight.to
    this.flight = null
  }

  private fitAll(smooth: boolean) {
    // Room for the panel that will open is not kept: the map is whole at rest and slides when it has to.
    this.fly(this.around({ ...this.free, w: Math.max(80, this.width - this.covered.left) }), smooth)
  }

  /** Everything inside `free`, and lower where the field above would hide a star. */
  private around(free: Box) {
    this.isUpright = free.h > free.w * UPRIGHT
    const shown = this.findShown(1)
    // Three stars in the corners of an empty sky do not look like a map.
    const share = Math.min(1, 0.36 + 0.08 * shown.size)
    const fit = (room: Box) => {
      const side = (room.w - share * (room.w - 2 * Math.min(MARGIN.x, room.w * 0.14))) / 2
      const above = (room.h - share * Math.max(40, room.h - 2 * MARGIN.y)) / 2
      const inner = {
        x: room.x + side,
        w: room.w - 2 * side,
        y: room.y + above,
        h: room.h - 2 * above,
      }
      const near = (camera: Camera) => cam.fit(this.boundsOf(shown, camera), inner, this.width, this.height)
      // How far the notes stand apart depends on the scale, and the scale on that.
      let camera = near({ ...this.camera, apart: 0 })
      for (let i = 0; i < 8; i++) camera = near(camera)
      return camera
    }
    const camera = fit(free)
    const above = this.controls.filter((box) => box.y + box.h < this.height / 2)
    const hides = this.graph.large.some(({ id }) => {
      if (!shown.has(id)) return false
      const [atX, atY] = this.seen(this.stars.get(id)!, camera)
      return above.some((box) => atX > box.x && atY > box.y && atX < box.x + box.w && atY < box.y + box.h)
    })
    const top = Math.max(free.y, ...above.map((box) => box.y + box.h))
    const best = hides ? fit({ ...free, y: top, h: free.y + free.h - top }) : camera
    this.makeWay(shown, best, free)
    this.whole = best.scale
    return best
  }

  /**
   * No note stands on a star that it does not belong to, beside another one that waits, or on another one of its star.
   * What is shown goes first. With `arrivals` only those look for a place, and all others stay where they are.
   */
  private makeWay(shown: ReadonlySet<string>, camera: Camera, free: Box, arrivals?: ReadonlySet<string>) {
    const large = this.graph.large.map(({ id }) => ({ id, at: this.seen(this.stars.get(id)!, camera) }))
    const others = large.filter(({ id }) => shown.has(id))
    // What a note that waits is about comes with it when it is opened. What glows leaves half the room for that.
    const about = new Set(this.graph.small.flatMap(({ on, needs }) => (needs ? on : [])))
    const hidden = large.filter(({ id }) => !shown.has(id) && about.has(id))
    const isInside = (x: number, y: number) =>
      x > free.x + BESIDE && x < free.x + free.w - BESIDE && y > free.y + EDGE && y < free.y + free.h - EDGE
    const around = new Map<string, [number, number][]>()
    const turn = ({ id, on, needs }: Mark) => {
      const star = this.stars.get(id)!
      const siblings = around.get(on[0]) ?? []
      around.set(on[0], siblings)
      let best = { turn: 0, worth: -2, at: [0, 0] as [number, number] }
      for (const turn of !arrivals || arrivals.has(id) ? TURNS : [star.turned]) {
        const at = this.seen(star, camera, turn)
        const far = (other: [number, number]) => Math.hypot(other[0] - at[0], other[1] - at[1])
        const nearest = Math.min(
          ...others.map((one) => (one.id === on[0] ? BESIDE : far(one.at))),
          ...(needs ? hidden : []).map((one) => 2 * far(one.at)),
        )
        const isClear = nearest >= BESIDE
        const isIn = isInside(...at)
        const isAlone = isIn && siblings.every((other) => far(other) > APART)
        // From bad to good.
        const steps = [isClear, isClear && isIn, isAlone && nearest > RINGS, isAlone && isClear]
        const worth = steps.lastIndexOf(true)
        if (worth > best.worth) best = { turn, worth, at }
        if (worth === steps.length - 1) break
      }
      star.turned = best.turn
      siblings.push(best.at)
      if (needs) others.push({ id, at: best.at })
    }
    const { small } = this.graph
    const isLater = ({ id }: Mark) => arrivals?.has(id) || !shown.has(id)
    small.filter((mark) => !isLater(mark)).forEach(turn)
    small.filter(isLater).forEach(turn)
  }

  /** Where something of the map is, or would be, on a map that stands upright. */
  private turn({ x, y }: { x: number; y: number }) {
    return this.isUpright ? { x: y, y: x } : { x, y }
  }

  /** The star that a note is close to. */
  private homeOf({ mark }: Star) {
    return mark.kind === "note" ? this.stars.get(mark.on[0])?.body : undefined
  }

  /** Where it stands on the map. */
  private standsAt(star: Star, camera: Camera, turn = star.turn) {
    const home = this.homeOf(star)
    const at = this.turn(star.body)
    return home ? cam.apart(camera, this.turn(home), at, turn) : at
  }

  /** Where it is on the screen. */
  private seen(star: Star, camera: Camera, turn?: number) {
    const { x, y } = this.standsAt(star, camera, turn)
    return cam.onScreen(camera, this.width, this.height, x, y)
  }

  private boundsOf(ids: Iterable<string>, camera: Camera): Box {
    let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
    for (const id of ids) {
      const { x, y } = this.standsAt(this.stars.get(id)!, camera)
      left = Math.min(left, x)
      top = Math.min(top, y)
      right = Math.max(right, x)
      bottom = Math.max(bottom, y)
    }
    if (left === Infinity) return { x: -300, y: -220, w: 600, h: 440 }
    const [w, h] = [Math.max(80, right - left), Math.max(60, bottom - top)]
    return { x: (left + right - w) / 2, y: (top + bottom - h) / 2, w, h }
  }

  fit() {
    this.moved = false
    this.fly(this.around(this.free))
  }

  zoom(factor: number, x?: number, y?: number) {
    if (this.spots.size) return
    const free = this.free
    const at: [number, number] = [x ?? free.x + free.w / 2, y ?? free.y + free.h / 2]
    this.moved = true
    const from = this.flight && x === undefined ? this.flight.to : this.camera
    this.fly(cam.zoom(from, factor, this.width, this.height, ...at), x === undefined)
  }

  pan(dx: number, dy: number) {
    if (this.spots.size) return
    this.moved = true
    this.flight = null
    const { x, y, scale, tall } = this.camera
    this.camera = { ...this.camera, x: x - dx / scale, y: y - dy / (scale * tall) }
    this.point(null)
    this.draw()
  }

  private outOfSight() {
    const camera = this.flight?.to ?? this.camera
    return [...this.findShown(1)].some((id) => {
      const [x, y] = this.seen(this.stars.get(id)!, camera)
      return x < this.covered.left || y < 0 || x > this.width || y > this.height
    })
  }

  /** Brings a star into view, and what it hangs on where there is room, moving no more than it takes. */
  reveal(id: string) {
    const star = this.stars.get(id)
    if (!star || this.spots.size) return
    const camera = this.flight?.to ?? this.camera
    const { free } = this
    const [across, down] = [camera.scale, camera.scale * camera.tall]
    const [besides, above] = [100 / across, 45 / down]
    const around = (ids: string[]): Box => {
      const all = ids.flatMap((one) => this.stars.get(one) ?? []).map((one) => this.standsAt(one, camera))
      const [x, y] = [Math.min(...all.map((at) => at.x)), Math.min(...all.map((at) => at.y))]
      const [toX, toY] = [Math.max(...all.map((at) => at.x)), Math.max(...all.map((at) => at.y))]
      return { x: x - besides, y: y - above, w: toX - x + 2 * besides, h: toY - y + 2 * above }
    }
    const { on } = star.mark
    const parts = [on, on.slice(0, 1), []].map((some) => around([id, ...some]))
    const part = parts.find(({ w, h }) => w * across <= free.w && h * down <= free.h)
    this.fly(cam.reveal(camera, part ?? parts[2], free, this.width, this.height))
  }

  // Dragging

  /** Takes hold of what is there. Says whether there was something. */
  grab(x: number, y: number, isTouch: boolean) {
    const mark = this.spots.size ? null : this.at(x, y, isTouch)
    if (!mark) return false
    this.held = this.stars.get(mark.id)!
    return true
  }

  drag(x: number, y: number) {
    if (!this.held) return
    const [atX, atY] = cam.onMap(this.camera, this.width, this.height, x, y)
    const home = this.homeOf(this.held)
    const at = { x: atX, y: atY }
    const to = home ? cam.together(this.camera, this.turn(home), at) : at
    Object.assign(this.held.body, { ...this.turn(to), held: true })
    this.held.turn = this.held.turned = 0
    this.moved = true
    this.heat = WARM
    this.told.point(null)
    this.draw()
  }

  drop() {
    if (this.held) this.held.body.held = false
    this.held = null
    this.draw()
  }

  // Finding marks

  private where(star: Star) {
    const { mark, from } = star
    const spot = this.spots.get(mark.id)
    const [x, y] = spot ? [spot.x, spot.y] : this.seen(star, this.camera)
    if (this.change === 1 || !from) return { x, y }
    const part = 1 - (1 - this.change) ** 3
    return { x: from.x + (x - from.x) * part, y: from.y + (y - from.y) * part }
  }

  private toDot(star: Star): Dot {
    const { mark, grown, big, alpha, named } = star
    // Stars grow more slowly than the map, and overshoot a little when they arrive.
    const zoom = this.spots.has(mark.id) ? 1 : Math.min(1.7, Math.max(0.5, Math.sqrt(this.camera.scale)))
    const size = isLarge(mark) ? 2.8 + (mark.size - 2.8) * big : mark.size
    const back = 1 + 2.4 * (grown - 1) ** 3 + 1.4 * (grown - 1) ** 2
    const r = Math.max(1.6, size * zoom) * Math.max(0, back)
    return {
      mark,
      ...this.where(star),
      r,
      alpha: Math.min(1, grown * 1.6) * alpha,
      glow: mark.needs ? named : 0,
    }
  }

  at(x: number, y: number, isTouch = false): Mark | null {
    if (this.spots.size) return this.rowAt(x, y)
    for (const { name, stays } of this.names.values()) {
      const star = this.stars.get(name.id)
      if (!stays || !star) continue
      const at = this.where(star)
      const [left, top] = [at.x + name.dx, at.y + name.dy]
      if (x >= left - 3 && x <= left + name.w + 3 && y >= top - 2 && y <= top + name.h + 2) return star.mark
    }
    let best: Mark | null = null
    let least = Infinity
    for (const star of this.stars.values()) {
      if (!star.stays || star.alpha < 0.1) continue
      const dot = this.toDot(star)
      const far = Math.hypot(dot.x - x, dot.y - y) - dot.r
      if (far < REACH[isTouch ? "touch" : "mouse"] && far < least) [best, least] = [star.mark, far]
    }
    return best
  }

  /** Around an open star the whole row belongs to a note, with its name. */
  private rowAt(x: number, y: number) {
    let best: Mark | null = null
    let least = 23
    for (const [id, spot] of this.spots) {
      const mark = id === MORE ? this.moreDot().mark : this.stars.get(id)?.mark
      const far = Math.abs(spot.y - y)
      const [left, right] =
        spot.side === "right"
          ? [spot.x - 14, spot.x + ROW_GAP + spot.width]
          : spot.side === "left"
            ? [spot.x - ROW_GAP - spot.width, spot.x + 14]
            : [spot.x - 24, spot.x + 24]
      if (mark && far < least && x >= left && x <= right) [best, least] = [mark, far]
    }
    return best
  }

  hover(x: number, y: number) {
    this.point(this.at(x, y))
  }

  click(x: number, y: number, isTouch = false) {
    this.pick(this.at(x, y, isTouch))
  }

  pick(mark: Mark | null) {
    if (mark?.id !== MORE) return this.told.pick(mark)
    // After the last ones it begins again.
    this.firstRow = this.more ? this.firstRow + this.spots.size - 2 : 0
    this.regather(false, false)
    this.point(null)
    this.draw()
  }

  /** Where the arrow keys begin. */
  start(at: string | null) {
    const star = this.stars.get(at ?? this.pointed ?? "")
    if (!star) return this.step(0, 0)
    this.point(star.mark)
    return star.mark
  }

  /** The nearest mark in a direction, for the arrow keys. */
  step(dx: number, dy: number) {
    const from = this.stars.get(this.pointed ?? this.look.selected ?? this.look.open ?? "")
    const free = this.free
    const start = from ? this.where(from) : { x: free.x + free.w / 2, y: free.y + free.h / 2 }
    let best: Mark | null = null
    let least = Infinity
    for (const star of this.stars.values()) {
      const isHere = this.spots.size
        ? this.spots.has(star.mark.id)
        : star.alpha > 0.1 || this.isCut(this.where(star))
      if (star === from || !star.stays || !isHere) continue
      const { x, y } = this.where(star)
      const ahead = (x - start.x) * dx + (y - start.y) * dy
      const aside = Math.abs((x - start.x) * dy) + Math.abs((y - start.y) * dx)
      if (from && (ahead <= 1 || aside > ahead * 2.5)) continue
      const cost = from ? ahead + aside * 1.5 : Math.hypot(ahead, aside)
      if (cost < least) [best, least] = [star.mark, cost]
    }
    best ??= this.spots.size && dy ? this.nextRow(dy) : null
    if (!best) return null
    this.reveal(best.id)
    this.point(best)
    return best
  }

  /** Beyond the last row and before the first one. */
  private nextRow(by: number) {
    if (by > 0 ? !this.more : !this.firstRow) return null
    this.firstRow += by
    this.regather(false, false)
    const rows = [...this.spots.keys()].filter((id) => id !== MORE && id !== this.look.open)
    return this.stars.get(rows.at(by > 0 ? -1 : 0)!)?.mark ?? null
  }

  get pointedMark() {
    return this.stars.get(this.pointed ?? "")?.mark ?? null
  }

  point(mark: Mark | null) {
    const id = mark?.id ?? null
    if (id === this.pointed) return
    this.pointed = id
    this.findNear()
    this.tellPointed()
    this.draw()
  }

  private findNear() {
    const { lit, selected } = this.look
    // Around an open star everything that is near is there already.
    const isOpen = this.look.open !== null
    const mark = isOpen ? undefined : this.stars.get(this.pointed ?? (lit ? "" : (selected ?? "")))?.mark
    this.near = mark ? this.nearTo(mark) : null
  }

  private nearTo({ id, on, twin }: Mark) {
    const near = new Set([id, ...on, ...(twin ? [twin] : [])])
    for (const { mark } of this.stars.values()) if (mark.on.includes(id)) near.add(mark.id)
    return near
  }

  private tellPointed() {
    const star = this.stars.get(this.pointed ?? "")
    if (!star) return this.told.point(null)
    const { mark, x, y, r } = this.toDot({ ...star, grown: 1 })
    const isWhole = !this.wrap(mark, FORMS.small[0].widest, 2).lines.join("").includes("…")
    const isSaid = isWhole && mark.name.length + 1 >= mark.hint.length
    const shown = [...this.names.values()].find(({ name, stays }) => stays && name.id === mark.id)
    const name = shown
      ? { x: x + shown.name.dx, y: y + shown.name.dy, w: shown.name.w, h: shown.name.h }
      : null
    this.told.point({ mark, x, y, r, isSaid, name, caption: this.caption })
  }

  // Drawing

  private draw() {
    this.placed = null
    if (!this.frame && this.width) {
      this.before = performance.now()
      this.frame = requestAnimationFrame((now) => this.render(now))
    }
  }

  /** How strong a star is once everything has come to rest. */
  private goal(star: Star) {
    const { mark, stays } = star
    const { id } = mark
    if (this.spots.has(id)) return 1
    if (mark.kind === "session" || !stays) return 0
    if (this.spots.size) return 0
    const { lit, selected } = this.look
    if (id === selected) return 1
    const isMeant = this.near?.has(id) || lit?.has(id)
    if (!isMeant && !this.shown.has(id)) return 0
    const at = this.where(star)
    if (this.isCut(at)) return 0
    if (isMeant) return 1
    if (this.isUnderButtons(at)) return 0
    return lit ? this.ink.dim : this.near && !mark.needs ? 0.4 : 1
  }

  /** A star is there or not, but never cut in two by the edge of a panel, and does not shine through where one fades. */
  private isCut({ x }: { x: number }) {
    const { left, right } = this.covered
    return (x > left - FADE - CUT && x < left + CUT) || Math.abs(this.width - right - x) < CUT
  }

  private isUnderButtons({ x, y }: { x: number; y: number }) {
    return this.controls.some((box) => x > box.x && y > box.y && x < box.x + box.w && y < box.y + box.h)
  }

  /** The most important large stars, and of each the best notes. */
  private findShown(closer: number) {
    const room = (this.width - this.covered.left) * (this.height - this.covered.top - this.covered.bottom)
    const large = Math.min(CORE, Math.max(LEAST_LARGE, room / LARGE_ROOM)) * closer
    let left = Math.max(LEAST_SMALL, room / SMALL_ROOM) * closer
    const waiting = this.graph.small.filter(({ needs }) => needs).slice(0, left)
    const shown = new Set(waiting.map(({ on }) => on[0]))
    for (const { id } of this.graph.large) {
      if (shown.size >= large) break
      shown.add(id)
    }
    for (const { id, on } of this.graph.small) {
      if (left <= 0) break
      if (!shown.has(on[0])) continue
      shown.add(id)
      left--
    }
    return shown
  }

  /**
   * Moves everything on by the time that passed. Says whether a star still moves, grows or dims, and whether a name still
   * comes or goes. That is no reason to look for new places, or names in a crowd would take them from each other for ever.
   */
  private advance(passed: number) {
    const nearer = (value: number, goal: number, time: number) => {
      const most = this.still ? Infinity : passed / time
      return value < goal ? Math.min(goal, value + most) : Math.max(goal, value - most)
    }
    let isMoving = false
    const towards = (value: number, goal: number, time: number) => {
      const next = nearer(value, goal, time)
      if (next !== goal) isMoving = true
      return next
    }
    let isNaming = false
    const fade = (value: number, goal: number, time: number) => {
      const next = nearer(value, goal, time)
      if (next !== goal) isNaming = true
      return next
    }
    if (this.flight) {
      this.flight.part = towards(this.flight.part, 1, MOVE)
      this.camera = cam.glide(this.flight.from, this.flight.to, this.flight.part)
      if (this.flight.part === 1) {
        this.flight = null
        if (this.pointed) this.tellPointed()
      }
    }
    this.change = towards(this.change, 1, MOVE)
    this.shown = this.findShown(Math.max(1, this.camera.scale / this.whole) ** 2)
    const named = new Set([...this.names.values()].flatMap(({ name, stays }) => (stays ? [name.id] : [])))
    for (const [id, star] of this.stars) {
      star.grown = towards(star.grown, star.stays ? 1 : 0, GROW)
      star.alpha = towards(star.alpha, this.goal(star), DIM)
      const isBig = this.shown.has(id) || this.look.lit?.has(id) || this.isMeant(id)
      star.big = towards(star.big, isBig ? 1 : 0, GROW)
      star.turn = towards(star.turn, star.turned, MOVE / Math.PI)
      star.named = fade(star.named, named.has(id) ? 1 : 0, DIM)
      if (!star.stays && star.grown === 0) this.stars.delete(id)
    }
    for (const [key, shown] of this.names) {
      shown.alpha = fade(shown.alpha, shown.stays && !shown.waits ? 1 : 0, NAME)
      if (!shown.stays && shown.alpha === 0) this.names.delete(key)
    }
    return { isMoving: this.relax(passed) || isMoving, isNaming }
  }

  /** Stars that hang together follow the one that is dragged, and then all of them come to rest. */
  private relax(passed: number) {
    if (this.heat < COLD) return false
    if (this.still) this.heat = 0
    const bodies = [...this.stars.values()].flatMap(({ mark, body }) =>
      mark.kind === "session" ? [] : [body],
    )
    for (this.beat += passed; this.beat >= BEAT; this.beat -= BEAT) {
      if (this.heat > 0) step(bodies, this.pulls, this.heat)
      if (!this.held?.body.held) this.heat *= 0.94
    }
    if (this.heat >= COLD) return true
    this.heat = 0
    const all = [...this.stars].filter(([, { mark, stays }]) => stays && mark.kind !== "session")
    this.told.moved(placesOf(new Map(all.map(([id, { body }]) => [id, body]))))
    return false
  }

  private isMeant(id: string) {
    const { selected, open } = this.look
    return [this.pointed, selected, open].includes(id) || this.best.has(id) || Boolean(this.near?.has(id))
  }

  private render(now: number) {
    this.frame = 0
    const next = this.advance(Math.min(50, Math.max(0, now - this.before)))
    const isMoving = next.isMoving || this.last !== this.camera
    this.last = this.camera
    this.before = now
    const { paint, ink, camera, width, height } = this
    paint.setTransform(this.density, 0, 0, this.density, 0, 0)
    paint.globalAlpha = 1
    paint.clearRect(0, 0, width, height)

    if (ink.dust) this.renderDust()
    const [x, y] = cam.onScreen(camera, width, height, 0, 0)
    const large = this.graph.large.map(({ id }) => id)
    const { x: left, y: top, w, h } = this.boundsOf(large, camera)
    const reach = Math.max(-left, left + w, -top, top + h) + AROUND / camera.scale
    draw.paintChart(paint, ink, x, y, camera.scale, Math.max(450, reach))

    const dots = new Map<string, Dot>()
    for (const [id, star] of this.stars) {
      const dot = this.toDot(star)
      if (dot.alpha > 0.01) dots.set(id, dot)
    }
    this.renderThreads(dots)
    this.renderGaps(dots)
    this.renderRings(dots)
    for (const dot of dots.values())
      if (this.isInView(dot)) draw.paintDot(paint, ink, this.asNamed(dot, dots))
    const isNaming = this.renderNames(dots, isMoving) || next.isNaming
    if (isMoving || isNaming) this.frame = requestAnimationFrame((time) => this.render(time))
  }

  /** A small star without a name stays in the background, and under the name of another one it is not there. */
  private asNamed(dot: Dot, dots: Map<string, Dot>): Dot {
    const { id } = dot.mark
    if (isLarge(dot.mark) || this.spots.has(id) || this.isMeant(id)) return dot
    const { named } = this.stars.get(id)!
    const seen = this.look.lit?.has(id) ? 1 : named
    let left = 0.45 + 0.55 * seen
    for (const { name, alpha } of named === 1 ? [] : this.names.values()) {
      const of = dots.get(name.id)
      if (of && draw.isUnder(dot, { x: of.x + name.dx, y: of.y + name.dy, w: name.w, h: name.h }))
        left *= 1 - alpha
    }
    return { ...dot, r: dot.r * (0.7 + 0.3 * seen), alpha: dot.alpha * left }
  }

  private isInView({ x, y }: Dot) {
    return x > -60 && y > -60 && x < this.width + 60 && y < this.height + 60
  }

  private renderDust() {
    const size = 640
    this.dust ??= draw.makeDust(this.ink, size, this.density)
    const shift = (value: number) => ((value % size) + size) % size
    const [x, y] = [shift(-this.camera.x * 0.12), shift(-this.camera.y * 0.12)]
    for (let atX = x - size; atX < this.width; atX += size) {
      for (let atY = y - size; atY < this.height; atY += size)
        this.paint.drawImage(this.dust, atX, atY, size, size)
    }
  }

  private renderThreads(dots: Map<string, Dot>) {
    const { paint, ink } = this
    const { open } = this.look
    const bent = open && this.spots.size ? this.change : 0
    // Threads of the same strength are drawn in one go.
    const quiet = new Map<number, [Dot, Dot][]>()
    const strong: [Dot, Dot][] = []
    const twins: [Dot, Dot][] = []
    for (const dot of dots.values()) {
      const { id, on, twin } = dot.mark
      const other = twin ? dots.get(twin) : undefined
      if (other && !bent && id < other.mark.id) twins.push([dot, other])
      on.forEach((star, i) => {
        const to = dots.get(star)
        if (!to || (bent && (star !== open || !this.spots.has(id)))) return
        if (this.isStrong(id, star)) return void strong.push([to, dot])
        const quieter = (i && !bent ? 0.3 : 1) * (bent ? 1 : 0.5 + 0.5 * this.stars.get(id)!.named)
        const strength = Math.round(Math.min(dot.alpha, to.alpha) * quieter * 20) / 20
        if (strength < 0.05) return
        const list = quiet.get(strength)
        if (list) list.push([to, dot])
        else quiet.set(strength, [[to, dot]])
      })
    }
    paint.lineWidth = 0.9
    paint.strokeStyle = ink.thread
    for (const [strength, pairs] of quiet) {
      paint.globalAlpha = ink.threadStrength * strength
      paint.beginPath()
      for (const [from, to] of pairs) draw.paintThread(paint, from, to, bent)
      paint.stroke()
    }
    paint.lineWidth = 1.2
    paint.strokeStyle = ink.name
    paint.globalAlpha = 0.6
    paint.beginPath()
    for (const [from, to] of strong) draw.paintThread(paint, from, to, bent)
    paint.stroke()
    paint.strokeStyle = ink.needs
    paint.lineWidth = 1.4
    const stars = twins.length ? [...dots.values()].filter(({ mark }) => isLarge(mark)) : []
    for (const [from, to] of twins) {
      paint.globalAlpha = Math.min(from.alpha * from.glow, to.alpha * to.glow)
      paint.beginPath()
      draw.paintBow(paint, { ...from, r: from.r + 3 }, { ...to, r: to.r + 3 }, stars)
      paint.stroke()
    }
  }

  /** Every line stops before a name, as on a printed chart, and leaves no stub between a star and its own name. */
  private renderGaps(dots: Map<string, Dot>) {
    const { paint } = this
    paint.globalCompositeOperation = "destination-out"
    paint.fillStyle = paint.strokeStyle = "#000"
    paint.lineWidth = 12
    for (const { name, alpha } of this.names.values()) {
      const of = dots.get(name.id)
      if (!of) continue
      paint.globalAlpha = alpha
      const { x, y, w, h } = grow(
        { x: of.x + name.dx, y: of.y + name.dy, w: name.w, h: name.h },
        GAP.x,
        GAP.y,
      )
      paint.beginPath()
      paint.roundRect(x, y, w, h, 6)
      paint.fill()
      if (hasLine(name)) continue
      paint.beginPath()
      paint.moveTo(of.x, of.y)
      paint.lineTo(Math.max(x, Math.min(of.x, x + w)), Math.max(y, Math.min(of.y, y + h)))
      paint.stroke()
    }
    paint.globalCompositeOperation = "source-over"
  }

  /** The threads of what is pointed at or chosen. Around an open star the ones of a row are enough. */
  private isStrong(note: string, star: string) {
    return note === this.pointed || note === this.look.selected || (star === this.pointed && !this.spots.size)
  }

  private renderRings(dots: Map<string, Dot>) {
    const { paint, ink } = this
    for (const dot of dots.values()) {
      if (!dot.glow || !this.isInView(dot)) continue
      const r = dot.r * 3 + 14
      paint.globalAlpha = dot.alpha * dot.glow * ink.halo
      paint.drawImage(this.halo, dot.x - r, dot.y - r, r * 2, r * 2)
    }
    for (const [id, strength] of [
      [this.look.selected, 0.95],
      [this.pointed, 0.5],
    ] as const) {
      const dot = id ? dots.get(id) : undefined
      if (!dot || id === this.look.open || (id === this.look.selected && strength === 0.5)) continue
      draw.paintRing(paint, ink, dot.x, dot.y, dot.r + (dot.mark.needs ? 9 : 5.5), strength)
    }
  }

  // Names

  private renderNames(dots: Map<string, Dot>, isMoving: boolean) {
    const placed =
      this.placed ?? (this.spots.size ? this.namesOfRows(dots) : this.namesOnTheMap(dots, isMoving))
    this.placed = isMoving ? null : placed
    for (const shown of this.names.values()) shown.stays = false
    let isNew = false
    for (const name of placed) {
      const key = `${name.side} ${hasLine(name)} ${name.id}`
      const old = this.names.get(key)
      if (old) Object.assign(old, { name, stays: true })
      else {
        isNew = true
        this.names.set(key, { name, alpha: this.still ? 1 : 0, stays: true, waits: false })
      }
    }
    if (isNew && !isMoving && placed.some(({ id }) => id === this.pointed)) this.tellPointed()
    const boxes = new Map<Shown, Box>()
    for (const [key, shown] of this.names) {
      const { id, dx, dy, w, h } = shown.name
      const dot = id === MORE ? this.moreDot() : dots.get(id)
      const isThere = shown.stays || !this.still
      if (dot && isThere) boxes.set(shown, { x: dot.x + dx, y: dot.y + dy, w, h })
      else this.names.delete(key)
    }
    this.makeRoom(boxes)
    const { paint, ink } = this
    paint.textBaseline = "middle"
    for (const [{ name, alpha }, box] of boxes) {
      const { id, side, lines } = name
      const dot = id === MORE ? this.moreDot() : dots.get(id)!
      const isMeant = this.isMeant(id) || this.look.lit?.has(id) || dot.mark.needs
      const isQuiet = !isMeant && !(isLarge(dot.mark) && !this.near && !this.look.lit)
      paint.globalAlpha = alpha * Math.min(1, dot.r * 2)
      if (hasLine(name)) this.renderLeader(dot, box)
      const align = side.startsWith("left")
        ? "right"
        : side.startsWith("below") || side.startsWith("above")
          ? "center"
          : "left"
      const colour = isQuiet ? ink.quiet : ink.name
      draw.paintName(paint, ink, box, { lines, font: this.font(dot.mark), align, colour })
    }
    return isNew || [...this.names.values()].some(({ alpha, stays }) => alpha !== Number(stays))
  }

  /** No name lies across another or is there twice: a new one waits for the one that leaves. */
  private makeRoom(boxes: Map<Shown, Box>) {
    const leaving = [...boxes].filter(([{ stays }]) => !stays)
    const isGoing = new Set(leaving.map(([{ name }]) => name.id))
    const there: Box[] = []
    for (const [shown, box] of boxes) {
      if (!shown.stays) continue
      shown.waits =
        shown.alpha === 0 && (isGoing.has(shown.name.id) || leaving.some(([, other]) => overlap(box, other)))
      if (!shown.waits) there.push(box)
    }
    for (const [shown, box] of leaving) {
      if (there.some((other) => overlap(box, other))) boxes.delete(shown)
      else there.push(box)
    }
  }

  private renderLeader(dot: Dot, box: Box) {
    const { paint, ink } = this
    const { ax, ay, bx, by } = leader(dot, box)
    paint.strokeStyle = ink.quiet
    paint.lineWidth = 1
    paint.beginPath()
    paint.moveTo(ax, ay)
    paint.lineTo(bx, by)
    paint.stroke()
  }

  private namesOnTheMap(dots: Map<string, Dot>, isMoving: boolean) {
    const wishes: Wish[] = []
    const forms = new Map<string, Written[]>()
    const places = isMoving ? [] : [...this.stars.values()].map((star) => this.where(star))
    const where = places.reduce((sum, { x, y }) => sum + x * 7 + y, 0)
    const { rest } = this
    const isSame = !isMoving && rest?.where === where
    const before: Map<string, Place> = isSame
      ? rest.places
      : new Map([...this.names.values()].flatMap(({ name, stays }) => (stays ? [[name.id, name]] : [])))
    this.pictures++
    for (const [i, { dot, rank }] of this.byImportance(dots).entries()) {
      const { mark, x, y, r } = dot
      const kind = KINDS[rank]
      // While everything moves, those without a name take turns in looking for a place.
      const groups = kind === "calm" ? GROUPS.calm : GROUPS.others
      if (isMoving && !before.has(mark.id) && (i + this.pictures) % groups) continue
      const reach = r + (mark.needs ? 5 : 0) + (kind === "chosen" ? 5 : 0)
      const [first, ...shorter] = this.formsOf(mark, kind)
      forms.set(mark.id, [first, ...shorter])
      const vague = forms.get(mark.id)!.findIndex(({ lines }) => isLikeAnother(lines, mark.shared))
      wishes.push({
        ...{ id: mark.id, x, y, r: reach, w: first.w, h: first.h, kind, shorter },
        vague: vague > 0 ? vague : undefined,
      })
    }
    const inView = [...dots.values()].filter((dot) => this.isInView(dot))
    const threads: Thread[] = []
    for (const { mark, x, y, alpha } of inView) {
      if (alpha <= 0.3) continue
      const twin = mark.twin && mark.id < mark.twin && dots.get(mark.twin)
      if (twin)
        threads.push({ from: mark.id, to: twin.mark.id, isPair: true, ax: x, ay: y, bx: twin.x, by: twin.y })
      mark.on.forEach((star, i) => {
        const to = dots.get(star)
        // The others are hardly to be seen, except for those of what is chosen. Pointing somewhere moves no names.
        if (to && (i === 0 || mark.id === this.look.selected)) {
          threads.push({ from: mark.id, to: star, ax: x, ay: y, bx: to.x, by: to.y })
        }
      })
    }
    if (!isMoving) this.missed = new Map()
    const free = this.free
    const labels = placeLabels(wishes, {
      dots: inView.flatMap(({ mark, x, y, r, alpha }) => {
        // A large star has its name also when it is dim.
        const isBig = isLarge(mark) && this.stars.get(mark.id)!.big > 0.5
        if (alpha <= 0.3 && !isBig) return []
        const kept = isBig || this.isChosen(mark.id)
        return [{ id: mark.id, x, y, r: mark.needs ? r + 5 : r, kept }]
      }),
      threads,
      controls: this.controls,
      most: MOST_NAMES,
      missed: this.missed,
      isMoving,
      isSame,
      area: grow(free, -RIM),
      before,
    })
    if (!isMoving && !isSame) {
      const places = new Map(labels.map((label): [string, Place] => [label.id, label]))
      this.rest = { where, places }
    }
    return labels.map(({ x, y, w, h, ...place }): Name => {
      const { id, form } = place
      const dot = dots.get(id)!
      const { lines } = forms.get(id)![form] ?? forms.get(id)![0]
      return { ...place, dx: x - dot.x, dy: y - dot.y, w, h, lines }
    })
  }

  /** How a name can be written, the longest first. One word of a sentence says nothing. */
  private formsOf(mark: Mark, kind: Kind): Written[] {
    const forms = FORMS[isLarge(mark) ? "large" : "small"]
    const may = this.width < PHONE ? forms.slice(-2) : kind === "calm" ? forms.slice(0, 1) : forms
    const written = may.map(({ widest, lines: most }) => {
      const { lines, w } = this.wrap(mark, widest, most)
      return { lines, w, h: lines.length * lineHeight(mark) }
    })
    return written.filter(({ lines }, i) => !i || lines.length > 1 || lines[0].includes(" "))
  }

  private isChosen(id: string) {
    return id === this.look.selected || id === this.pointed
  }

  private namesOfRows(dots: Map<string, Dot>) {
    const names: Name[] = []
    for (const [id, { side, width, lines: most }] of this.spots) {
      const mark = id === MORE ? this.moreDot().mark : dots.get(id)?.mark
      if (!mark) continue
      const { lines, w } = this.wrap(mark, width, most)
      const h = lines.length * lineHeight(mark)
      const dy = side ? -h / 2 : mark.size + 8
      // The ring of what is chosen and the one of what waits lie around each other.
      const gap = ROW_GAP + (mark.needs && this.isChosen(id) ? 5 : 0)
      const dx = side === "right" ? gap : side === "left" ? -gap - w : -w / 2
      names.push({
        id,
        dx,
        dy,
        w,
        h,
        lines,
        side: side ?? "below",
        farther: 0,
        over: 0,
        form: 0,
      })
    }
    return names
  }

  /** The last row says how many more there are. */
  private moreDot(): Dot {
    const { x, y } = this.spots.get(MORE) ?? { x: -1000, y: 0 }
    const name = this.more ? `and ${this.more} more` : "back to the first ones"
    const none = { shared: 0, hint: "", size: 0, bright: 1, needs: false, twin: null, on: [], notes: 0 }
    return { mark: { ...none, id: MORE, kind: "note", name }, x, y, r: 1, alpha: 1, glow: 0 }
  }

  private font(mark: Mark) {
    if (!isLarge(mark)) return `450 ${this.spots.size ? 13.5 : 13}px ${draw.NAME_FONT}`
    const more = this.free.w < NARROW ? 1 : 3
    return `600 ${(13 + Math.min(more, mark.size / 5)).toFixed(1)}px ${draw.NAME_FONT}`
  }

  private wrap(mark: Mark, widest: number, lines: number) {
    const font = this.font(mark)
    const key = `${font}|${Math.round(widest)}|${lines}|${mark.shared}|${mark.name}`
    let known = this.wrapped.get(key)
    if (!known) {
      this.paint.font = font
      const width = (text: string) => this.paint.measureText(text).width
      const broken = balance(mark.name, widest, lines, width, mark.shared)
      known = { lines: broken, w: Math.ceil(Math.max(...broken.map(width))) }
      if (this.wrapped.size > 4000) this.wrapped.clear()
      this.wrapped.set(key, known)
    }
    return known
  }

  /** Which stars may have a name now, the most important first. */
  private byImportance(dots: Map<string, Dot>) {
    const left = { needs: this.early, found: this.early }
    const isPhone = this.width < PHONE
    const rank = (dot: Dot) => {
      const { mark, alpha } = dot
      const { id } = mark
      if (this.isChosen(id)) return 0
      if (this.isUnderButtons(dot) || this.isCut(dot)) return Infinity
      if (!isLarge(mark) && this.change < 1) return Infinity
      if (isLarge(mark)) return this.stars.get(id)!.big > 0.5 ? 1 : Infinity
      if (mark.kind === "session" || alpha < 0.5) return Infinity
      const isFound = this.best.has(id) || this.near?.has(id)
      if (this.look.lit && !isFound && !this.look.lit.has(id)) return Infinity
      if (mark.needs) return left.needs-- > 0 ? (mark.twin ? 2 : 3) : Infinity
      if (isFound) return left.found-- > 0 ? 4 : 5
      return isPhone ? Infinity : 5
    }
    const { x, y, w, h } = this.free
    return [...dots.values()]
      .map((dot) => ({ dot, rank: rank(dot), place: this.stars.get(dot.mark.id)!.rank }))
      .filter(({ dot, rank }) => rank < Infinity && dot.x > x && dot.x < x + w && dot.y > y && dot.y < y + h)
      .sort((a, b) => a.rank - b.rank || a.place - b.place)
  }

  destroy() {
    cancelAnimationFrame(this.frame)
    this.frame = 0
    this.width = 0
  }
}

/** By the rank of `byImportance`. */
const KINDS: Kind[] = ["chosen", "large", "disagrees", "waits", "found", "calm"]

/** The row below the last one that has room. */
const MORE = "more"

const lineHeight = (mark: Mark) => (isLarge(mark) ? 18 : 16)

function isSame(a: Map<string, Spot>, b: Map<string, Spot>) {
  return a.size === b.size && [...a].every(([id, { x, y }]) => b.get(id)?.x === x && b.get(id)?.y === y)
}
