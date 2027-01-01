// What the names and the drawing have to know about the map as it is now.

import type { Box, Camera, Size } from "./camera"
import { curveOf } from "./curves"
import type { Ink, Rgb } from "./ink"
import type { Placed } from "./labels"
import type { Point } from "./layout"
import type { Look } from "./look"
import type { Name } from "./paint"
import type { Target } from "./picking"
import { isFolded, type Rows } from "./rows"
import type { Node, Topic, Tree } from "./tree"

const { max, min, sqrt } = Math

/** One thing on the map, and where it is on its way. */
export type Spot = Target & {
  node: Node
  up: Spot | null
  colour: Rgb
  /** On the map, not on the screen as `x` and `y`. */
  at: Point
  from: Point
  to: Point
  /** 1 in the rows of an open topic. */
  tidy: number
  tidyFrom: number
  tidyTo: number
  seen: number
  wanted: number
  /** What it is called, how large that is now, and how well it is to be seen. */
  said: { name: Name; placed: Placed; size: number; seen: number } | null
}

export type Scene = {
  tree: Tree
  spots: Spot[]
  byId: Map<string, Spot>
  look: Look
  /** The topic that is open, and how its memories stand if they are in rows. */
  open: Topic | null
  rows: Rows | null
  /** How much larger everything in the rows is. */
  grown: number
  linked: { topic: Topic; shared: number }[]
  ink: Ink
  size: Size
  /** What lies over the map. */
  covered: Box[]
  camera: Camera
  /** The camera as it is, or as it will be in a moment. */
  aimed: Camera
  /** From so near on the memories say what they are called, if there is room. */
  named: number
  pointed: Spot | null
  /** Whether the pointer stayed there. */
  rests: boolean
  isByKeys: boolean
  isStill: boolean
}

export const newSpot = (node: Node, up: Spot | null, colour: Rgb, at: Point, known?: Spot): Spot => ({
  x: 0,
  y: 0,
  r: 0,
  name: null,
  tidy: 0,
  tidyFrom: 0,
  tidyTo: 0,
  seen: 0,
  wanted: 1,
  said: null,
  ...known,
  id: node.id,
  node,
  up,
  colour,
  at,
  from: at,
  to: at,
})

/** Memories below a topic that is only a row itself are not there, as long as it is one. */
export const isThere = ({ rows, open }: Scene, { node }: Spot) => !(rows && open && isFolded(node, open))

/** The word in the middle of the map. */
export const wordOf = ({ x, y }: Point): Box => ({ x: x - 14, y: y - 9, w: 28, h: 18 })

export function radiusOf(node: Node, k: number) {
  if (!node.up) return min(21, max(17, 20 * k ** 0.3))
  if (node.kind === "leaf") return max(1.1, (2.4 + 3 * node.note.strength) * k ** 0.5)
  const many = sqrt(node.count)
  if (node.depth === 1) return max(4.5, min(40, 7.5 + 1.15 * many) * k ** 0.6)
  return max(2.2, min(22, 4 + 1.1 * many) * k ** 0.6)
}

/** The branch to it from the topic that it grows from. */
export const branchTo = (spot: Spot) => curveOf(spot.up!, spot, spot.tidy)
