import type { Point } from "./layout"

/** The point of the map in the middle of the window, and how many pixels one step of the map is. */
export type Camera = Point & { k: number }
export type Size = { w: number; h: number }
export type Box = Point & Size

const FARTHEST = 0.08
const CLOSEST = 4
/** A small map does not fill the window at any price. */
const FITTED = 1.35

const between = (low: number, value: number, high: number) => Math.min(high, Math.max(low, value))

export const onScreen = (camera: Camera, size: Size, { x, y }: Point): Point => ({
  x: (x - camera.x) * camera.k + size.w / 2,
  y: (y - camera.y) * camera.k + size.h / 2,
})

export const onMap = (camera: Camera, size: Size, { x, y }: Point): Point => ({
  x: (x - size.w / 2) / camera.k + camera.x,
  y: (y - size.h / 2) / camera.k + camera.y,
})

/** The box around all of these. */
export function boxOf(points: Point[]): Box {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { x, y } of points) {
    left = Math.min(left, x)
    right = Math.max(right, x)
    top = Math.min(top, y)
    bottom = Math.max(bottom, y)
  }
  return points.length ? { x: left, y: top, w: right - left, h: bottom - top } : { x: 0, y: 0, w: 0, h: 0 }
}

/** Shows all of `box` in the middle of `free`, the part of the window that nothing covers. `edge` is left around it. */
export function fit(box: Box, free: Box, size: Size, edge: Size, most = FITTED): Camera {
  const wide = Math.max(60, free.w - 2 * edge.w) / Math.max(1, box.w)
  const high = Math.max(60, free.h - 2 * edge.h) / Math.max(1, box.h)
  const k = between(FARTHEST, Math.min(wide, high), most)
  return centred({ x: box.x + box.w / 2, y: box.y + box.h / 2 }, free, size, k)
}

/** Shows the whole map, with the same margin on all sides. */
export function wholeOf(points: Point[], free: Box, size: Size) {
  const edge = Math.min(64, 0.08 * Math.min(free.w, free.h))
  return fit(boxOf(points), free, size, { w: edge, h: edge })
}

/** Puts a point of the map into the middle of `free`. */
export const centred = ({ x, y }: Point, free: Box, size: Size, k: number): Camera => ({
  k,
  x: x - (free.x + free.w / 2 - size.w / 2) / k,
  y: y - (free.y + free.h / 2 - size.h / 2) / k,
})

/** Zooms while what is under `at` stays there. */
export function zoomed(camera: Camera, factor: number, size: Size, at: Point): Camera {
  const k = between(FARTHEST, camera.k * factor, CLOSEST)
  const { x, y } = onMap(camera, size, at)
  return { k, x: x - (at.x - size.w / 2) / k, y: y - (at.y - size.h / 2) / k }
}

export const panned = (camera: Camera, dx: number, dy: number): Camera => ({
  ...camera,
  x: camera.x - dx / camera.k,
  y: camera.y - dy / camera.k,
})

/** Quick at first, and soft at the end. */
export const eased = (part: number) => 1 - (1 - part) ** 3

/** On the way from one to the other. `part` is eased already. */
export function glide(from: Camera, to: Camera, part: number): Camera {
  if (part >= 1) return to
  const mix = (a: number, b: number) => a + (b - a) * part
  return { x: mix(from.x, to.x), y: mix(from.y, to.y), k: Math.exp(mix(Math.log(from.k), Math.log(to.k))) }
}
