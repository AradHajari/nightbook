import "../../web/node_modules/@fontsource-variable/inter/index.css"
import "../../web/node_modules/@fontsource-variable/inter-tight/index.css"
import "../../web/src/styles/base.css"
import "./stage.css"
import { story, type Film, type Log } from "./story"

declare global {
  interface Window {
    film: Promise<Omit<Film, "seek">>
    /** Goes on to this moment and gives a mark that is the same for the same picture. */
    seek: Film["seek"]
  }
}

async function open() {
  const fonts = ["400 30px", "560 30px"].flatMap((font) =>
    ["Inter Variable", "Inter Tight Variable"].map((family) => document.fonts.load(`${font} "${family}"`)),
  )
  await Promise.all(fonts)
  const log = (await import("../logs/one-map.json")).default as unknown as Log
  const { seek, ...film } = await story(document.querySelector("#stage")!, log)
  window.seek = seek
  return film
}

window.film = open()
