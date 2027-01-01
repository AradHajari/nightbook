// An open section or topic: what is in it stands in rows to its sides, with names that can all be read. Over it is the way back to
// the person, and below it the topics that it shares memories with. One step here is one pixel, and 0, 0 is the topic.

import type { Box, Size } from "./camera"
import type { Point } from "./layout"
import { bySize, byStrength, isIn, type Leaf, type Node, type Topic } from "./tree"

export type Row = Point & { side: 1 | -1; lines: string[] }
export type Rows = {
  rows: Map<string, Row>
  above: Map<string, Point>
  below: Map<string, Point>
  /** So far to the side every branch is level, so that none goes through the name of the topic. */
  stem: number
  /** Longer than the window. Then the topic stands at the top of them, and not in the middle. */
  isLong: boolean
  /** On both sides, or only to the right. */
  isBoth: boolean
  /** All of it, with the names. */
  box: Box
}

/** What is needed to know about names: their lines in so much room, and how wide the widest of them is. */
export type Measure = (node: Node, room: number) => { lines: string[]; width: number }

const LINE = 18
const ROW = 29
/** The name of the topic itself has lines no wider than this. */
export const OWN_NAME = 170
/** From the end of that name to where the branches bend, from there to the dots, and how much farther those in the middle are. */
const BESIDE = 18
const NEAR = 30
const BELLY = 34
/** From a dot to its name. */
const GAP = 14
/** Between two linked topics side by side, for a dot and some air. */
const BETWEEN = 34
const STEP_UP = 62
const ENOUGH = 5
/** Below this there is no room for names on both sides. */
export const BOTH = 600
/** A little too long is not much of a loss. So much, and the topic stands at the top, and the rows go on below. */
const LONG = 1.2

/** `rankOf`: what a memory counted when it came to the map. So no row moves while somebody reads it. */
export function rowsOf(
  topic: Topic,
  linked: Topic[],
  free: Size,
  measure: Measure,
  rankOf: (leaf: Leaf) => number = () => 0,
): Rows {
  const leaves = [...topic.leaves].sort((a, b) => rankOf(b) - rankOf(a) || byStrength(a, b))
  const inside: Node[] = [...[...topic.topics].sort(bySize), ...leaves]
  const own = measure(topic, OWN_NAME).width / 2
  const stem = own + BESIDE
  const near = stem + NEAR
  const round = BELLY + Math.min(40, inside.length)
  const roomFor = (sides: number, belly = round) =>
    sides === 2 ? free.w / 2 - near - belly - GAP - 8 : free.w - own - near - belly - GAP - 8
  const isLow = inside.length * ROW < free.h - 2 * STEP_UP
  const areWide = inside.some((node) => measure(node, Infinity).width > roomFor(2))
  const isBoth = inside.length > ENOUGH && free.w >= BOTH && !(isLow && areWide)
  const sides = isBoth ? [inside.filter((_, i) => !(i % 2)), inside.filter((_, i) => i % 2)] : [inside]
  /** All names with a belly of this size, and how long each side gets with them. */
  const withBelly = (belly: number) => {
    const room = Math.max(120, roomFor(sides.length, belly))
    const named = sides.map((nodes) =>
      nodes.map((node) => {
        const { lines, width } = measure(node, room)
        return { node, lines, width, high: ROW + (lines.length - 1) * LINE }
      }),
    )
    return { named, long: named.map((side) => side.reduce((sum, { high }) => sum + high, 0)), belly }
  }
  const first = withBelly(round)
  const isLong = Math.max(...first.long) + STEP_UP > free.h * LONG
  const { named, long, belly } = isLong ? withBelly(0) : first
  const most = Math.max(...long)

  const rows = new Map<string, Row>()
  let [left, right] = [-own, own]
  // How far they go up and down from the topic.
  const [up, down] = isLong ? [ROW / 2, most - ROW / 2] : [most / 2, most / 2]
  named.forEach((nodes, i) => {
    const side = i ? -1 : 1
    const high = long[i]
    let y = isLong ? -up : -high / 2
    nodes.forEach(({ node, lines, width, high: own }) => {
      const at = y + own / 2
      y += own
      const bend = Math.sqrt(Math.max(0, 1 - (at / (high / 2 + ROW * 0.7)) ** 2))
      const x = near + belly * bend
      rows.set(node.id, { x: side * x, y: at, side, lines })
      const end = side * (x + GAP + width)
      left = Math.min(left, end)
      right = Math.max(right, end)
    })
  })

  const above = new Map<string, Point>()
  let top = -Math.max(up + 30, 58)
  for (let one = topic.up; one; one = one.up, top -= STEP_UP) above.set(one.id, { x: 0, y: top })
  top += STEP_UP - 26

  const below = new Map<string, Point>()
  const widths = linked.map((one) => measure(one, Infinity).width)
  const wide = widths.reduce((sum, width) => sum + width + BETWEEN, 0)
  let bottom = down + 14
  if (!isBoth) {
    // One below the other, as the rows are, so that no line to them crosses a row.
    linked.forEach((one, i) => {
      below.set(one.id, { x: near, y: down + 20 + i * ROW })
      right = Math.max(right, near + GAP + widths[i])
    })
    if (linked.length) bottom = down + 20 + linked.length * ROW - 6
  } else if (wide < free.w) {
    bottom = Math.max(down + 46, 84)
    let x = -wide / 2
    linked.forEach((one, i) => {
      below.set(one.id, { x: x + 8, y: bottom })
      x += widths[i] + BETWEEN
    })
    right = Math.max(right, x)
    left = Math.min(left, -wide / 2)
    bottom += 16
  }
  return {
    rows,
    above,
    below,
    stem,
    isLong,
    isBoth,
    box: { x: left, y: top, w: right - left, h: bottom - top },
  }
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
