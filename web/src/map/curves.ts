// The lines of the map: how a branch bends, and where it goes.

import type { Point } from "./layout"

/** A branch from one dot to the next: where it begins and ends, and the two points that bend it. */
export type Curve = [Point, Point, Point, Point]

const between = (a: Point, b: Point, part: number): Point => ({
  x: a.x + (b.x - a.x) * part,
  y: a.y + (b.y - a.y) * part,
})

/** On the map every branch is straight, so that no two of them can cross. */
export const straight = (from: Point, to: Point): Curve => [
  from,
  between(from, to, 0.3),
  between(from, to, 0.62),
  to,
]

/**
 * In rows it leaves to the side, is level as far as the `stem`, and arrives level with the name. `tidy`: how much of the
 * way from the map it is there.
 */
export function curveOf(hub: Point, to: Point, stem: number, tidy = 1): Curve {
  const from = { x: hub.x + Math.sign(to.x - hub.x) * stem * tidy, y: hub.y }
  const free = straight(from, to)
  const side = to.x - from.x
  const level: Curve = [from, { x: from.x + side * 0.5, y: from.y }, { x: to.x - side * 0.5, y: to.y }, to]
  return [from, between(free[1], level[1], tidy), between(free[2], level[2], tidy), to]
}

/** To one that lies below, from under the name. */
export function hanging({ x, y }: Point, to: Point & { r: number }, under: number): Curve {
  const [top, end] = [y + under, to.y - to.r - 3]
  const high = end - top
  return [
    { x, y: top },
    { x, y: top + high * 0.7 },
    { x: to.x, y: end - high * 0.75 },
    { x: to.x, y: end },
  ]
}

/** Through the open, in a wide bow. */
export function swung(from: Point, to: Point): Curve {
  const [dx, dy] = [to.x - from.x, to.y - from.y]
  const by = (part: number): Point => ({
    x: from.x + dx * part - dy * 0.1,
    y: from.y + dy * part + dx * 0.1,
  })
  return [from, by(0.3), by(0.7), to]
}
