import {
  boxOf,
  centred,
  eased,
  fit,
  glide,
  onScreen,
  panned,
  wholeOf,
  zoomed,
  type Box,
  type Camera,
  type Size,
} from "./camera"
import { drawMap, fadeNames } from "./draw"
import { inkFor, sectionInk, type Ink, type Rgb, type Theme } from "./ink"
import type { Placed } from "./labels"
import { EVEN, HIGH, layoutOf, OPEN, WIDE, type Layout, type Point } from "./layout"
import { AT_REST, type Look } from "./look"
import { nameAll, nameOf, placeHint } from "./names"
import { sizeOf } from "./paint"
import { next, pick, REACH, type Way } from "./picking"
import { BOTH, placeRows, rowsOf, type Rows } from "./rows"
import { isThere, newSpot, radiusOf, spotsBefore, type Scene, type Spot } from "./scene"
import { brightness, linkedTo } from "./seen"
import { forgetWidths } from "./text"
import { isIn, type Node, type Topic, type Tree } from "./tree"

const { max, min } = Math

type Events = {
  /** Something was pressed, or the empty map. */
  pick: (node: Node | null) => void
  /** The person went so far away from what is open that it closes. */
  leave: () => void
  /** So many rows are below what can be seen now, and whether there are some above it. */
  more: (below: number, isAbove: boolean) => void
}

const GLIDE = 460
const FOLLOW = 130
/** How quickly something fades. */
const FADE = 80
/** The pointer has to rest for so long before the others fade for a topic. */
const REST = 130
const LINKED = 4
/** The buttons of the map are so wide. */
const TOOLS = 48
/** At both ends of rows that are longer than the window so much of them fades. */
export const FADED = 56
/** The memories get their names when somebody comes nearer: so much, and so much nearer than the whole map. */
const NEAR = 1.4
const NEARER = 1.3
/** Rows come nearer to each other rather than not all being there, but no more than so. */
const TIGHT = 0.86
/** And no larger than so where there is a lot of room. */
const GROWN = 1.3
const LARGE = 900
/** So much farther away than when it opened, and it closes. */
const AWAY = 0.7
/** Somebody types no more for so long, and the map goes to what was found: so near at most, and only if it is nearer. */
const TYPED = 400
const FOUND = { closest: 1.5, least: 1.25 }

/** What the camera points at while it shows what a search found. No topic has this name. */
const FINDS = "?"

export class MemoryMap {
  private tree: Tree | null = null
  private layout: Layout = { places: new Map(), sectors: new Map(), scale: 1, count: 0 }
  /** What the trees have in common that are shown one after the other. */
  private ground: { tree: Tree; wide: number; layout: Layout } | null = null
  private spots: Spot[] = []
  private byId = new Map<string, Spot>()
  private look: Look = AT_REST
  private ink: Ink = inkFor("dark", "#080910")
  private size: Size = { w: 0, h: 0 }
  private ratio = 1
  private free: Box = { x: 0, y: 0, w: 0, h: 0 }
  private covered: Box[] = []
  private isStill = false

  private camera: Camera = { x: 0, y: 0, k: 1 }
  private going: { from: Camera; to: Camera; start: number; time: number } | null = null
  /** When the spots began to move, or null when they stand. */
  private moving: number | null = null
  /** Where the person had moved the whole map to, before they opened something. */
  private before: Camera | null = null
  private isMoved = false
  /** What the camera was last pointed at, in which room, and what there was to see. */
  private aim: { at: string; room: string; window: string; shown: string | undefined } | null = null
  private opened = 1
  /** How much larger rows are than they have to be, in a large window. */
  private grown = 1

  private named = NEAR

  /** What a search found, once nobody types any more. */
  private found: ReadonlySet<string> | null = null
  private typing = 0

  private rows: Rows | null = null
  private stem = 0
  private more = ""
  private linked: { topic: Topic; shared: number }[] = []
  private pointed: Spot | null = null
  private pointedAt = 0
  private isByKeys = false
  private hint: Placed | null = null

