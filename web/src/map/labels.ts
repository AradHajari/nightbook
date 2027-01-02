// Which names are seen, and on which side of its dot each stands. Those that matter most choose first. A name never lies
// on another one, on a dot or a branch that is not its own, on what covers the map, or over an edge. That of a memory
// does not even lie on its own branch. What has to be seen does without some of that, and last without being near.

import type { Box, Size } from "./camera"
import type { Point } from "./layout"

const { abs, max, min } = Math

/**
 * `of`: the topic that it belongs to. `isMeant`: it is what the map is about now, so no name lies on it. `isHub`: one does
 * only if it has to be seen and there is no other place at all.
 */
export type Dot = Point & { id: string; r: number; of?: string; isMeant?: boolean; isHub?: boolean }
/** A piece of the branch that leads to the dot `id`. `r`: how wide it is. */
export type Piece = { id: string; of?: string; from: Point; to: Point; r: number }
export type Wish = {
  dot: Dot
  size: Size
  /** It has to be seen: if there is no good place, one over the smallest dots, or one that is farther away. */
  must?: boolean
  /** How much is lost without it, where not all have room. */
  worth?: number
  /** There is no dot under it, not even one of its own. */
  alone?: boolean
  /** It is only seen where no branch goes through it. */
  clear?: boolean
  /** Somebody searched for it, and the branches that it crosses are faded. */
  found?: boolean
  /** Only this side, as in rows. */
  side?: Side
  /** How far beside the dot. */
  gap?: number
}
export const SIDES = ["right", "left", "below", "above", "se", "sw", "ne", "nw", "low", "high"] as const
/** Only for what has to be seen and has no room elsewhere: between the middle and a corner. */
const SLID = ["low left", "low right", "high left", "high right"] as const
export type Side = (typeof SIDES)[number] | (typeof SLID)[number]
/** So near that nobody doubts whose name it is, among so many dots. */
const BESIDE = SIDES.slice(0, 8)
export type Placed = { side: Side; box: Box; gap: number }

const GAP = 8
/** So far beside the dot is the name of what has to be seen, if it has no room near it. */
const GAPS = [GAP, 14, 20, 28, 38]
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
  "low left": 2,
  "low right": 2,
  "high left": 2,
  "high right": 2,
}
/** A name stays on its side until another one is clearly better. */
const STAYS = 0.7
/** For each piece of its own branch, or of one that grows from it, that goes through the name. The wide ones cost more. */
const LINE = 0.35
/** For each piece of another branch. Only a section may have one, where it has no better place. */
const ACROSS = 15
/** For each dot under the name: one that grows from the topic itself, any other, and that of a topic in a plan. */
const OWN = 5
const FOREIGN = 60
const HIDDEN = 400
/** That of a section rather takes the room of others than that it costs so much more. */
const HARM = 8
/** One piece is so long. */
export const PIECE = 14
/** So often those without a place choose anew. */
const ROUNDS = 9

