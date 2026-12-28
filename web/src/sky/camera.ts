import type { Box } from "./boxes"

/**
 * The point of the map in the middle of the canvas, and how many pixels one step of the map is. `tall` is how much more
 * that is downwards, so that the map fills a room of another shape. Notes stand at least `apart` steps from their star,
 * so that in a small window too there is room for their names.
 */
export type Camera = { x: number; y: number; scale: number; tall: number; apart: number }
type Point = { x: number; y: number }

export const CLOSEST = 4
export const FARTHEST = 0.05
const FITTED_CLOSEST = 1.25
/** So many pixels are between a star and its notes at least when the whole map is in view. */
const APART = 70
const TALL = { least: 0.75, most: 2.4 }

const between = (low: number, value: number, high: number) => Math.min(high, Math.max(low, value))

export function onScreen(
  { x: middleX, y: middleY, scale, tall }: Camera,
  width: number,
  height: number,
  x: number,
  y: number,
): [number, number] {
  return [(x - middleX) * scale + width / 2, (y - middleY) * scale * tall + height / 2]
}

export function onMap(
  { x: middleX, y: middleY, scale, tall }: Camera,
  width: number,
  height: number,
  x: number,
  y: number,
): [number, number] {
  return [(x - width / 2) / scale + middleX, (y - height / 2) / (scale * tall) + middleY]
}

/**
 * Where a note stands that the forces put at `at`, when its star is at `home`. What is far away hardly moves. `turn` is
 * how far it goes around its star, where another star would be in its place.
 */
export function apart({ apart, tall }: Camera, home: Point, at: Point, turn = 0): Point {
  const [dx, dy] = [at.x - home.x, (at.y - home.y) * tall]
  const far = Math.hypot(dx, dy) || 1
  const part = Math.sqrt(Math.hypot(far ** 2, apart ** 2)) / far
  const [cos, sin] = [Math.cos(turn) * part, Math.sin(turn) * part]
  return { x: home.x + dx * cos - dy * sin, y: home.y + (dx * sin + dy * cos) / tall }
}

/** The other way round: where the forces would have to put it. Nearer to its star than that it does not come. */
export function together({ apart, tall }: Camera, home: Point, at: Point): Point {
  const [dx, dy] = [at.x - home.x, at.y - home.y]
  const far = Math.hypot(dx, dy * tall) || 1
  const part = Math.sqrt(Math.sqrt(Math.max(1, far ** 4 - apart ** 4))) / far
  return { x: home.x + dx * part, y: home.y + dy * part }
}

/** Shows all of `bounds` inside `free`, the part of the canvas that nothing covers, and fills it. */
export function fit(bounds: Box, free: Box, width: number, height: number, closest = FITTED_CLOSEST): Camera {
  const tall = between(TALL.least, (free.h * bounds.w) / (free.w * bounds.h), TALL.most)
  const scale = between(FARTHEST, Math.min(free.w / bounds.w, free.h / (bounds.h * tall)), closest)
  return {
    scale,
    tall,
    apart: APART / scale,
    x: bounds.x + bounds.w / 2 - (free.x + free.w / 2 - width / 2) / scale,
    y: bounds.y + bounds.h / 2 - (free.y + free.h / 2 - height / 2) / (scale * tall),
  }
}

/** Zooms while the point under `x`, `y` stays where it is. */
export function zoom(
  camera: Camera,
  factor: number,
  width: number,
  height: number,
  x: number,
  y: number,
): Camera {
  const scale = between(FARTHEST, camera.scale * factor, CLOSEST)
  const [mapX, mapY] = onMap(camera, width, height, x, y)
  const down = scale * camera.tall
  return { ...camera, scale, x: mapX - (x - width / 2) / scale, y: mapY - (y - height / 2) / down }
}

/** Moves just enough to bring a part of the map into `free`, or its middle when it is larger. */
export function reveal(camera: Camera, part: Box, free: Box, width: number, height: number): Camera {
  const { scale, tall } = camera
  const [left, top] = onScreen(camera, width, height, part.x, part.y)
  const shift = (from: number, size: number, start: number, room: number) =>
    size > room ? from + size / 2 - (start + room / 2) : from - between(start, from, start + room - size)
  return {
    ...camera,
    x: camera.x + shift(left, part.w * scale, free.x, free.w) / scale,
    y: camera.y + shift(top, part.h * scale * tall, free.y, free.h) / (scale * tall),
  }
}

export function same(a: Camera, b: Camera) {
  const isNear = (one: number, other: number) => Math.abs(one / other - 1) < 0.001
  const isThere = Math.abs(a.x - b.x) < 0.5 && Math.abs(a.y - b.y) < 0.5
  return isThere && (["scale", "tall", "apart"] as const).every((part) => isNear(a[part], b[part]))
}

export function glide(from: Camera, to: Camera, part: number): Camera {
  const eased = part < 0.5 ? 4 * part ** 3 : 1 - (2 - 2 * part) ** 3 / 2
  const mix = (a: number, b: number) => a + (b - a) * eased
  const grow = (a: number, b: number) => Math.exp(mix(Math.log(a), Math.log(b)))
  return {
    x: mix(from.x, to.x),
    y: mix(from.y, to.y),
    tall: mix(from.tall, to.tall),
    scale: grow(from.scale, to.scale),
    apart: grow(from.apart, to.apart),
  }
}
