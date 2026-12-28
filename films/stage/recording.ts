// Pictures of a real window with a pointer above them. Some stay for a while, so that their words can be read.

import { element } from "./parts"
import { clamp, during, reading } from "./time"

export const FRAME = 1000 / 60
export const POINTER = `<svg viewBox="0 0 24 24"><path d="M5 2.5v17l4.3-4 2.7 6 2.9-1.3-2.7-5.9h6z"/></svg>`

/** The film that something on the stage belongs to. */
export const filmOf = (part: Element) => part.closest<HTMLElement>("[data-film]")!.dataset.film!

/** Which picture is shown when: runs of pictures as fast as they were, and between them one that stays. */
export class Reel {
  length = 0
  private parts: { begin: number; end: number; from: number; to: number }[] = []

  play(from: number, to: number) {
    return this.add(from, to, (to - from) * FRAME)
  }

  stay(time: number) {
    const last = this.parts.at(-1)!.to
    return this.add(last, last, time)
  }

  /** Stays until these words can be read. */
  read(...words: string[]) {
    return this.stay(reading(...words))
  }

  frame(now: number) {
    const { begin, end, from, to } = this.parts.find((part) => now < part.end) ?? this.parts.at(-1)!
    return Math.round(from + clamp((now - begin) / (end - begin || 1)) * (to - from))
  }

  private add(from: number, to: number, time: number) {
    this.parts.push({ begin: this.length, end: this.length + time, from, to })
    this.length += time
    return this
  }
}

/** The real window, filmed frame by frame by `window.mjs`. */
export type Recorded = {
  /** Its size in the film. */
  width: number
  height: number
  /** Where the pointer is in each frame, and whether it is pressed. */
  pointer: [number, number, number][]
  /** The frames at which something new begins. */
  steps: number[]
  /** The words that have to be read before the film goes on, and the frame that shows them. */
  reads: { at: number; words: string }[]
}

/** `before` is how long the picture stays where a step begins, so that its caption can be read. */
type Part = { begin: number; from?: number; to?: number; height?: number; windows?: number; before: number[] }

export class Recording {
  readonly end: number
  private reel = new Reel()
  private begins = new Map<number, number>()
  private pictures: HTMLImageElement[]
  private hand = element("div", "pointer")
  private name: string
  private begin: number

  constructor(
    page: HTMLElement,
    private log: Recorded,
    { begin, from = 0, to = log.pointer.length - 1, height = log.height, windows = 1, before }: Part,
  ) {
    this.begin = begin
    this.pictures = Array.from({ length: windows }, () => {
      const picture = document.createElement("img")
      picture.className = "picture"
      picture.width = log.width
      picture.height = height
      return picture
    })
    this.hand.innerHTML = POINTER
    this.name = filmOf(page)
    page.append(...this.pictures, this.hand)

    const steps = [from, ...log.steps.filter((step) => step > from && step <= to)]
    const reads = log.reads.filter(({ at }) => at >= from && at <= to)
    let last = from
    for (const at of [...new Set([...steps, ...reads.map((read) => read.at)])].sort((a, b) => a - b)) {
      this.reel.play(last, at)
      last = at
      if (steps.includes(at)) {
        this.begins.set(at, begin + this.reel.length)
        this.reel.stay(before[steps.indexOf(at)] ?? 0)
      }
      // Right after a caption the eyes are there already, and the words take only as long as they are.
      const known = steps.some((step) => at - step >= 0 && at - step <= 30 && step !== to) ? reading("") : 0
      for (const { words } of reads.filter((read) => read.at === at)) this.reel.stay(reading(words) - known)
    }
    this.reel.play(last, to)
    this.end = begin + this.reel.length
  }

  /** When a step begins. */
  time(step: number) {
    return this.begins.get(step)!
  }

  async draw(now: number) {
    const frame = this.reel.frame(now - this.begin)
    const [x, y, down] = this.log.pointer[frame]
    const [first] = this.pictures
    this.hand.style.translate = `${first.offsetLeft + x}px ${first.offsetTop + y}px`
    this.hand.style.scale = `${1 - 0.12 * down}`
    this.hand.style.opacity = `${during(now, this.begin + 200, 400)}`
    const show = async (picture: HTMLImageElement, window: number) => {
      const address = `/frames/${this.name}/${frame}-${window}.png`
      if (picture.getAttribute("src") === address) return
      picture.src = address
      await picture.decode()
    }
    await Promise.all(this.pictures.map(show))
  }
}
