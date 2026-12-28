import type { Mark } from "./graph"
import type { Box } from "./boxes"

/** Where something stands while its star is open, and how much room its name has. */
export type Spot = { x: number; y: number; side: "left" | "right" | null; width: number; lines: number }

const WIDEST_ROW = 46
/** From this height on a row has room for two lines. */
const TWO_LINES = 40
/** Narrower than this there is only one side with names. */
const TWO_SIDES = 540
const FEW = 5
const RIM = 18
/** From a star to its name. */
export const GAP = 14
const LONGEST_NAME = 340

/** What hangs on an open star, in the order of its rows: what is meant, and then the notes before the conversations. */
export function rowsOf(marks: Mark[], star: string, meant: string[]) {
  const place = new Map(meant.map((id, i) => [id, i]))
  const rank = ({ id, kind }: Mark) => place.get(id) ?? meant.length + (kind === "note" ? 0 : 1)
  return marks.filter(({ on }) => on.includes(star)).sort((a, b) => rank(a) - rank(b))
}

/** So many rows of this height have room. */
export function roomFor(free: Box, row: number) {
  return Math.max(1, Math.floor((free.h - 2 * RIM) / row)) * (free.w >= TWO_SIDES ? 2 : 1)
}

/** The open star in the middle and what hangs on it around it, one in each row, so that it reads like a list. */
export function gather(star: string, ids: string[], free: Box): Map<string, Spot> {
  const isWide = free.w >= TWO_SIDES
  const isDouble = isWide && ids.length > FEW
  const x = free.x + (isDouble ? free.w / 2 : isWide ? free.w * 0.3 : Math.max(44, free.w * 0.17))
  const y = free.y + free.h / 2
  const spots = new Map<string, Spot>([[star, { x, y, side: null, width: isDouble ? 150 : 84, lines: 2 }]])

  const sides = [
    { side: "right" as const, ids: ids.filter((_, i) => !isDouble || i % 2 === 0), towards: 1 },
    { side: "left" as const, ids: ids.filter((_, i) => isDouble && i % 2 === 1), towards: -1 },
  ]
  for (const { side, ids, towards } of sides) {
    const row = Math.min(WIDEST_ROW, (free.h - 2 * RIM) / ids.length)
    ids.forEach((id, i) => {
      const off = i - (ids.length - 1) / 2
      const bow = Math.sqrt(1 - (off / (ids.length / 2 + 0.6)) ** 2)
      const far = isDouble ? 62 + 58 * bow : 54 + 46 * bow
      const atX = x + towards * far
      const rim = towards > 0 ? free.x + free.w - RIM - atX : atX - free.x - RIM
      const width = Math.min(LONGEST_NAME, rim - GAP)
      spots.set(id, { x: atX, y: y + off * row, side, width, lines: row < TWO_LINES ? 1 : 2 })
    })
  }
  return spots
}
