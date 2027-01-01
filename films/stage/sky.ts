// The night behind the map, and the light between a terminal and a memory.

import { clamp, during, land } from "./time"

const SKY = "#080910"
const DUST = "#f3f0ea"
const LIGHT = "#9d90ff"
const TAU = Math.PI * 2

export type Point = { x: number; y: number }

/** The same numbers every time. */
function chance(seed: number) {
  let a = seed
  return () => {
    a = (a + 0x6d2b79f5) | 0
    let t = Math.imul(a ^ (a >>> 15), 1 | a)
    t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t
    return ((t ^ (t >>> 14)) >>> 0) / 2 ** 32
  }
}

/** Gives a canvas as large as the stage. */
export function paintOn(stage: HTMLElement, width: number, height: number) {
  const canvas = stage.appendChild(document.createElement("canvas"))
  canvas.width = width * devicePixelRatio
  canvas.height = height * devicePixelRatio
  const paint = canvas.getContext("2d")!
  paint.scale(devicePixelRatio, devicePixelRatio)
  return paint
}

export function paintNight(paint: CanvasRenderingContext2D, width: number, height: number) {
  paint.fillStyle = SKY
  paint.fillRect(0, 0, width, height)
  paint.fillStyle = DUST
  const random = chance(7)
  for (let i = 0; i < 190; i++) {
    paint.globalAlpha = 0.5 * (0.15 + 0.85 * random() ** 3)
    paint.beginPath()
    paint.arc(random() * width, random() * height, 0.5 + random() * 0.7, 0, TAU)
    paint.fill()
  }
}

/** A soft light, which ends without an edge. */
function glow(paint: CanvasRenderingContext2D, { x, y }: Point, r: number, strength: number) {
  const light = paint.createRadialGradient(x, y, 0, x, y, r)
  for (const [at, part] of [
    [0, 1],
    [0.15, 0.78],
    [0.35, 0.4],
    [0.6, 0.13],
    [0.8, 0.03],
    [1, 0],
  ])
    light.addColorStop(at, `color-mix(in srgb, ${LIGHT} ${part * strength * 100}%, transparent)`)
  paint.fillStyle = light
  paint.fillRect(x - r, y - r, 2 * r, 2 * r)
}

/** How long the light is on its way. */
export const TRAVEL = 850

/** A thread of light goes from one point to the other. Its front is bright, and its tail fades. */
export function thread(paint: CanvasRenderingContext2D, from: Point, to: Point, part: number, gone: number) {
  if (part <= 0 || gone >= 1) return
  const middle = (from.x + to.x) / 2
  const at = (t: number): Point => {
    const s = 1 - t
    return {
      x: s ** 3 * from.x + 3 * s * s * t * middle + 3 * s * t * t * middle + t ** 3 * to.x,
      y: s ** 3 * from.y + 3 * s * s * t * from.y + 3 * s * t * t * to.y + t ** 3 * to.y,
    }
  }
  const [a, b] = [at(gone), at(part)]
  const light = paint.createLinearGradient(a.x, a.y, b.x, b.y)
  light.addColorStop(0, `color-mix(in srgb, ${LIGHT} 8%, transparent)`)
  light.addColorStop(1, LIGHT)
  paint.globalAlpha = 1
  paint.strokeStyle = light
  paint.lineWidth = 3
  paint.lineCap = "round"
  paint.beginPath()
  paint.moveTo(a.x, a.y)
  for (let i = 1; i <= 60; i++) {
    const { x, y } = at(gone + ((part - gone) * i) / 60)
    paint.lineTo(x, y)
  }
  paint.stroke()
  if (part < 1) glow(paint, b, 20, 1)
}

/** A memory shines, `lit` from 0 to 1, and a ring leaves it from `since` on. */
export function shine(paint: CanvasRenderingContext2D, at: Point, r: number, lit: number, now: number, since: number) {
  if (lit > 0) glow(paint, at, r * 7, 0.85 * lit)
  const ring = during(now, since, 1400, land)
  if (ring <= 0 || ring >= 1) return
  paint.globalAlpha = 0.7 * (1 - ring)
  paint.strokeStyle = LIGHT
  paint.lineWidth = 2.5
  paint.beginPath()
  paint.arc(at.x, at.y, r + ring * 120, 0, TAU)
  paint.stroke()
  paint.globalAlpha = clamp(1)
}
