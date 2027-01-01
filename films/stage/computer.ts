// A computer on the stage: the real window of Vixi Memory, and how near the film looks at it.

import type { Note, NoteStory, State } from "../../web/src/api/types"
import { element, HEIGHT, WIDTH } from "./parts"
import type { Point } from "./sky"
import { between, during } from "./time"
import type { Shown } from "./window"

/** How large the window is for itself. */
export const WINDOW = { w: 800, h: 500 }

/** The box on the stage, how much larger the window is in it, and which point of the window is in its corner. */
export type View = {
  x: number
  y: number
  w: number
  h: number
  near: number
  left: number
  top: number
  frame: number
}
export const FULL: View = {
  x: 0,
  y: 0,
  w: WIDTH,
  h: HEIGHT,
  near: WIDTH / WINDOW.w,
  left: 0,
  top: 0,
  frame: 0,
}

const TICK = 1000 / 60

export class Computer {
  readonly root = element("div", "computer")
  private frame = document.createElement("iframe")
  private label: HTMLElement
  private views: { at: number; length: number; view: View }[] = []
  /** While the map moves, its time goes slower: so much of it in so long. */
  private slow: { at: number; length: number; time: number }[] = []
  private time = 0

  constructor(
    stage: HTMLElement,
    name: string,
    private state: State,
  ) {
    this.label = element("h3", "name-of-it", name)
    this.root.append(this.frame)
    stage.append(this.root, this.label)
  }

  async open(at: number, notes: Note[]) {
    const { frame } = this
    Object.assign(frame, {
      state: this.state,
      width: WINDOW.w,
      height: WINDOW.h,
      src: `window.html?at=${at}`,
    })
    await new Promise((done) => (frame.onload = done))
    const end = performance.now() + 10_000
    const wait = async (is: () => unknown) => {
      while (!is()) {
        if (performance.now() > end) throw new Error("The window did not open")
        await new Promise((done) => setTimeout(done, 20))
        await this.shown?.run(TICK)
      }
    }
    await wait(() => this.shown)
    this.shown.know(notes)
    await frame.contentDocument!.fonts.ready
    await wait(() => this.shown.map)
    for (let i = 0; i < 150; i++) await this.shown.run(TICK)
  }

  get shown(): Shown {
    return this.frame.contentWindow!.shown
  }

  know(notes: Note[], story?: NoteStory) {
    this.shown.know(notes, story)
  }

  /** Opens an address of the window, such as the whole map. */
  go(to: string) {
    const window = this.frame.contentWindow! as Window & typeof globalThis
    window.history.pushState({ depth: 1 }, "", to)
    window.dispatchEvent(new window.PopStateEvent("popstate"))
  }

  press(id: string) {
    const { x, y } = this.shown.where(id)
    this.shown.map.press({ x, y }, false)
  }

  find(selector: string) {
    const found = this.frame.contentDocument!.querySelector<HTMLElement>(selector)
    if (!found) throw new Error(`The window has no ${selector}`)
    return found
  }

  look(at: number, view: View, length = 1600) {
    this.views.push({ at, length, view })
  }

  /** What the map does in `time` of its own takes `length` here, and begins and ends gently. */
  slowly(at: number, time: number, length: number) {
    // A little before, because the step in which it begins has begun already, and would be a jump at full speed.
    this.slow.push({ at: at - TICK - 1, time: time + 2, length })
  }

  private view(now: number): View {
    return this.views.reduce((view, { at, length, view: to }) => {
      const part = during(now, at, length || 1)
      const mixed = Object.entries(to).map(([key, value]) => [key, between(view[key as keyof View], value, part)])
      // Nearer and farther feels even only as a factor.
      return { ...Object.fromEntries(mixed), near: view.near * (to.near / view.near) ** part } as View
    }, this.views[0].view)
  }

  /** From the window to the stage. */
  toStage({ x, y }: Point, now: number): Point {
    const { x: left, y: top, near, left: from, top: above } = this.view(now)
    return { x: left + (x - from) * near, y: top + (y - above) * near }
  }

  where(id: string, now: number) {
    const spot = this.shown.where(id)
    return { ...this.toStage(spot, now), r: spot.r * this.view(now).near }
  }

  /** The time of the window at this time of the film. */
  private timeAt(now: number) {
    let time = now
    for (const { at, time: own, length } of this.slow) {
      // The map goes quickly at first and softly at the end. Here it begins softly too.
      const part = 1 - Math.cbrt(1 - during(now, at, length))
      time += own * part - Math.min(length, Math.max(0, now - at))
    }
    return time
  }

  /** Plays the window up to this time. */
  async play(now: number) {
    const next = this.timeAt(now)
    await this.shown.run(Math.max(0, next - this.time))
    this.time = next
  }

  draw(now: number) {
    const { x, y, w, h, near, left, top, frame } = this.view(now)
    Object.assign(this.root.style, { left: `${x}px`, top: `${y}px`, width: `${w}px`, height: `${h}px` })
    this.root.style.visibility = x >= WIDTH ? "hidden" : ""
    this.root.style.setProperty("--frame", `${frame}`)
    this.frame.style.transform = `scale(${near}) translate(${-left}px, ${-top}px)`
    Object.assign(this.label.style, { left: `${x + 4}px`, top: `${y - 50}px`, opacity: `${frame}` })
  }
}