export function boxAt(side: Side, { x, y, r }: Point & { r: number }, { w, h }: Size, gap = GAP): Box {
  const slant = r * 0.72 + 2
  const more = gap - GAP
  const at: Record<Side, [number, number]> = {
    right: [x + r + gap, y - h / 2],
    left: [x - r - gap - w, y - h / 2],
    below: [x - w / 2, y + r + 3 + more],
    above: [x - w / 2, y - r - 3 - h - more],
    se: [x + slant, y + slant - 2 + more],
    sw: [x - slant - w, y + slant - 2 + more],
    ne: [x + slant, y - slant + 2 - h - more],
    nw: [x - slant - w, y - slant + 2 - h - more],
    low: [x - w / 2, y + r + 17 + more],
    high: [x - w / 2, y - r - 17 - h - more],
    "low left": [x - 0.75 * w, y + r + 3 + more],
    "low right": [x - 0.25 * w, y + r + 3 + more],
    "high left": [x - 0.75 * w, y - r - 3 - h - more],
    "high right": [x - 0.25 * w, y - r - 3 - h - more],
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

/** Whether a branch goes through the name. */
export function isCut({ x, y, w, h }: Box, { from, to }: Pick<Piece, "from" | "to">, air = 1.5) {
  let [first, last] = [0, 1]
  for (const [at, by, low, high] of [
    [from.x, to.x - from.x, x - air, x + w + air],
    [from.y, to.y - from.y, y - air, y + h + air],
  ]) {
    if (abs(by) < 1e-9) {
      if (at < low || at > high) return false
      continue
    }
    const [a, b] = [(low - at) / by, (high - at) / by]
    first = max(first, min(a, b))
    last = min(last, max(a, b))
  }
  return first <= last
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
type Choice = Placed & { cost: number }

/**
 * Places the names in the order of `wishes`. `dots` and `branches` are all that can be seen, `covered` is what lies over
 * the map, and `last` says where each name stood before.
 */
export function placeNames(
  wishes: Wish[],
  around: Around,
  last: (id: string) => Side | undefined,
): Map<string, Placed> {
  const choicesOf = choicesIn(around, last)
  let best = new Map<string, Placed>()
  let least = Infinity
  // What has to be seen goes farther away only if it cannot be seen otherwise.
  for (const isLast of [false, true]) {
    if (isLast && wishes.every(({ must, dot }) => !must || best.has(dot.id))) break
    const known = new Map<Wish, Choice[]>()
    let order = wishes
    for (let round = 0; round < ROUNDS; round++) {
      const names = new Grid<Box>()
      const placed = new Map<string, Placed>()
      const left = new Set<Wish>()
      let lost = 0
      for (const wish of order) {
        let choices = known.get(wish)
        if (!choices) known.set(wish, (choices = choicesOf(wish, isLast)))
        const choice = choices.find(
          ({ box }) => !names.some(wide(box, wish), (other) => touch(other, wide(box, wish))),
        )
        if (choice) {
          names.add(choice.box, choice.box)
          placed.set(wish.dot.id, choice)
          if (wish.must) lost += choice.cost / HARM
          // Perhaps there is a better one if it chooses first.
          if (isLast && choice.cost >= HIDDEN) left.add(wish)
        } else if (wish.must) {
          left.add(wish)
          lost += 1000
        } else if (choices.length && !wish.clear) {
          left.add(wish)
          lost += wish.worth ?? 1
        }
      }
      if (lost < least) [best, least] = [placed, lost]
      if (!left.size) break
      // Who would have had room without the others chooses before them next time.
      order = [...left, ...order.filter((wish) => !left.has(wish))]
    }
  }
  return best
}

/** With the air around it, so that two beside each other are not read as one. In rows there is enough already. */
const wide = ({ x, y, w, h }: Box, { side }: Wish): Box =>
  side ? { x, y, w, h } : { x: x - 12, y: y - 2, w: w + 24, h: h + 4 }

/** The sides where a name can stand as far as dots and branches go, the best one first. */
function choicesIn({ size, dots, branches, covered }: Around, last: (id: string) => Side | undefined) {
  const grid = new Grid<Dot>()
  for (const dot of dots) {
    const r = dot.r + 2
    grid.add(dot, { x: dot.x - r, y: dot.y - r, w: 2 * r, h: 2 * r })
  }
  const lines = new Grid<Piece>()
  for (const piece of branches) {
    const [{ x, y }, to] = [piece.from, piece.to]
    lines.add(piece, { x: min(x, to.x), y: min(y, to.y), w: abs(x - to.x), h: abs(y - to.y) })
  }
  const isInside = (box: Box) =>
    box.x >= EDGE && box.y >= EDGE && box.x + box.w <= size.w - EDGE && box.y + box.h <= size.h - EDGE
  const choicesAt = (wish: Wish, gap: number, isLast: boolean): Choice[] => {
    const { dot, size: own, must, alone, clear, found, side: only } = wish
    const before = last(dot.id)
    const choices: Choice[] = []
    for (const side of only ? [only] : clear ? BESIDE : isLast ? [...SIDES, ...SLID] : SIDES) {
      let cost = COST[side] - (side === before ? STAYS : 0) + (isLast ? gap - GAP : 0)
      const box = boxAt(side, dot, own, gap)
      if (!isInside(box) || covered.some((one) => touch(one, box, 4))) continue
      const isBad = grid.some(box, (other) => {
        if (other.id === dot.id || !isUnder(other, box)) return false
        cost += other.of === dot.id ? OWN : other.isHub ? HIDDEN : FOREIGN
        if (alone || other.isMeant || (other.isHub && !isLast)) return true
        return other.of !== dot.id && !must
      })
      if (isBad) continue
      const isCrossed =
        !only &&
        lines.some(box, (piece) => {
          if (!isCut(box, piece)) return false
          const isOwn = piece.id === dot.id || piece.of === dot.id
          cost += isOwn || found ? LINE * (1 + piece.r) : ACROSS
          return clear === true || !(isOwn || found || must)
        })
      if (!isCrossed) choices.push({ side, box, gap, cost })
    }
    return choices
  }
  return (wish: Wish, isLast: boolean) => {
    const gaps = isLast && wish.must && !wish.side ? GAPS : [wish.gap ?? GAP]
    return gaps.flatMap((gap) => choicesAt(wish, gap, gaps === GAPS)).sort((a, b) => a.cost - b.cost)
  }
}
