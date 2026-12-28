// The install line and what follows it in a real terminal, and then the real window, frame by frame.

import {
  captionTime,
  element,
  GLIDE,
  HEIGHT,
  HOLD,
  letters,
  showLetters,
  Strip,
  WIDTH,
  type Film,
} from "./parts"
import { Recording, type Recorded } from "./recording"
import { Night } from "./sky"
import { reading } from "./time"

/** The terminal is 58 letters wide, as the real one was. */
const PASTE = 14
const INSTALL = "Install it with one line"
const OPENS = "It opens, and your past conversations are in it"

export type Log = {
  terminal: { kind: string; text: string }[]
  window: Recorded
}

export function setup(stage: HTMLElement, log: Log): Film {
  const behind = stage.appendChild(document.createElement("canvas"))
  const above = stage.appendChild(document.createElement("canvas"))
  const night = new Night(behind, above, WIDTH, HEIGHT)
  const strip = new Strip("One line, and it\nknows your past", "With Claude Code and Codex")
  stage.append(strip.root)

  const first = strip.page(INSTALL, strip.begin)
  const terminal = first.appendChild(element("pre", "terminal"))
  let clock = strip.begin + GLIDE + 1200
  const parts = log.terminal.map(({ kind, text }) => {
    const part = terminal.appendChild(element("span", kind))
    const from = clock
    if (kind === "typed") {
      const typed = letters(part, text)
      const enter = part.appendChild(element("span", "", "\n"))
      // What is typed can be read before the Enter key.
      clock += typed.length * PASTE + (text.length > 4 ? reading(text) + 500 : 500)
      return { part, from, to: clock, typed, enter }
    }
    // The question is bright until it has its answer.
    const at = text.lastIndexOf("\n") + 1
    const question = text.slice(at)
    part.append(text.slice(0, at), element("b", "", question))
    if (text.length > 4) clock += reading(question.replace(/\[.*/, ""))
    return { part, from, to: clock }
  })
  const caret = terminal.appendChild(element("i", "caret"))

  const enter = clock + 900
  const second = strip.page(OPENS, enter)
  const window = new Recording(second, log.window, { begin: enter + GLIDE * 0.75, before: [captionTime(OPENS)] })
  const length = window.end + HOLD

  const draw = async (now: number) => {
    strip.draw(now)
    night.draw([WIDTH / 2, 510], [], [])
    let typing = false
    for (const { part, from, to, typed, enter } of parts) {
      part.style.display = now >= from ? "" : "none"
      part.classList.toggle("now", now < to)
      if (!typed) continue
      showLetters(typed, (now - from) / PASTE)
      enter.style.display = now >= to ? "" : "none"
      if (now >= from) typing = now < from + typed.length * PASTE
    }
    caret.style.visibility = typing ? "hidden" : "visible"
    await window.draw(now)
  }

  const answers = parts.filter(({ typed }) => typed).map(({ from }) => from)
  const moments = [strip.begin / 2, answers[1] - 100, enter - 200, enter + GLIDE * 0.75 + 1500, length - 100]
  return { length, enters: strip.enters, poster: length - 100, moments, draw }
}
