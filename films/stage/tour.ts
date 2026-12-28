// One look around the real window, without a cut. Only the captions change.

import { Captions, captionTime, GLIDE, HEIGHT, HOLD, Strip, WIDTH, type Film } from "./parts"
import { Recording, type Recorded } from "./recording"
import { Night } from "./sky"

export type Log = { window: Recorded }

const CAPTIONS = [
  "New notes wait here for your yes",
  "Every note is a star",
  "Search for anything",
  "Read where a note comes from",
]

export function tour(stage: HTMLElement, log: Log): Film {
  const behind = stage.appendChild(document.createElement("canvas"))
  const above = stage.appendChild(document.createElement("canvas"))
  const night = new Night(behind, above, WIDTH, HEIGHT)
  const strip = new Strip("See what\nyour agents know", "With notes by Claude Opus 5.6")
  stage.append(strip.root)
  const page = strip.page(null, strip.begin)
  const window = new Recording(page, log.window, {
    begin: strip.begin + GLIDE * 0.6,
    before: CAPTIONS.map(captionTime),
  })
  const times = log.window.steps.map((step) => window.time(step))
  const captions = new Captions(
    page,
    CAPTIONS.map((text, i) => ({ text, from: i ? times[i - 1] : 0 })),
  )
  const length = window.end + HOLD

  const draw = async (now: number) => {
    strip.draw(now)
    captions.draw(now)
    night.draw([WIDTH / 2, 510], [], [])
    await window.draw(now)
  }
  const [stars, search, source] = times
  const moments = [strip.begin / 2, stars - 100, search - 100, source - 100, length - 100]
  return { length, enters: strip.enters, poster: search - 100, moments, draw }
}