  private asked = 0
  private last = 0
  private isNew = true
  private mustArrange = true
  private mustName = true
  /** After a flight to something else each name takes its best side, whatever it had before. */
  private areNamesNew = true
  private paint: CanvasRenderingContext2D

  constructor(
    private canvas: HTMLCanvasElement,
    private events: Events,
  ) {
    this.paint = canvas.getContext("2d")!
  }

  destroy() {
    cancelAnimationFrame(this.asked)
    clearTimeout(this.typing)
    this.tree = null
  }

  resize(w: number, h: number, ratio: number) {
    if (w === this.size.w && h === this.size.h && ratio === this.ratio) return
    const wasWide = this.wide
    this.size = { w, h }
    this.ratio = ratio
    this.canvas.width = Math.round(w * ratio)
    this.canvas.height = Math.round(h * ratio)
    if (this.wide !== wasWide && this.tree) this.layout = this.layOut(this.tree)
    this.arrangeSoon()
    // A canvas with a new size is empty. It must not stay so until the next picture.
    this.going = null
    if (this.tree && w && h) this.frame(performance.now())
  }

  /** A tree that has its ground in common with others gets the places of that. */
  private layOut(tree: Tree, before?: Layout): Layout {
    const { ground } = tree
    if (!ground) return layoutOf(tree, this.wide, before)
    if (this.ground?.tree !== ground.tree || this.ground.wide !== this.wide)
      this.ground = {
        tree: ground.tree,
        wide: this.wide,
        layout: layoutOf(ground.tree, this.wide, before, OPEN),
      }
    const { layout } = this.ground
    const own = [...tree.topics, ...tree.leaves].map(
      (node) => [node.id, layout.places.get(ground.seatOf(node))!] as const,
    )
    return { ...layout, places: new Map([...layout.places, ...own]) }
  }

  /** Where everything stands when nothing is in rows. */
  private get home() {
    return this.layout.places
  }

  /** Three maps: for a phone, for a window that is as high as wide, and for a wide one. */
  private get wide() {
    const { w, h } = this.size
    return w < h * 0.65 ? HIGH : w < h * 1.1 ? EVEN : WIDE
  }

  /** The part of it for rows: in a wide window their names go to both sides, and the buttons at the left need some. */
  private get room(): Box {
    const { x, y, w, h } = this.free
    const aside = w >= BOTH + TOOLS ? TOOLS : 0
    return { x: x + aside, y, w: w - aside, h }
  }

  /** The part of the map that nothing covers, and all that lies over it. */
  setFree(free: Box, covered: Box[]) {
    const is = JSON.stringify([free, covered])
    if (is === JSON.stringify([this.free, this.covered])) return
    this.free = free
    this.covered = covered
    this.arrangeSoon()
  }

  setInk(theme: Theme, ground: string) {
    this.ink = inkFor(theme, ground)
    for (const spot of this.spots) spot.colour = this.colourOf(spot.node)
    this.nameSoon()
  }

  setStill(isStill: boolean) {
    this.isStill = isStill
    this.draw()
  }

  setFontsReady() {
    forgetWidths()
    this.areNamesNew = true
    this.arrangeSoon()
  }

  setLook(look: Look) {
    if (look.lit !== this.look.lit) {
      clearTimeout(this.typing)
      if (!look.lit) this.found = null
      else {
        this.typing = window.setTimeout(() => {
          this.found = look.lit
          this.arrangeSoon()
        }, TYPED)
      }
    }
    this.look = look
    this.hint = null
    if (!this.isByKeys) this.pointed = null
    this.arrangeSoon()
  }

