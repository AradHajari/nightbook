export type Box = { x: number; y: number; w: number; h: number }
export type Line = { ax: number; ay: number; bx: number; by: number }

const CELL = 48

export const overlap = (a: Box, b: Box) =>
  a.x < b.x + b.w && b.x < a.x + a.w && a.y < b.y + b.h && b.y < a.y + a.h

export const grow = ({ x, y, w, h }: Box, dx: number, dy = dx): Box => ({
  x: x - dx,
  y: y - dy,
  w: w + 2 * dx,
  h: h + 2 * dy,
})

export function inside(a: Box, area: Box) {
  return a.x >= area.x && a.y >= area.y && a.x + a.w <= area.x + area.w && a.y + a.h <= area.y + area.h
}

/** How far a point is from a box. */
export function distance(box: Box, x: number, y: number) {
  const dx = Math.max(box.x - x, 0, x - box.x - box.w)
  const dy = Math.max(box.y - y, 0, y - box.y - box.h)
  // `Math.hypot` takes ten times as long.
  return Math.sqrt(dx * dx + dy * dy)
}

/** Whether a line goes through a box. */
export function crosses({ ax, ay, bx, by }: Line, box: Box) {
  let [from, to] = [0, 1]
  for (const [start, way, low, size] of [
    [ax, bx - ax, box.x, box.w],
    [ay, by - ay, box.y, box.h],
  ]) {
    if (way === 0) {
      if (start < low || start > low + size) return false
      continue
    }
    const [one, other] = [(low - start) / way, (low + size - start) / way]
    from = Math.max(from, Math.min(one, other))
    to = Math.min(to, Math.max(one, other))
  }
  return from < to
}

/** Where a line goes: small boxes along it instead of one large one around it. */
export function alongside({ ax, ay, bx, by }: Line, size = CELL) {
  const parts = Math.ceil(Math.max(Math.abs(bx - ax), Math.abs(by - ay)) / size) || 1
  return Array.from({ length: parts }, (_, i): Box => {
    const [x, y] = [ax + ((bx - ax) * i) / parts, ay + ((by - ay) * i) / parts]
    const [toX, toY] = [ax + ((bx - ax) * (i + 1)) / parts, ay + ((by - ay) * (i + 1)) / parts]
    return { x: Math.min(x, toX), y: Math.min(y, toY), w: Math.abs(toX - x), h: Math.abs(toY - y) }
  })
}

/** Things sorted into cells, so that asking what is in the way stays cheap in a crowd. */
export class Crowd<T> {
  private readonly cells: (T[] | undefined)[] = []
  private readonly columns: number
  private readonly area: Box

  constructor(area: Box) {
    this.area = area
    this.columns = Math.ceil(area.w / CELL) + 1
  }

  /** What is outside of the area is in the way of nothing. */
  private cellsOf({ x, y, w, h }: Box) {
    const { area } = this
    return {
      left: Math.max(0, Math.floor((x - area.x) / CELL)),
      right: Math.min(this.columns - 1, Math.floor((x + w - area.x) / CELL)),
      top: Math.max(0, Math.floor((y - area.y) / CELL)),
      bottom: Math.floor((Math.min(y + h, area.y + area.h) - area.y) / CELL),
    }
  }

  add(box: Box, item: T) {
    const { left, right, top, bottom } = this.cellsOf(box)
    for (let row = top; row <= bottom; row++)
      for (let at = row * this.columns + left; at <= row * this.columns + right; at++)
        (this.cells[at] ??= []).push(item)
  }

  /** `box` is the one it was added with. */
  remove(box: Box, item: T) {
    const { left, right, top, bottom } = this.cellsOf(box)
    for (let row = top; row <= bottom; row++) {
      for (let at = row * this.columns + left; at <= row * this.columns + right; at++) {
        const cell = this.cells[at]!
        cell.splice(cell.indexOf(item), 1)
      }
    }
  }

  some(box: Box, is: (item: T) => boolean) {
    const { left, right, top, bottom } = this.cellsOf(box)
    for (let row = top; row <= bottom; row++) {
      for (let at = row * this.columns + left; at <= row * this.columns + right; at++) {
        const cell = this.cells[at]
        if (cell) for (const item of cell) if (is(item)) return true
      }
    }
    return false
  }
}
