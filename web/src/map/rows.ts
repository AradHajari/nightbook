// An open topic: what is in it stands in rows to its sides, with names that can all be read. Over it is the way back to
// the person, and below it the topics that it shares memories with. One step here is one pixel, and 0, 0 is the topic.

import type { Box, Size } from "./camera"
import type { Point } from "./layout"
import { bySize, byStrength, isIn, type Node, type Topic } from "./tree"

export type Row = Point & { side: 1 | -1; lines: string[] }
export type Rows = {
  rows: Map<string, Row>
  above: Map<string, Point>
  below: Map<string, Point>
  /** On both sides, or only to the right. */
  isBoth: boolean
  /** All of it, with the names. */
  box: Box
}

/** What is needed to know about names: their lines in so much room, and how wide the widest of them is. */
export type Measure = (node: Node, room: number) => { lines: string[]; width: number }

const LINE = 18
const ROW = 29
/** From the topic to the dots, and how much farther those in the middle are. */
const NEAR = 64
const BELLY = 34
/** From a dot to its name. */
const GAP = 14
/** Between two linked topics side by side, for a dot and some air. */
const BETWEEN = 34
const STEP_UP = 62
const ENOUGH = 5
/** Below this there is no room for names on both sides. */
const BOTH = 600

/** Whether it opens in rows. A section that only has topics shows them where they are. */
export const hasRows = (topic: Topic) => topic.leaves.length > 0

export function rowsOf(topic: Topic, linked: Topic[], free: Size, measure: Measure): Rows {
  const inside: Node[] = [...[...topic.topics].sort(bySize), ...[...topic.leaves].sort(byStrength)]
  const own = measure(topic, 260).width / 2
  const near = Math.max(NEAR, own + 26)
  const belly = BELLY + Math.min(40, inside.length)
  const roomFor = (sides: number) =>
    sides === 2 ? free.w / 2 - near - belly - GAP - 8 : free.w - own - near - belly - GAP - 8
  const isLow = inside.length * ROW < free.h - 2 * STEP_UP
  const areWide = inside.some((node) => measure(node, Infinity).width > roomFor(2))
  const isBoth = inside.length > ENOUGH && free.w >= BOTH && !(isLow && areWide)
  const room = Math.max(120, roomFor(isBoth ? 2 : 1))

  const rows = new Map<string, Row>()
  const sides = isBoth ? [inside.filter((_, i) => !(i % 2)), inside.filter((_, i) => i % 2)] : [inside]
  let half = 0
  let [left, right] = [-own, own]
  sides.forEach((nodes, i) => {
    const side = i ? -1 : 1
    const named = nodes.map((node) => ({ node, ...measure(node, room) }))
    const highs = named.map(({ lines }) => ROW + (lines.length - 1) * LINE)
    const high = highs.reduce((a, b) => a + b, 0)
    let y = -high / 2
    named.forEach(({ node, lines, width }, n) => {
      const at = y + highs[n] / 2
      y += highs[n]
      const bend = Math.sqrt(Math.max(0, 1 - (at / (high / 2 + ROW * 0.7)) ** 2))
      const x = near + belly * bend
      rows.set(node.id, { x: side * x, y: at, side, lines })
      const end = side * (x + GAP + width)
      left = Math.min(left, end)
      right = Math.max(right, end)
    })
    half = Math.max(half, high / 2)
  })

  const above = new Map<string, Point>()
  let top = -Math.max(half + 30, 58)
  for (let up = topic.up; up; up = up.up, top -= STEP_UP) above.set(up.id, { x: 0, y: top })
  top += STEP_UP - 26

  const below = new Map<string, Point>()
  const widths = linked.map((one) => measure(one, Infinity).width)
  const wide = widths.reduce((sum, width) => sum + width + BETWEEN, 0)
  let bottom = half + 14
  if (!isBoth) {
    // One below the other, as the rows are, so that no line to them crosses a row.
    linked.forEach((one, i) => {
      below.set(one.id, { x: near, y: half + 20 + i * ROW })
      right = Math.max(right, near + GAP + widths[i])
    })
    if (linked.length) bottom = half + 20 + linked.length * ROW - 6
  } else if (wide < free.w) {
    bottom = Math.max(half + 46, 84)
    let x = -wide / 2
    linked.forEach((one, i) => {
      below.set(one.id, { x: x + 8, y: bottom })
      x += widths[i] + BETWEEN
    })
    right = Math.max(right, x)
    left = Math.min(left, -wide / 2)
    bottom += 16
  }
  return { rows, above, below, isBoth, box: { x: left, y: top, w: right - left, h: bottom - top } }
}

/** Where everything stands while a topic is open: the rows, and what is folded into them. The rest stays. */
export function placeRows({ rows, above, below }: Rows, topic: Topic, at: Point, home: Map<string, Point>) {
  const places = new Map(home)
  const put = (id: string, { x, y }: Point) => places.set(id, { x: at.x + x, y: at.y + y })
  for (const some of [rows, above, below]) for (const [id, point] of some) put(id, point)
  for (const inner of topic.topics) fold(inner, rows.get(inner.id)!, put)
  return places
}

function fold(topic: Topic, at: Point, put: (id: string, at: Point) => void) {
  for (const leaf of topic.leaves) put(leaf.id, at)
  for (const inner of topic.topics) {
    put(inner.id, at)
    fold(inner, at, put)
  }
}

/** Whether something is not to be seen by itself, because it is folded into a row. */
export const isFolded = (node: Node, open: Topic) => node.up !== open && node !== open && isIn(node, open)