  show(tree: Tree) {
    if (tree === this.tree) return
    this.isNew = !this.tree?.leaves.length
    this.tree = tree
    if (this.size.w) this.layout = this.layOut(tree, this.isNew ? undefined : this.layout)
    const old = spotsBefore(this.byId, tree)
    const seated = new Map(this.spots.map((spot) => [spot.seat, spot]))
    this.byId = new Map()
    this.spots = []
    const add = (node: Node) => {
      const up = node.up ? this.byId.get(node.up.id)! : null
      const seat = tree.ground?.seatOf(node) ?? node.id
      const known = seated.get(seat) ?? old.get(node.id)
      const at = known?.at ?? (this.isNew ? (this.home.get(node.id) ?? { x: 0, y: 0 }) : { ...up!.at })
      const spot = newSpot(node, up, this.colourOf(node), at, known, seat)
      this.spots.push(spot)
      this.byId.set(node.id, spot)
    }
    tree.topics.forEach(add)
    tree.leaves.forEach(add)
    this.pointed = (this.pointed && this.byId.get(this.pointed.id)) ?? null
    this.arrangeSoon()
  }

  private colourOf = (node: Node): Rgb => {
    const place = node.kind === "topic" ? node.place : node.note.place
    return place.length ? sectionInk(place[0], this.ink) : this.ink.text
  }

  // Where everything goes

  private get open() {
    const { open } = this.look
    const node = open === null ? undefined : this.tree?.byId.get(open)
    return node?.kind === "topic" && node.up ? node : null
  }

  private arrangeSoon() {
    this.mustArrange = true
    this.nameSoon()
  }

  private nameSoon() {
    this.mustName = true
    this.draw()
  }

  private arrange(now: number) {
    this.mustArrange = false
    const { tree, open, room: free } = this
    if (!tree || !this.size.w) return
    if (!this.home.size) this.layout = this.layOut(tree)
    this.named = max(NEAR, this.whole().k * NEARER)
    this.linked = open ? linkedTo(open, tree.links).slice(0, LINKED) : []
    this.rows = null
    this.grown = 1
    let places = this.home
    if (open) {
      const linked = this.linked.map(({ topic }) => topic)
      const measure = (node: Node, room: number) => {
        const name = nameOf(this.scene, node, room)
        return { lines: name.lines, width: sizeOf(name).w }
      }
      const rankOf = ({ id }: Node) => this.byId.get(id)!.rank
      this.rows = rowsOf(open, linked, { w: free.w - 24, h: free.h - 24 }, measure, rankOf)
      this.stem = this.rows.stem
      const { w, h } = this.rows.box
      if (this.size.w >= LARGE) this.grown = max(1, min(GROWN, (free.w - 24) / w, (free.h - 20) / h))
      places = placeRows(this.rows, open, this.home.get(open.id)!, this.home)
    }
    let isMoving = false
    for (const spot of this.spots) {
      const to = places.get(spot.id)!
      const tidy = this.rows && open && spot.node.up && isIn(spot.node, open) && spot.node !== open ? 1 : 0
      if (to.x === spot.to.x && to.y === spot.to.y && tidy === spot.tidyTo) continue
      Object.assign(spot, { from: spot.at, to, tidyFrom: spot.tidy, tidyTo: tidy })
      isMoving = true
    }
    if (isMoving) {
      // Those that stood already begin where they are.
      for (const spot of this.spots) Object.assign(spot, { from: spot.at, tidyFrom: spot.tidy })
      this.moving = this.isStill || this.isNew ? -Infinity : now
    }
    this.lookAt(now, open)
    this.isNew = false
  }

