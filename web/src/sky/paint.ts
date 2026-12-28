import type { Ink } from "./ink"
import { isLarge, type Mark } from "./graph"
import type { Box } from "./boxes"
import { readsFromRight } from "./names"
import { seeded } from "./seeded"

const TAU = Math.PI * 2
export const NAME_FONT = '"Inter Tight Variable", "Inter Tight", sans-serif'

/** A mark as it is drawn now: in pixels, partly grown, partly dimmed. `glow`: from 0 to 1, for what waits. */
export type Dot = { mark: Mark; x: number; y: number; r: number; alpha: number; glow: number }

/** Whether a dot would lie on a name, or so near to it that it looks like a part of it. */
export const isUnder = ({ x, y, r }: Dot, box: Box) =>
  x > box.x - r - 2 && x < box.x + box.w + r + 2 && y > box.y - r - 2 && y < box.y + box.h + r + 2

type Paint = CanvasRenderingContext2D

/** The faint grid of a star chart: rings and hour lines around the middle. */
export function paintChart(paint: Paint, ink: Ink, x: number, y: number, scale: number, reach: number) {
  paint.strokeStyle = ink.chart
  paint.lineWidth = 1
  const rings = Math.ceil(reach / 150)
  for (let ring = 1; ring <= rings; ring++) {
    paint.globalAlpha = ink.chartStrength * (1 - ((ring - 1) / (rings + 1)) * 0.6)
    paint.beginPath()
    paint.arc(x, y, ring * 150 * scale, 0, TAU)
    paint.stroke()
  }
  paint.globalAlpha = ink.chartStrength * 0.6
  paint.beginPath()
  const edge = rings * 150 * scale
  for (let tick = 0; tick < 72; tick++) {
    const [cos, sin] = [Math.cos((tick / 72) * TAU), Math.sin((tick / 72) * TAU)]
    paint.moveTo(x + cos * edge, y + sin * edge)
    paint.lineTo(x + cos * (edge + 6), y + sin * (edge + 6))
  }
  for (let hour = 0; hour < 12; hour++) {
    const [cos, sin] = [Math.cos((hour / 12) * TAU), Math.sin((hour / 12) * TAU)]
    paint.moveTo(x + cos * 150 * scale, y + sin * 150 * scale)
    paint.lineTo(x + cos * rings * 150 * scale, y + sin * rings * 150 * scale)
  }
  paint.stroke()
}

/** Dust far behind the map, drawn once and then only moved. */
export function makeDust(ink: Ink, size: number, density: number) {
  const tile = document.createElement("canvas")
  tile.width = tile.height = size * density
  const paint = tile.getContext("2d")!
  paint.scale(density, density)
  paint.fillStyle = ink.star
  const random = seeded("dust")
  for (let i = 0; i < size / 5; i++) {
    paint.globalAlpha = ink.dust * (0.15 + 0.85 * random() ** 3)
    paint.beginPath()
    paint.arc(random() * size, random() * size, 0.35 + random() * 0.4, 0, TAU)
    paint.fill()
  }
  return tile
}

export function makeHalo(ink: Ink) {
  const halo = document.createElement("canvas")
  halo.width = halo.height = 128
  const paint = halo.getContext("2d")!
  const light = paint.createRadialGradient(64, 64, 0, 64, 64, 64)
  // Eased by hand: a plain gradient ends in a visible edge.
  for (const [at, strength] of [
    [0, 1],
    [0.15, 0.78],
    [0.35, 0.4],
    [0.6, 0.13],
    [0.8, 0.03],
    [1, 0],
  ]) {
    light.addColorStop(at, `color-mix(in srgb, ${ink.needs} ${strength * 100}%, transparent)`)
  }
  paint.fillStyle = light
  paint.fillRect(0, 0, 128, 128)
  return halo
}

/** Threads stop short of the marks they join, as on a printed chart. `bent`: from 0 to 1, how far they leave sideways. */
export function paintThread(paint: Paint, from: Dot, to: Dot, bent = 0) {
  const [dx, dy] = [to.x - from.x, to.y - from.y]
  const far = Math.hypot(dx, dy)
  if (far - from.r - to.r < 10) return
  if (!bent) {
    const [start, end] = [(from.r + 4) / far, 1 - (to.r + 4) / far]
    paint.moveTo(from.x + dx * start, from.y + dy * start)
    paint.lineTo(from.x + dx * end, from.y + dy * end)
    return
  }
  const side = Math.sign(dx) * bent
  const [ax, bx] = [from.x + side * (from.r + 4), to.x - side * (to.r + 7)]
  const middle = (ax + bx) / 2
  paint.moveTo(ax, from.y)
  paint.bezierCurveTo(middle, from.y, middle, to.y, bx, to.y)
}

