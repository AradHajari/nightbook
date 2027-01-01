import type { Box } from "./camera"
import type { Point } from "./layout"

/** Something that can be pressed: its dot, and its name if that is seen. */
export type Target = Point & { id: string; r: number; name: Box | null }

/** So near to a dot is near enough, for a mouse and for a finger. */
export const REACH = { fine: 11, coarse: 22 }

/** What is meant at a point. A name wins over a dot, and the nearest dot over the others. */
export function pick(targets: Target[], { x, y }: Point, reach = REACH.fine): string | null {
  let best: string | null = null
  let far = reach
  for (const { id, name, r, ...dot } of targets) {
    if (name && x > name.x - 4 && x < name.x + name.w + 4 && y > name.y - 4 && y < name.y + name.h + 4)
      return id
    const edge = Math.hypot(dot.x - x, dot.y - y) - r
    if (edge < far) [best, far] = [id, edge]
  }
  return best
}

export type Way = "ArrowUp" | "ArrowDown" | "ArrowLeft" | "ArrowRight"
const WAYS: Record<Way, Point> = {
  ArrowUp: { x: 0, y: -1 },
  ArrowDown: { x: 0, y: 1 },
  ArrowLeft: { x: -1, y: 0 },
  ArrowRight: { x: 1, y: 0 },
}

/** The next one in the direction of an arrow key: near, and not too far to the side. */
export function next<T extends Point & { id: string }>(all: T[], from: Point & { id: string }, way: Way) {
  const { x, y } = WAYS[way]
  let best: T | null = null
  let least = Infinity
  for (const one of all) {
    if (one.id === from.id) continue
    const [dx, dy] = [one.x - from.x, one.y - from.y]
    const along = dx * x + dy * y
    const aside = Math.abs(dx * y - dy * x)
    if (along <= 1 || aside > along * 3) continue
    const cost = along + aside * 2.2
    if (cost < least) [best, least] = [one, cost]
  }
  return best
}
