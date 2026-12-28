// The windows of two computers beside each other. First they meet, and on the next page one learns something.

import {
  Captions,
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
import { during, reading } from "./time"

const LETTER = 42

/** From the frame `met` on, both windows are only as high as `low`, which leaves room for what is typed. */
export type Log = { session: { prompt: string }; window: Recorded & { met: number; low: number } }

const MEET = [
  "Show a code on one computer",
  "Paste it on the other",
  "Both show the same numbers",
  "Now both remember the same",
]
const LEARN = "What one learns, both know"

export function pair(stage: HTMLElement, { session, window: log }: Log): Film {
  const behind = stage.appendChild(document.createElement("canvas"))
  const above = stage.appendChild(document.createElement("canvas"))
  const night = new Night(behind, above, WIDTH, HEIGHT)
  const strip = new Strip("Your other computer\nknows it too", "With Claude Opus 5.6, end-to-end encrypted")
  stage.append(strip.root)
  const names = () => ["Laptop", "Desktop"].map((name) => element("h3", "computer", name))

  const first = strip.page(null, strip.begin)
  const meeting = new Recording(first, log, {
    begin: strip.begin + GLIDE * 0.6,
    to: log.met - 1,
    windows: 2,
    before: MEET.map(captionTime),
  })
  first.append(...names())
  const [paste, same, both] = log.steps.map((step) => meeting.time(step))
  const captions = new Captions(
    first,
    [0, paste, same, both].map((from, i) => ({ text: MEET[i], from })),
  )

  const enter = meeting.end + 300
  const second = strip.page(LEARN, enter)
  second.classList.add("low")
  /** What Claude Code is told on the first computer: first the whole sentence, then the Enter key. */
  const type = enter + GLIDE + 1000
  const typing = session.prompt.length * LETTER
  const sent = type + typing + reading(session.prompt)
  const learning = new Recording(second, log, {
    begin: enter + GLIDE * 0.6,
    from: log.met,
    height: log.low,
    windows: 2,
    before: [sent + 600 - enter - GLIDE * 0.6],
  })
  second.append(...names())
  const told = second.appendChild(element("section", "told"))
  told.append(element("header", "", "You tell Claude Opus 5.6 on Laptop"))
  const line = told.appendChild(element("p", "asked"))
  const typed = letters(line, session.prompt)
  const length = learning.end + HOLD

  const draw = async (now: number) => {
    strip.draw(now)
    captions.draw(now)
    night.draw([WIDTH / 2, 510], [], [])
    showLetters(typed, (now - type) / LETTER)
    line.style.setProperty("--open", `${1 - during(now, sent, 250)}`)
    // Only the page that can be seen needs its pictures.
    if (now < enter + GLIDE) await meeting.draw(now)
    if (now >= enter) await learning.draw(now)
  }
  const there = learning.time(log.steps.at(-1)!)
  const moments = [
    strip.begin / 2,
    paste - 100,
    same - 100,
    both - 100,
    enter - 100,
    sent - 100,
    there - 100,
    length - 100,
  ]
  return { length, enters: strip.enters, poster: length - 100, moments, draw }
}
