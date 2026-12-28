import "../../web/node_modules/@fontsource-variable/inter/index.css"
import "../../web/node_modules/@fontsource-variable/inter-tight/index.css"
import "../../web/src/styles/base.css"
import "./stage.css"
import { element, type Film } from "./parts"
import { both, scripts, STORY, takes } from "./scripts"
import { pair, type Log as Pair } from "./pair"
import { setup, type Log as Setup } from "./setup"
import { take, type Log as TakeLog } from "./take"
import { tour, type Log as Tour } from "./tour"
import { talk, type Log } from "./talk"
import { cards, whole, type Part } from "./whole"

declare global {
  interface Window {
    film: Promise<{ length: number; poster: number; moments: number[] }>
    /** Shows this moment and gives a mark that is the same for the same picture. */
    seek: (now: number) => Promise<string>
  }
}

/** Everything that can be seen. When it is the same as before, nobody has to look again. */
const seen = () => document.querySelector("#stage")!.innerHTML

const logs = import.meta.glob("../logs/*.json", { import: "default" })
const name = new URLSearchParams(location.search).get("film")!

const logOf = (name: string) => logs[`../logs/${name}.json`]()
const layerOf = (name: string) => {
  const layer = document.querySelector("#stage")!.appendChild(element("div"))
  layer.dataset.film = name
  return layer
}

/** Builds a film on a layer of its own. */
async function build(name: string) {
  const layer = layerOf(name)
  const log = await logOf(name)
  const film = takes[name]
    ? take(layer, log as TakeLog, takes[name](log as TakeLog))
    : name === "setup"
      ? setup(layer, log as Setup)
      : name === "the-window"
        ? tour(layer, log as Tour)
        : name === "two-computers"
          ? pair(layer, log as Pair)
          : talk(layer, log as Log, scripts[name](log as Log))
  return { film, layer }
}

/** One film of several. */
async function tell({ title, small, place, parts, poster, end }: typeof STORY) {
  const stage = document.querySelector<HTMLElement>("#stage")!
  stage.classList.add("story")
  const first = layerOf("title")
  const all: Part[] = [{ film: cards(first, [title, small], [place, ""]), layer: first }]
  for (const { films, chapters } of parts) {
    if (films.length === 1) {
      all.push({ ...(await build(films[0])), chapters })
      continue
    }
    const layer = layerOf(films.join())
    const sessions = (await Promise.all(films.map(logOf))).flatMap((log) => (log as Log).sessions)
    all.push({ film: talk(layer, { sessions }, both({ sessions })), layer, chapters })
  }
  const last = layerOf("end")
  all.push({ film: cards(last, ["", ""], end), layer: last })
  return whole(stage, all, 1 + parts.findIndex(({ films }) => films.includes(poster)))
}

async function open(): Promise<Film> {
  await Promise.all(
    ["400 30px", "560 30px"].flatMap((font) =>
      ["Inter Variable", "Inter Tight Variable"].map((family) => document.fonts.load(`${font} "${family}"`)),
    ),
  )
  return name === STORY.name ? tell(STORY) : (await build(name)).film
}

window.film = open().then(async (film) => {
  window.seek = async (now) => {
    await film.draw(now)
    return seen()
  }
  await film.draw(0)
  return { length: film.length, poster: film.poster, moments: film.moments }
})
