// Which names are seen, and on which side of its dot each stands. Those that matter most choose first. A name never lies
// on another one, on a dot that is not its own, on what covers the map, or over an edge. That of a memory does not even
// lie on a branch.

import type { Box, Size } from "./camera"
import type { Point } from "./layout"

/** `of`: the topic that it belongs to. */
export type Dot = Point & { id: string; r: number; of?: string }
/** A piece of the branch that leads to the dot `id`. */
export type Piece = Dot
export type Wish = {
  dot: Dot
  size: Size
  /** It has to be seen: if there is no good place, one over the smallest dots. */
  must?: boolean
  /** It is only seen where no branch goes through it. */
  clear?: boolean
  /** Only this side, as in rows. */
  side?: Side
  /** How far beside the dot. */
  gap?: number
}
export const SIDES = ["right", "left", "below", "above", "se", "sw", "ne", "nw", "low", "high"] as const
export type Side = (typeof SIDES)[number]
/** So near that nobody doubts whose name it is, among so many dots. */
const BESIDE = SIDES.slice(0, 8)
export type Placed = { side: Side; box: Box; gap: number }

const GAP = 8
const EDGE = 10
const CELL = 64
const COST: Record<Side, number> = {
  right: 0,
  left: 0,
  below: 0.15,
  above: 0.15,
  se: 0.5,
  sw: 0.5,
  ne: 0.5,
  nw: 0.5,
  low: 1.6,
  high: 1.6,
}
/** A name stays on its side until another one is clearly better. */
const STAYS = 0.7
/** For each piece of a branch that goes through the name, the wide ones more. */
const LINE = 0.35
/** For each dot under the name: one that grows from the topic itself, and any other. */
const OWN = 1.4
const FOREIGN = 60
/** One piece is so long. */
export const PIECE = 14

export function boxAt(side: Side, { x, y, r }: Dot, { w, h }: Size, gap = GAP): Box {
  const slant = r * 0.72 + 2
  const at: Record<Side, [number, number]> = {
    right: [x + r + gap, y - h / 2],
    left: [x - r - gap - w, y - h / 2],
    below: [x - w / 2, y + r + 3],
    above: [x - w / 2, y - r - 3 - h],
    se: [x + slant, y + slant - 2],
    sw: [x - slant - w, y + slant - 2],
    ne: [x + slant, y - slant + 2 - h],
    nw: [x - slant - w, y - slant + 2 - h],
    low: [x - w / 2, y + r + 17],
    high: [x - w / 2, y - r - 17 - h],
  }
  return { x: at[side][0], y: at[side][1], w, h }
}

export const touch = (a: Box, b: Box, air = 0) =>
  a.x < b.x + b.w + air && a.x + a.w + air > b.x && a.y < b.y + b.h + air && a.y + a.h + air > b.y

const isUnder = ({ x, y, r }: Dot, box: Box) => {
  const dx = Math.max(box.x - x, 0, x - box.x - box.w)
  const dy = Math.max(box.y - y, 0, y - box.y - box.h)
  return dx * dx + dy * dy < (r + 1.5) ** 2
}

/** Things by where they are. */
class Grid<T> {
  private cells = new Map<number, { thing: T; asked: number }[]>()
  private asked = 0

  private *near({ x, y, w, h }: Box) {
    const at = (value: number) => Math.floor(value / CELL)
    for (let i = at(x); i <= at(x + w); i++) for (let j = at(y); j <= at(y + h); j++) yield i * 100_003 + j
  }

  add(thing: T, box: Box) {
    const entry = { thing, asked: 0 }
    for (const cell of this.near(box)) {
      const there = this.cells.get(cell)
      if (there) there.push(entry)
      else this.cells.set(cell, [entry])
    }
  }

  /** Looks at each of them once, until one is it. */
  some(box: Box, is: (thing: T) => boolean) {
    this.asked++
    for (const cell of this.near(box))
      for (const entry of this.cells.get(cell) ?? []) {
        if (entry.asked === this.asked) continue
        entry.asked = this.asked
        if (is(entry.thing)) return true
      }
    return false
  }
}

type Around = { size: Size; dots: Dot[]; branches: Piece[]; covered: Box[] }

/**
 * Places the names in the order of `wishes`. `dots` and `branches` are all that can be seen, `covered` is what lies over
 * the map, and `last` says where each name stood before.
 */
export function placeNames(
  wishes: Wish[],
  { size, dots, branches, covered }: Around,
  last: (id: string) => Side | undefined,
  tries = 3,
): Map<string, Placed> {
  const gridOf = (some: Dot[]) => {
    const grid = new Grid<Dot>()
    for (const one of some) {
      const r = one.r + 2
      grid.add(one, { x: one.x - r, y: one.y - r, w: 2 * r, h: 2 * r })
    }
    return grid
  }
  const [grid, lines] = [gridOf(dots), gridOf(branches)]
  const names = new Grid<Box>()
  const placed = new Map<string, Placed>()
  const isInside = (box: Box) =>
    box.x >= EDGE && box.y >= EDGE && box.x + box.w <= size.w - EDGE && box.y + box.h <= size.h - EDGE
  for (const { dot, size: own, must, clear, side: only, gap = GAP } of wishes) {
    let best: (Placed & { cost: number }) | null = null
    const before = last(dot.id)
    for (const side of only ? [only] : clear ? BESIDE : SIDES) {
      const least = COST[side] - (side === before ? STAYS : 0)
      if (best && least >= best.cost) continue
      const box = boxAt(side, dot, own, gap)
      if (!isInside(box) || covered.some((one) => touch(one, box, 4))) continue
      if (names.some(box, (other) => touch(other, box, only ? 0 : 3))) continue
      let cost = least
      const isBad = grid.some(box, (other) => {
        if (other.id === dot.id || !isUnder(other, box)) return false
        cost += other.of === dot.id ? OWN : FOREIGN
        return other.of !== dot.id && !must
      })
      if (isBad) continue
      const isCrossed = lines.some(box, (piece) => {
        if (only || !isUnder(piece, box)) return false
        cost += LINE * (1 + piece.r)
        return clear === true
      })
      if (isCrossed) continue
      if (!best || cost < best.cost) best = { cost, side, box, gap }
    }
    if (!best) continue
    names.add(best.box, best.box)
    placed.set(dot.id, best)
  }
  // Who has to be seen and found no room chooses before all others next time.
  const isLeft = ({ must, dot }: Wish) =>
    must && !placed.has(dot.id) && isInside({ x: dot.x, y: dot.y, w: 0, h: 0 })
  const left = tries > 0 ? wishes.filter(isLeft) : []
  if (!left.length) return placed
  const all = [...left, ...wishes.filter((wish) => !isLeft(wish))]
  return placeNames(all, { size, dots, branches, covered }, last, tries - 1)
}
