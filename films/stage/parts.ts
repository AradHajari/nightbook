// What stands on the stage beside the window: captions, terminals, and the pointer.

import { during, reading } from "./time"

export const [WIDTH, HEIGHT] = [1440, 900]
/** A new caption pushes the last one up. */
const PUSH = 900

export function element(kind: string, name = "", text = "") {
  const made = document.createElement(kind)
  made.className = name
  made.textContent = text
  return made
}

export const LOGO = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M6.3 7.3l4.5 9.2M17.9 7l-4.6 9.4"/>
<circle cx="5" cy="5" r="2.4"/><circle cx="12" cy="19" r="2.4"/><circle cx="19" cy="5" r="1.7"/></svg>`
const POINTER = `<svg viewBox="0 0 24 24"><path d="M5 2.5v17l4.3-4 2.7 6 2.9-1.3-2.7-5.9h6z"/></svg>`

/** One line over the picture. The next one pushes the last one up. */
export class Captions {
  readonly all: { text: string; from: number; line: HTMLElement }[] = []
  private root = element("div", "captions")
  private end = Infinity

  constructor(stage: HTMLElement) {
    stage.append(this.root)
  }

  /** Answers when it can have been read. */
  say(text: string, from: number) {
    const line = this.root.appendChild(element("h2", "caption"))
    line.append(element("b", "", `${this.all.length + 1}`), text)
    this.all.push({ text, from, line })
    return from + PUSH + reading(text)
  }

  /** The last one goes up, and none comes after it. */
  leave(at: number) {
    this.end = at
  }

  draw(now: number) {
    const gone = [...this.all.map(({ from }) => from), this.end].reduce((sum, at) => sum + during(now, at, PUSH), 0)
    this.all.forEach(({ line }, i) => (line.style.transform = `translateY(${(i + 1 - gone) * 100}%)`))
  }
}

/** How long a letter takes to type. */
const LETTER = 45
/** How quickly the terminal moves up when it is full. */
const SCROLL = 500

type Line = {
  root: HTMLElement
  from: number
  typed?: { letters: HTMLElement[]; from: number; until: number }
}

/** A terminal in which an agent works. Its lines come one after the other. */
export class Terminal {
  readonly root = element("section", "terminal")
  private body = element("div", "lines")
  private lines: Line[] = []
  private moves: { at: number; x: number; y: number; length: number }[] = []

  constructor(
    stage: HTMLElement,
    name: string,
    small: string,
    private prompt = "❯",
  ) {
    const header = this.root.appendChild(element("header"))
    header.append(element("i"), element("i"), element("i"), element("b", "", name), element("small", "", small))
    this.root.append(this.body)
    stage.append(this.root)
  }

  /** Where it stands from then on, as how far it is from its place. Where it begins it stands at once. */
  move(at: number, x: number, y: number, length = 1400) {
    // The first one says where it stands from the start, also in the first picture.
    this.moves.push(this.moves.length ? { at, x, y, length } : { at: -1, x, y, length: 0 })
  }

  /** Somebody types this, and it can be read before the Enter key. Answers when that is pressed. */
  type(text: string, from: number, hurry = 0.5) {
    const root = this.line("typed", from)
    root.append(element("i", "", this.prompt))
    const words = root.appendChild(element("span"))
    const letters = [...text].map((letter) => words.appendChild(element("span", "", letter)))
    const typing = letters.length * LETTER
    const until = from + typing + Math.max(900, reading(text) - typing * hurry)
    this.lines.at(-1)!.typed = { letters, from, until }
    return until
  }

  /** The agent uses Vixi Memory. */
  call(tool: string, from: number) {
    const root = this.line("call", from)
    root.innerHTML = LOGO
    root.append(tool)
    return root
  }

  say(text: string, from: number) {
    this.line("answer", from).append(text)
  }

  private line(kind: string, from: number) {
    const root = this.body.appendChild(element("p", kind))
    this.lines.push({ root, from })
    return root
  }

  draw(now: number) {
    let [x, y] = [0, 0]
    for (const move of this.moves) {
      const part = during(now, move.at, move.length || 1)
      x += (move.x - x) * part
      y += (move.y - y) * part
    }
    this.root.style.transform = `translate(${x}px, ${y}px)`
    this.root.style.visibility = Math.abs(x) >= WIDTH || Math.abs(y) >= HEIGHT ? "hidden" : ""
    let below = 0
    const room = this.body.clientHeight
    for (const { root, from, typed } of this.lines) {
      const isThere = now >= from
      root.style.visibility = isThere ? "" : "hidden"
      // Like in a terminal the last line is always there. It goes up gently.
      const over = root.offsetTop + root.offsetHeight - room
      if (over > below) below += (over - below) * during(now, from - SCROLL, SCROLL)
      if (!typed) continue
      const count = (now - typed.from) / LETTER
      typed.letters.forEach((letter, i) => {
        letter.style.visibility = isThere && i < count ? "" : "hidden"
        letter.classList.toggle(
          "caret",
          now < typed.until && i === Math.min(typed.letters.length, Math.ceil(count)) - 1,
        )
      })
    }
    for (const { root } of this.lines) root.style.transform = `translateY(${-below}px)`
  }
}

/** The pointer of the person. */
export class Pointer {
  private root = element("div", "pointer")
  private ways: { at: number; length: number; to: () => [number, number] }[] = []
  private clicks: number[] = []

  constructor(stage: HTMLElement) {
    this.root.innerHTML = POINTER
    stage.append(this.root)
  }

  /** Goes there. Where that is can still change until it arrives. */
  go(at: number, to: () => [number, number], length = 1000) {
    this.ways.push({ at, to, length })
    return at + length
  }

  click(at: number) {
    this.clicks.push(at)
  }

  draw(now: number) {
    let [x, y] = [WIDTH * 0.62, HEIGHT + 60]
    for (const { at, length, to } of this.ways) {
      if (now < at) break
      const part = during(now, at, length)
      const [toX, toY] = to()
      x += (toX - x) * part
      y += (toY - y) * part
    }
    const down = Math.max(0, ...this.clicks.map((at) => during(now, at - 110, 90) - during(now, at + 30, 140)))
    this.root.style.transform = `translate(${x}px, ${y}px) scale(${1 - 0.16 * down})`
  }
}