  /** Points the camera at what is open, but only when that, or the room for it, is something else than before. */
  private lookAt(now: number, open: Topic | null) {
    const { free, size, rows, home } = this
    const found = this.aimAtFound()
    const at = open?.id ?? (found ? FINDS : "")
    const room = JSON.stringify([free, size])
    const shown = JSON.stringify(rows?.box ?? found ?? boxOf([...home.values()]))
    const was = this.aim
    const window = JSON.stringify(size)
    this.aim = { at, room, window, shown }
    if (was?.at === at && was.room === room && was.shown === shown) return this.showChosen()
    const isElsewhere = was?.at !== at
    const isSameRoom = was?.room === room
    // Whoever changes the size of the window sees the same all the time.
    const time = isElsewhere || was?.window === window ? GLIDE : 0
    this.areNamesNew ||= isElsewhere || !isSameRoom
    if (was?.at === "" && at && this.isMoved) this.before = this.aimed
    if (found && !open) {
      this.isMoved = false
      return this.go(found, now, time)
    }
    if (!open || !rows) {
      const { aimed } = this
      const isKept = this.isMoved || (isSameRoom && this.showsAll(aimed))
      const back = isElsewhere ? this.before : isKept ? aimed : null
      if (isElsewhere) this.isMoved = back !== null
      this.before = null
      return this.go(back ?? this.whole(), now, time)
    }
    // Somebody who went down the rows stays there when something changes in them.
    this.isMoved &&= !isElsewhere && isSameRoom
    const to = this.aimAt(rows, open)
    this.opened = to.k
    this.go(this.isMoved ? this.held(this.aimed) : to, now, time)
    this.showChosen()
  }

  private whole() {
    const points = this.spots.length > 1 ? [...this.home.values()] : [{ x: 0, y: 0 }]
    return wholeOf(points, this.free, this.size)
  }

  /** A map that grew a little and is still seen as a whole does not move. */
  private showsAll({ k, ...camera }: Camera) {
    const { free, size, home } = this
    const box = boxOf([...home.values()])
    const { x, y } = onScreen({ ...camera, k }, size, box)
    const [right, bottom] = [x + box.w * k, y + box.h * k]
    const isIn = x > free.x && y > free.y && right < free.x + free.w && bottom < free.y + free.h
    return isIn && k > this.whole().k * 0.8
  }

  /** Where there is room for the names of all that was found, if that is much nearer than the whole map. */
  private aimAtFound() {
    const { found, home, free, size } = this
    const points = [...(found ?? [])].flatMap((id) => home.get(id) ?? [])
    if (!points.length) return null
    const edge = { w: min(200, free.w * 0.26), h: min(90, free.h * 0.16) }
    const to = fit(boxOf(points), free, size, edge, FOUND.closest)
    return to.k > this.whole().k * FOUND.least ? to : null
  }

  private aimAt({ box }: Rows, open: Topic): Camera {
    const { room: free, size } = this
    const k = this.grown > 1 ? this.grown : min(1, max(TIGHT, (free.h - 20) / box.h))
    const at = this.home.get(open.id)!
    const x = at.x + box.x + box.w / 2
    const isTall = box.h * k > free.h - 20
    const y = at.y + (isTall ? box.y + (free.h / 2 - 10) / k : box.y + box.h / 2)
    return centred({ x, y }, free, size, k)
  }

  /** Brings the row of the chosen memory into view, if it is not. */
  private showChosen() {
    const spot = this.look.chosen && this.byId.get(this.look.chosen)
    if (this.rows && spot) this.reveal(spot)
  }

  private reveal(spot: Spot) {
    const { free, size } = this
    const camera = this.going?.to ?? this.camera
    const { y } = onScreen(camera, size, spot.to)
    const [top, bottom] = [free.y + 40, free.y + free.h - 40]
    if (y < top) this.go(panned(camera, 0, top - y), performance.now(), GLIDE)
    else if (y > bottom) this.go(panned(camera, 0, bottom - y), performance.now(), GLIDE)
  }

  private go(to: Camera, now: number, time: number) {
    if (this.isStill || !time || this.isNew) {
      this.camera = to
      this.going = null
    } else this.going = { from: this.camera, to, start: now, time }
    this.nameSoon()
  }

  // What a person does

  /** The camera as it is, or as it will be in a moment. */
  private get aimed() {
    return this.going?.to ?? this.camera
  }

  pan(dx: number, dy: number) {
    this.camera = this.held(panned(this.aimed, dx, dy))
    this.going = null
    this.isMoved = true
    this.pointed = null
    this.nameSoon()
  }

