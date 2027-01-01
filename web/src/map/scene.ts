// What the names and the drawing have to know about the map as it is now.

import type { Box, Camera, Size } from "./camera"
import type { Ink, Rgb } from "./ink"
import type { Placed } from "./labels"
import type { Point } from "./layout"
import type { Look } from "./look"
import type { Name } from "./paint"
import type { Target } from "./picking"
import { isFolded, type Rows } from "./rows"
import type { Leaf, Node, Topic, Tree } from "./tree"

const { max, min, sqrt } = Math

/** One thing on the map, and where it is on its way. */
export type Spot = Target & {
  node: Node
  /** Who stands here on all maps that have a ground in common. Otherwise it is the node itself. */
  seat: string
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
  /** How strong the memory was when its dot came. That one which replaces it stands in its row. */
  rank: number
  /** What it is called, how large that is now, and how well it is to be seen. */
  said: { name: Name; placed: Placed; size: number; seen: number } | null
}

/**
 * Where each node stood before. A memory that replaces another one of its topic takes over the dot of that one, and so
 * does the old one when it comes back.
 */
export function spotsBefore(old: Map<string, Spot>, tree: Tree): Map<string, Spot> {
  const before = new Map(old)
  const free = new Map<string, Spot>()
  const idsOf = ({ id, note }: Leaf) => [id, ...note.replaces.map((one) => one.id)]
  for (const spot of old.values())
    if (spot.node.kind === "leaf" && !tree.byId.has(spot.id))
      for (const id of idsOf(spot.node)) free.set(id, spot)
  if (!free.size) return before
  for (const leaf of tree.leaves) {
    if (old.has(leaf.id)) continue
    const spot = idsOf(leaf).flatMap((id) => free.get(id) ?? [])[0]
    if (!spot || spot.up?.id !== leaf.up.id) continue
    before.set(leaf.id, spot)
    // Only one of them.
    for (const id of idsOf(spot.node as Leaf)) free.delete(id)
  }
  return before
}

export type Scene = {
  tree: Tree
  spots: Spot[]
  byId: Map<string, Spot>
  look: Look
  /** The topic that is open, and the rows that what is in it stands in. */
  open: Topic | null
  rows: Rows | null
  /** How much larger everything in the rows is. */
  grown: number
  /** How far the branches to the rows are level. It is still known while they close. */
  stem: number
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

export const newSpot = (
  node: Node,
  up: Spot | null,
  colour: Rgb,
  at: Point,
  known?: Spot,
  seat = node.id,
): Spot => ({
  x: 0,
  y: 0,
  r: 0,
  name: null,
  tidy: 0,
  tidyFrom: 0,
  tidyTo: 0,
  seen: 0,
  wanted: 1,
  rank: node.kind === "leaf" ? node.note.strength : 0,
  said: null,
  ...known,
  id: node.id,
  node,
  seat,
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
