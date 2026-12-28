// What every film has: a title, numbered captions, and pages that glide up one after another.

import { during, reading } from "./time"

export type Film = {
  length: number
  /** When the first page comes in, and each page of a film of several sessions. */
  enters: number[]
  poster: number
  /** The key frames. */
  moments: number[]
  draw: (now: number) => void | Promise<void>
}

export const [WIDTH, HEIGHT] = [1440, 900]
export const GLIDE = 1000
/** A new caption pushes the last one up. */
const PUSH = 700
/** How long the last picture stays after its words could be read. */
export const HOLD = 1500

/** From when a caption begins to come in until it could be read. */
export const captionTime = (text: string) => PUSH + reading(text)

export function element(kind: string, name = "", text = "") {
  const made = document.createElement(kind)
  made.className = name
  made.textContent = text
  return made
}

export const LOGO = `<svg viewBox="0 0 24 24" aria-hidden="true"><path d="M5 16.2V8M7 6.8l10 10.4M19 15.8V7.5"/>
<circle cx="5" cy="5" r="2.4"/><circle cx="5" cy="19" r="1.7"/><circle cx="19" cy="19" r="2.4"/><circle cx="19" cy="5" r="1.5"/></svg>`

/** Its number comes from the stylesheet, which counts all captions of a film. */
function captionOf(text: string) {
  const line = element("h2", "caption")
  line.append(element("b"), text)
  return line
}

/** Captions of one picture that goes on: the next one pushes the last one up. */
export class Captions {
  private lines: { line: HTMLElement; from: number }[]
  private root = element("div", "captions")

  constructor(page: HTMLElement, captions: { text: string; from: number }[]) {
    this.lines = captions.map(({ text, from }) => ({ line: captionOf(text), from }))
    this.root.append(...this.lines.map(({ line }) => line))
    page.append(this.root)
  }

  draw(now: number) {
    const gone = this.lines.slice(1).reduce((sum, { from }) => sum + during(now, from, PUSH), 0)
    this.lines.forEach(({ line }, i) => (line.style.transform = `translateY(${(i - gone) * 100}px)`))
  }
}

export class Strip {
  /** Stays where it is, so that a long film can hide what glides out under the name of the chapter. */
  readonly root = element("div", "pages")
  /** When the title has been read, and the first page may come. */
  readonly begin: number
  readonly enters: number[] = []
  private strip = this.root.appendChild(element("div", "strip"))

  constructor(title: string, small: string) {
    const card = this.strip.appendChild(element("div", "page card"))
    const name = card.appendChild(element("div", "name", "Nightbook"))
    name.insertAdjacentHTML("afterbegin", LOGO)
    card.append(element("h1", "", title), element("p", "", small))
    this.begin = reading("Nightbook", title, small)
  }

  /** The next page, which begins to come in at this time. Without a caption, it brings its own. */
  page(caption: string | null, enter: number) {
    this.enters.push(enter)
    const page = this.strip.appendChild(element("div", "page"))
    page.style.top = `${this.enters.length * HEIGHT}px`
    if (caption) page.append(captionOf(caption))
    return page
  }

  draw(now: number) {
    const gone = this.enters.reduce((sum, enter) => sum + during(now, enter, GLIDE), 0)
    this.strip.style.transform = `translateY(${-gone * HEIGHT}px)`
  }
}

/** The letters of a text, to be shown one after another. */
export function letters(to: HTMLElement, text: string) {
  return [...text].map((letter) => to.appendChild(element("span", "", letter)))
}
export function showLetters(all: HTMLElement[], count: number) {
  all.forEach((letter, i) => (letter.style.opacity = i < count ? "1" : "0"))
}