  zoom(factor: number, at?: Point) {
    const { free, size } = this
    const middle = at ?? { x: free.x + free.w / 2, y: free.y + free.h / 2 }
    let to = zoomed(this.aimed, factor, size, middle)
    if (this.rows && to.k < this.opened * AWAY) return this.events.leave()
    if (this.rows) to = this.held(to.k > 1.6 ? { ...this.aimed } : to)
    this.isMoved = true
    this.pointed = null
    this.go(to, performance.now(), FOLLOW)
  }

  /** The wheel zooms, but goes through rows that are longer than the window. */
  wheel(dx: number, dy: number, at: Point) {
    if (this.rows && this.rows.box.h * this.aimed.k > this.free.h) return this.pan(-dx, -dy)
    this.zoom(Math.exp(-dy * 0.0018), at)
  }

  /** To the rows that had no room. */
  showMore() {
    const to = panned(this.aimed, 0, -this.free.h * 0.75)
    this.isMoved = true
    this.go(this.held(to), performance.now(), GLIDE)
  }

  /** How many rows are farther down than the window goes. Half a row says enough by itself. */
  private countMore() {
    const { rows, free, size, aimed } = this
    const end = free.y + free.h - FADED
    const all = [...(rows?.rows.keys() ?? [])].map((id) => onScreen(aimed, size, this.byId.get(id)!.to).y)
    const below = all.filter((y) => y > end).length
    const isAbove = all.some((y) => y < free.y)
    const more = `${below} ${isAbove}`
    if (more !== this.more) this.events.more(below, isAbove)
    this.more = more
  }

  /** Rows do not leave the window. */
  private held(camera: Camera): Camera {
    const { rows, open, room: free, size } = this
    if (!rows || !open) return camera
    const at = this.home.get(open.id)!
    const { k } = camera
    const [x, y] = [
      camera.x + (free.x + free.w / 2 - size.w / 2) / k,
      camera.y + (free.y + free.h / 2 - size.h / 2) / k,
    ]
    const hold = (value: number, from: number, length: number, room: number) => {
      const spare = max(0, length - room / k) / 2 + 20
      const middle = from + length / 2
      return min(middle + spare, max(middle - spare, value))
    }
    const to = {
      x: hold(x, at.x + rows.box.x, rows.box.w, free.w),
      y: hold(y, at.y + rows.box.y, rows.box.h, free.h),
    }
    return centred(to, free, size, k)
  }

  /** Everything again. */
  fit() {
    if (this.look.open) return this.events.leave()
    this.isMoved = false
    this.areNamesNew = true
    this.go(this.whole(), performance.now(), GLIDE)
  }

  hover(at: Point | null) {
    const id = at && pick(this.targets(), at)
    this.isByKeys = false
    this.point(id ? this.byId.get(id)! : null)
  }

  private point(spot: Spot | null) {
    if (spot === this.pointed) return
    this.pointed = spot
    this.pointedAt = performance.now()
    this.hint = null
    this.canvas.style.cursor = spot ? "pointer" : ""
    this.nameSoon()
  }

  press(at: Point, isFinger: boolean) {
    const id = pick(this.targets(), at, isFinger ? REACH.coarse : REACH.fine)
    this.events.pick(id ? this.tree!.byId.get(id)! : null)
  }

  private targets() {
    const { scene } = this
    return this.spots.filter((spot) => isThere(scene, spot) && spot.wanted > 0.15)
  }

  // With the arrow keys

  /** Where the keys begin: at what is open. */
  start(): Node | null {
    const { chosen, open, best } = this.look
    const id = best ?? chosen ?? open ?? this.tree?.root.id
    return this.stand(id ? this.byId.get(id) : undefined)
  }

  step(way: Way): Node | null {
    if (!this.pointed) return this.start()
    // A quick press counts from where everything will be in a moment.
    if (this.mustArrange) this.arrange(performance.now())
    const from = this.pointed
    const { open, rows } = this
    const { lit, changes } = this.look
    const all = this.targets().filter(({ node, id }) => {
      if (lit) return lit.has(id) || !node.up
      if (changes?.has(id)) return true
      if (rows) return rows.rows.has(id) || rows.above.has(id) || rows.below.has(id) || node === open
      return node.kind === "topic"
    })
    const at = ({ id, to }: Spot) => ({ id, ...onScreen(this.aimed, this.size, to) })
    const found = next(all.map(at), at(from), way)
    return this.stand(found ? this.byId.get(found.id) : from)
  }

