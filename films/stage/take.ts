// A take of a real screen with captions. It begins with the whole window, moves closer to the terminal, and then to the
// small window alone.

import { Captions, captionTime, element, GLIDE, HEIGHT, HOLD, Strip, WIDTH, type Film } from "./parts"
import { filmOf, POINTER, Reel, type Recorded } from "./recording"
import { Night } from "./sky"
import { between, during } from "./time"

/** What a take shows, one thing after another. The times are those of the reel. */
export class Take {
  readonly reel = new Reel()
  readonly captions: { text: string; at: number }[] = []
  /** The key frames. One of them is the poster: the last, if none is named. */
  readonly moments: number[] = []
  poster?: number
  /** From when to when only the small window is seen. */
  near: [number, number] = [Infinity, Infinity]
  /** When the pointer goes off the button that it pressed, and where to. */
  leaves?: { at: number; to: [number, number] }

  constructor(
    readonly title: string,
    readonly small: string,
  ) {}

  play(from: number, to: number) {
    this.reel.play(from, to)
    return this
  }

  /** A new caption. The picture stays until it could be read, and these words too. */
  say(text: string, ...words: string[]) {
    this.captions.push({ text, at: this.reel.length })
    this.reel.stay(captionTime([text, ...words].join(" ")))
    return this
  }

  /** The first caption. It stays while the sentence is typed and read, so nothing waits for it. */
  begin(text: string) {
    this.captions.push({ text, at: 0 })
    this.reel.stay(1500)
    return this
  }

  read(...words: string[]) {
    this.reel.read(...words)
    return this
  }

  closer() {
    this.near[0] = this.reel.length
    this.reel.stay(NEARER)
    return this
  }

  wider() {
    this.near[1] = this.reel.length
    return this
  }

  leave(to: [number, number]) {
    this.leaves = { at: this.reel.length, to }
    return this
  }

  /** This is a key frame. */
  key(use?: "poster") {
    this.moments.push(this.reel.length - 50)
    if (use) this.poster = this.moments.length - 1
    return this
  }
}

/** `card` is where the small window was, in points of the picture. */
export type Log = Pick<Recorded, "pointer"> & {
  marks: Record<string, number>
  card: Box
  notes: { text: string }[]
}

type Box = [x: number, y: number, width: number, height: number]

const NEARER = 1300
/** Dots of the picture for each point of the screen. */
const DENSITY = 2
/** The window in the picture, and the part of it where the terminal and the small window are. No line is cut in half. */
const WHOLE: Box = [0, 0, 2000, 1360]
const PART: Box = [604, 450, 1396, 756]
/** Where they are on the stage. */
const SMALL: Box = [(WIDTH - 1000) / 2, 176, 1000, 680]
const LARGE: Box = [80, 176, 1280, (1280 / 1396) * 756]
/** How much larger than on the screen the small window is when it is alone, and how round its corners are. */
const CLOSE = 2.2
const ROUND = 17

const mix = (from: Box, to: Box, part: number) => from.map((value, i) => between(value, to[i], part)) as Box

export function take(stage: HTMLElement, log: Log, about: Take): Film {
  const { title, small, reel, captions, near, leaves } = about
  const behind = stage.appendChild(document.createElement("canvas"))
  const above = stage.appendChild(document.createElement("canvas"))
  const night = new Night(behind, above, WIDTH, HEIGHT)
  const strip = new Strip(title, small)
  stage.append(strip.root)
  const page = strip.page(null, strip.begin)
  const start = strip.begin + GLIDE * 0.6
  const [x, y, width, height] = log.card
  const card: Box = [x * DENSITY, y * DENSITY, width * DENSITY, height * DENSITY]
  const alone: Box = [(WIDTH - width * CLOSE) / 2, 184, width * CLOSE, height * CLOSE]
  const lines = new Captions(
    page,
    captions.map(({ text, at }) => ({ text, from: start + at })),
  )
  const view = page.appendChild(element("div", "view"))
  const name = filmOf(stage)
  const picture = view.appendChild(document.createElement("img"))
  const hand = view.appendChild(element("div", "pointer"))
  hand.innerHTML = POINTER
  // It lies on the words until it is needed.
  const [restX, restY] = log.pointer[0]
  const sets = log.pointer.findIndex(([x, y]) => x !== restX || y !== restY)

  const draw = async (now: number) => {
    strip.draw(now)
    lines.draw(now)
    night.draw([WIDTH / 2, 510], [], [])
    const closer = during(now, strip.begin + GLIDE * 0.8, 1300)
    const [from, to] = near
    const only = during(now, start + from, NEARER) - during(now, start + to, NEARER)
    const [left, top, wide, high] = mix(mix(SMALL, LARGE, closer), alone, only)
    Object.assign(view.style, { left: `${left}px`, top: `${top}px`, width: `${wide}px`, height: `${high}px` })
    view.style.borderRadius = `${between(between(16, 24, closer), ROUND * CLOSE, only)}px`
    const [x, y, part] = mix(mix(WHOLE, PART, closer), card, only)
    const scale = wide / part
    picture.style.transform = `scale(${scale}) translate(${-x}px, ${-y}px)`
    const frame = reel.frame(now - start)
    const [right, down, pressed] = log.pointer[frame]
    hand.style.visibility = sets >= 0 && frame >= sets ? "visible" : "hidden"
    const gone = leaves ? during(now, start + leaves.at, 700) : 0
    const [handX, handY] = [between(right, leaves?.to[0] ?? 0, gone), between(down, leaves?.to[1] ?? 0, gone)]
    hand.style.translate = `${(handX * DENSITY - x) * scale}px ${(handY * DENSITY - y) * scale}px`
    hand.style.scale = `${scale * 0.9 * (1 - 0.12 * pressed)}`
    const address = `/frames/${name}/${frame}.png`
    if (picture.getAttribute("src") === address) return
    picture.src = address
    await picture.decode()
  }
  const seen = about.moments.map((moment) => start + moment)
  return {
    length: start + reel.length + HOLD,
    enters: strip.enters,
    poster: seen.at(about.poster ?? -1)!,
    moments: [strip.begin / 2, ...seen],
    draw,
  }
}