/** So far a line stays from the rim of a star that it passes. */
const CLEAR = 7

/** Between two notes that disagree. A star in the way would look like the one they are about, so the line goes around. */
export function paintBow(paint: Paint, from: Dot, to: Dot, stars: Dot[]) {
  const [dx, dy] = [to.x - from.x, to.y - from.y]
  const far = Math.hypot(dx, dy)
  if (far - from.r - to.r < 10) return
  let bow = 0
  for (const { x, y, r } of stars) {
    const along = ((x - from.x) * dx + (y - from.y) * dy) / far ** 2
    const aside = ((x - from.x) * dy - (y - from.y) * dx) / far
    const missing = r + CLEAR - Math.abs(aside)
    if (along < 0.1 || along > 0.9 || missing <= 0) continue
    const wanted = missing / (2 * along * (1 - along))
    if (wanted > Math.abs(bow)) bow = aside > 0 ? -wanted : wanted
  }
  if (!bow) return paintThread(paint, from, to)
  const at = { x: (from.x + to.x) / 2 + (dy / far) * bow, y: (from.y + to.y) / 2 - (dx / far) * bow }
  const towards = (one: Dot) => {
    const long = Math.hypot(at.x - one.x, at.y - one.y)
    const part = (one.r + 4) / long
    return { x: one.x + (at.x - one.x) * part, y: one.y + (at.y - one.y) * part }
  }
  const [start, end] = [towards(from), towards(to)]
  paint.moveTo(start.x, start.y)
  paint.quadraticCurveTo(at.x, at.y, end.x, end.y)
}

export function paintDot(paint: Paint, ink: Ink, { mark, x, y, r, alpha, glow }: Dot) {
  paint.globalAlpha = alpha * mark.bright
  if (mark.kind === "session") {
    paint.fillStyle = ink.sky
    paint.strokeStyle = ink.star
    paint.lineWidth = 1.1
    paint.beginPath()
    paint.arc(x, y, r, 0, TAU)
    paint.fill()
    paint.stroke()
    return
  }
  paint.fillStyle = isLarge(mark) ? starlight(paint, ink, x, y, r) : ink.star
  paint.beginPath()
  paint.arc(x, y, r, 0, TAU)
  paint.fill()
  if (!glow) return
  paint.globalAlpha = alpha * glow
  paint.strokeStyle = ink.needs
  paint.lineWidth = 1.4
  paint.setLineDash([(r + 4.5) * 0.42, (r + 4.5) * 0.3655])
  paint.beginPath()
  paint.arc(x, y, r + 4.5, 0, TAU)
  paint.stroke()
  paint.setLineDash([])
}

/** A little brighter in the middle, as a star is. It stays inside its edge: light around a mark means it needs you. */
function starlight(paint: Paint, ink: Ink, x: number, y: number, r: number) {
  const light = paint.createRadialGradient(x, y, 0, x, y, r)
  light.addColorStop(0, ink.core)
  light.addColorStop(0.45, ink.star)
  light.addColorStop(1, ink.limb)
  return light
}

export function paintRing(paint: Paint, ink: Ink, x: number, y: number, r: number, alpha: number) {
  paint.globalAlpha = alpha
  paint.strokeStyle = ink.name
  paint.lineWidth = 1.25
  paint.beginPath()
  paint.arc(x, y, r, 0, TAU)
  paint.stroke()
}

/** A name of one or two lines. It interrupts what lies behind it. */
export function paintName(
  paint: Paint,
  ink: Ink,
  { x, y, w, h }: Box,
  { lines, font, align, colour }: { lines: string[]; font: string; align: CanvasTextAlign; colour: string },
) {
  paint.font = font
  paint.textAlign = align
  paint.direction = readsFromRight(lines[0]) ? "rtl" : "ltr"
  paint.lineJoin = "round"
  paint.lineWidth = 4
  paint.strokeStyle = ink.sky
  paint.fillStyle = colour
  const at = align === "center" ? x + w / 2 : align === "right" ? x + w : x
  const middle = (i: number) => y + (h / lines.length) * (i + 0.5) + 0.5
  lines.forEach((line, i) => paint.strokeText(line, at, middle(i)))
  lines.forEach((line, i) => paint.fillText(line, at, middle(i)))
}