  private stand(spot: Spot | undefined) {
    if (!spot) return null
    this.isByKeys = true
    this.point(spot)
    this.reveal(spot)
    return spot.node
  }

  get standsAt() {
    return this.isByKeys ? (this.pointed?.node ?? null) : null
  }

  leaveKeys() {
    if (this.isByKeys) this.point(null)
    this.isByKeys = false
  }

  // Drawing

  private draw() {
    this.asked ||= requestAnimationFrame((now) => {
      this.asked = 0
      this.frame(now)
    })
  }

  /** The map as it is now, for the names and the drawing. */
  private get scene(): Scene {
    const { spots, byId, look, open, rows, grown, stem, linked, ink, size, covered, camera, aimed, named } =
      this
    const { pointed, isByKeys, isStill } = this
    const rests = pointed !== null && performance.now() - this.pointedAt >= REST
    return {
      tree: this.tree!,
      ...{ spots, byId, look, open, rows, grown, stem, linked, ink, size, covered, camera, aimed, named },
      ...{ pointed, rests, isByKeys, isStill },
    }
  }

  private frame(now: number) {
    if (!this.tree || !this.size.w) return
    if (this.mustArrange) this.arrange(now)
    const time = min(50, now - this.last || 16)
    this.last = now
    const part = this.isStill ? 1 : 1 - Math.exp(-time / FADE)
    const isMoving = this.move(now)
    const isFading = this.fade(part)
    const { scene, pointed } = this
    if (this.mustName) nameAll(scene, this.areNamesNew)
    if (this.mustName) this.countMore()
    if (this.mustName || !this.hint) this.hint = pointed && placeHint(scene, pointed)
    this.mustName = this.areNamesNew = false
    this.toScreen()
    const areNamesFading = fadeNames(scene, this.hint, part)
    this.paint.setTransform(this.ratio, 0, 0, this.ratio, 0, 0)
    drawMap(this.paint, scene, this.hint)
    if (isMoving || isFading || areNamesFading) this.draw()
    else this.last = 0
  }

  /** One step on the way to where things belong. */
  private move(now: number) {
    if (this.going) {
      const { from, to, start, time } = this.going
      const part = max(0, min(1, (now - start) / time))
      this.camera = glide(from, to, eased(part))
      if (part === 1) this.going = null
    }
    if (this.moving !== null) {
      const part = max(0, min(1, (now - this.moving) / GLIDE))
      const by = eased(part)
      for (const spot of this.spots) {
        const { from, to } = spot
        spot.at = part === 1 ? to : { x: from.x + (to.x - from.x) * by, y: from.y + (to.y - from.y) * by }
        spot.tidy = part === 1 ? spot.tidyTo : spot.tidyFrom + (spot.tidyTo - spot.tidyFrom) * by
      }
      if (part === 1) this.moving = null
    }
    return this.going !== null || this.moving !== null
  }

  private fade(part: number) {
    const { pointed, rests } = this.scene
    const how = brightness(this.tree!, this.look, {
      pointed: rests ? pointed!.node : null,
      below: new Set(this.linked.map(({ topic }) => topic)),
    })
    let more = pointed !== null && !rests
    for (const spot of this.spots) {
      spot.wanted = how(spot.node)
      const left = spot.wanted - spot.seen
      const isNearly = Math.abs(left) < 0.012
      spot.seen = isNearly ? spot.wanted : spot.seen + left * part
      more ||= !isNearly
    }
    return more
  }

  /** From the map to the screen. */
  private toScreen() {
    const { camera, size } = this
    for (const spot of this.spots) {
      const { x, y } = onScreen(camera, size, spot.at)
      spot.x = x
      spot.y = y
      spot.r = radiusOf(spot.node, camera.k)
    }
  }
}
