import { keep, readKept } from "../kept"
import type { Graph } from "./graph"
import type { Place, Places } from "./places"
import { seeded } from "./seeded"

/** Everything the window keeps has to fit into 4 KB. */
const MOST = 340
const SIGN = 4
const NUMBER = 3
const LENGTH = SIGN + 2 * NUMBER
/** Places reach from minus this to plus this. */
const REACH = 36 ** NUMBER / 2

let known: Places | null = null

/** Every place since the window was opened, so that what is brought back returns to its own. */
export function loadPlaces(graph: Graph): Places {
  return (known ??= readPlaces(readKept().places, idsOf(graph)))
}

/** Only the places of what is on the map are kept, so nothing stays of what was erased. */
export function savePlaces(graph: Graph, places: Places) {
  known = { ...known, ...places }
  const written = writePlaces(idsOf(graph), places)
  if (written !== readKept().places) keep({ places: written })
}

/** The large stars come first: the others hang on them. */
const idsOf = ({ large, small }: Graph) => [...large, ...small].map((mark) => mark.id)

/** Four letters instead of a whole name. Two of the same are so rare that one of them may lose its place. */
const sign = (id: string) => letters(Math.floor(seeded(id)() * 36 ** SIGN), SIGN)
const letters = (number: number, length: number) => number.toString(36).padStart(length, "0")

/** The first ones matter most: what does not fit finds nearly the same place again by itself. */
export function writePlaces(ids: string[], places: Places) {
  const number = (at: number) => letters(Math.min(2 * REACH - 1, Math.max(0, Math.round(at) + REACH)), NUMBER)
  const signs = new Map<string, Place>()
  for (const id of ids) if (places[id] && signs.size < MOST) signs.set(sign(id), places[id])
  return [...signs].map(([id, [x, y]]) => id + number(x) + number(y)).join("")
}

export function readPlaces(text: string | undefined, ids: string[]): Places {
  if (typeof text !== "string" || text.length % LENGTH || /[^0-9a-z]/.test(text)) return {}
  const signs = new Map<string, Place>()
  for (let at = 0; at < text.length; at += LENGTH) {
    const number = (from: number) => parseInt(text.slice(at + from, at + from + NUMBER), 36) - REACH
    signs.set(text.slice(at, at + SIGN), [number(SIGN), number(SIGN + NUMBER)])
  }
  return Object.fromEntries(
    ids.flatMap((id) => {
      const spot = signs.get(sign(id))
      return spot ? [[id, spot]] : []
    }),
  )
}
