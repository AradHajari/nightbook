// The real window of Vixi Memory, as a part of the stage. The film gives it the time and what the program answers, which
// is what the real program answered when the film was played.

import { isStill, run, settle } from "./clock"
import { travelBy } from "../../web/src/api/client"
import type { Transport } from "../../web/src/api/transport"
import type { Note, NoteStory, State } from "../../web/src/api/types"
import { MemoryMap } from "../../web/src/map/map"
import "./window.css"

/** What the window and the film have in common. */
export type Shown = {
  run: (step: number) => Promise<void>
  isStill: () => boolean
  /** What the program knows from now on. */
  know: (notes: Note[], story?: NoteStory) => void
  /** Lets the browser measure a map that is new on the page. */
  measure: () => Promise<void>
  map: MemoryMap
  /** Where a topic or a memory is now, in the window. */
  where: (id: string) => { x: number; y: number; r: number }
  /** The map keeps clear of so much at its left, as it does for what is open at its right. */
  cover: (width: number) => Promise<void>
  /** What is open at the right goes out of the picture, before it is closed. */
  leave: () => void
  /** Goes so near, and puts this topic or memory there. */
  aim: (id: string, near: number, x: number, y: number) => void
}

declare global {
  interface Window {
    shown: Shown
    state: State
  }
}

const drawn = () => new Promise((done) => window.frameElement!.ownerDocument.defaultView!.requestAnimationFrame(done))

let notes: Note[] = []
let story: NoteStory | undefined
let tell: Parameters<Transport["changes"]>[0] = () => {}

travelBy({
  async request(method, path, body) {
    if (path === "/api/state") return window.state
    if (path === "/api/map") return { notes }
    if (path.startsWith("/api/notes/")) return story
    if (method === "POST" && path === "/api/marks") {
      for (const { id, field, on } of (body as { marks: { id: string; field: "confirmed"; on: boolean }[] }).marks)
        notes = notes.map((note) => (note.id === id ? { ...note, [field]: on } : note))
      return { hid: [] }
    }
    return null
  },
  changes(changed, onLink) {
    tell = changed
    onLink(null)
    return () => {}
  },
})

// The map tells nobody where things are, so the film looks into it.
type Spot = {
  x: number
  y: number
  r: number
  to: { x: number; y: number }
  tidyFrom: number
  tidyTo: number
} & {
  said: { seen: number } | null
}
type Inside = {
  byId: Map<string, Spot>
  camera: { x: number; y: number; k: number }
  going: { to: Inside["camera"] } | null
  size: { w: number; h: number }
  isNew: boolean
  /** When it drew last, or 0, and since when things are on their way. */
  last: number
  moving: number | null
  frame: (now: number) => void
}
const GLIDE = 460
/** What is on its way to its place for the first time. */
let grows: string[] = []
const show = MemoryMap.prototype.show
MemoryMap.prototype.show = function (tree) {
  const old = window.shown.map && inside()
  window.shown.map = this
  const map = inside()
  // The map of the first memories takes the place of an empty one, and everything would stand there at once. In the film
  // it begins where the empty one was, and all of it grows out of the person, for the eye to follow.
  const isFirst = old && old !== map
  if (isFirst) Object.assign(map, { byId: old.byId, camera: old.camera })
  show.call(this, tree)
  if (isFirst) map.isNew = false
  // One that takes over a dot has the name of the old one at first.
  grows = [...map.byId].filter(([, { said }]) => !said).map(([id]) => id)
}

const played = MemoryMap.prototype as unknown as Inside
const { frame } = played
played.frame = function (now) {
  // Its first step is a long one, which nobody sees in the window. Here time may go slowly, and it would be a jump.
  if (!this.last || now <= this.last) this.last = now - 0.001
  // While much is on its way at once, the names lie on each other. Here they come when there is room for them.
  if (this.moving !== null) {
    const part = Math.min(1, Math.max(0, (now - this.moving) / GLIDE))
    const way = 1 - (1 - part) ** 3
    for (const [id, { said, tidyFrom, tidyTo }] of this.byId) {
      const most = tidyFrom < tidyTo || grows.includes(id) ? way ** 5 : tidyFrom > tidyTo ? (1 - way) ** 5 : 1
      if (said) said.seen = Math.min(said.seen, most)
    }
  }
  frame.call(this, now)
  if (this.moving === null) grows = []
}
const inside = () => window.shown.map as unknown as Inside

window.shown = {
  run,
  isStill,
  know(next, about) {
    notes = next
    story = about ?? story
    tell("memory")
  },
  async measure() {
    for (let i = 0; i < 2; i++) await run(1000 / 60)
    await drawn()
    await drawn()
  },
  map: null!,
  where: (id) => inside().byId.get(id)!,
  async cover(width) {
    const known = document.querySelector<HTMLElement>(".cover")
    const cover = known ?? document.createElement("div")
    cover.className = "cover"
    cover.dataset.covers = ""
    cover.style.width = `${width}px`
    if (!known) {
      document.querySelector(".frame")!.append(cover)
      // The map measures what lies over it when it is drawn anew, and follows it from then on.
      notes = [...notes]
      tell("memory")
      for (let i = 0; i < 90; i++) await run(1000 / 60)
    }
    // The browser says with its next picture that it is larger or smaller.
    await drawn()
    await drawn()
  },
  leave: () => document.querySelector(".panel")!.classList.add("leaves"),
  aim(id, near, x, y) {
    const { byId, size, going, camera: now } = inside()
    // Where it is going already counts, as it does for the map.
    const camera = going?.to ?? now
    const { to } = byId.get(id)!
    const from = {
      x: (to.x - camera.x) * camera.k + size.w / 2,
      y: (to.y - camera.y) * camera.k + size.h / 2,
    }
    // What is under the point that is zoomed at stays there, so this one brings the other to its place.
    const by = near / camera.k
    window.shown.map.zoom(by, { x: (x - by * from.x) / (1 - by), y: (y - by * from.y) / (1 - by) })
  },
}

// It is a window of its own, also in a frame, and nobody has to sign in.
Object.assign(window, {
  parent: window,
  state: (window.frameElement as HTMLElement & { state: State }).state,
})
// So near as the film looks at it, its lines are still sharp.
Object.defineProperty(window, "devicePixelRatio", { value: devicePixelRatio * 2.6 })
sessionStorage.setItem("vixi-memory.token", "film")
void settle().then(() => import("../../web/src/main"))
