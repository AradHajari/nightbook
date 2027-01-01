import type { Box } from "./camera"
import { css, mix, type Ink, type Rgb } from "./ink"
import type { Side } from "./labels"
import type { Point } from "./layout"
import { widthOf } from "./text"

const { PI, hypot } = Math

/** A branch from one dot to the next: where it begins and ends, and the two points that bend it. */
type Curve = [Point, Point, Point, Point]

const between = (a: Point, b: Point, part: number): Point => ({
  x: a.x + (b.x - a.x) * part,
  y: a.y + (b.y - a.y) * part,
})

/**
 * `ahead` is the way in which the branch before went on, and this one leaves in nearly the same. In rows (`tidy`) it
 * leaves to the side, and arrives level with the name.
 */
export function curveOf(from: Point, to: Point, ahead: Point, tidy: number): Curve {
  const far = hypot(to.x - from.x, to.y - from.y)
  const free: Curve = [
    from,
    { x: from.x + ahead.x * far * 0.3, y: from.y + ahead.y * far * 0.3 },
    between(from, to, 0.62),
    to,
  ]
  if (!tidy) return free
  const side = to.x - from.x
  const level: Curve = [from, { x: from.x + side * 0.42, y: from.y }, { x: to.x - side * 0.5, y: to.y }, to]
  return tidy === 1 ? level : [from, between(free[1], level[1], tidy), between(free[2], level[2], tidy), to]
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

export function pointOn([from, a, b, to]: Curve, part: number): Point {
  const rest = 1 - part
  const [w0, w1, w2, w3] = [rest ** 3, 3 * rest * rest * part, 3 * rest * part * part, part ** 3]
  return {
    x: from.x * w0 + a.x * w1 + b.x * w2 + to.x * w3,
    y: from.y * w0 + a.y * w1 + b.y * w2 + to.y * w3,
  }
}

export function thin(paint: Path2D, [from, a, b, to]: Curve) {
  paint.moveTo(from.x, from.y)
  paint.bezierCurveTo(a.x, a.y, b.x, b.y, to.x, to.y)
}

const sideways = (from: Point, to: Point): Point => {
  const [x, y] = [to.x - from.x, to.y - from.y]
  const far = hypot(x, y) || 1
  return { x: -y / far, y: x / far }
}

/** Like the branch of a tree: wide where it begins. */
export function tapered(paint: Path2D, [from, a, b, to]: Curve, first: number, last: number) {
  const [n, m] = [sideways(from, a), sideways(b, to)]
  const [wide, less] = [first * 0.62 + last * 0.38, first * 0.3 + last * 0.7]
  const at = ({ x, y }: Point, by: Point, w: number) => [x + by.x * w, y + by.y * w] as const
  paint.moveTo(...at(from, n, first))
  paint.bezierCurveTo(...at(a, n, wide), ...at(b, m, less), ...at(to, m, last))
  paint.lineTo(...at(to, m, -last))
  paint.bezierCurveTo(...at(b, m, -less), ...at(a, n, -wide), ...at(from, n, -first))
}

const GLOW = 64
const glows = new Map<string, HTMLCanvasElement>()

/** Soft light, drawn once for each colour. */
export function glowOf(colour: Rgb) {
  const key = css(colour)
  const known = glows.get(key)
  if (known) return known
  const canvas = document.createElement("canvas")
  canvas.width = canvas.height = 2 * GLOW
  const paint = canvas.getContext("2d")!
  const light = paint.createRadialGradient(GLOW, GLOW, 0, GLOW, GLOW, GLOW)
  const [r, g, b] = colour
  for (const [at, a] of [
    [0, 1],
    [0.25, 0.62],
    [0.5, 0.25],
    [0.75, 0.06],
    [1, 0],
  ]) {
    light.addColorStop(at, `rgb(${r} ${g} ${b} / ${a})`)
  }
  paint.fillStyle = light
  paint.fillRect(0, 0, 2 * GLOW, 2 * GLOW)
  glows.set(key, canvas)
  return canvas
}

export function disc(paint: CanvasRenderingContext2D, { x, y }: Point, r: number) {
  paint.beginPath()
  paint.arc(x, y, r, 0, 2 * PI)
}

export type Name = {
  lines: string[]
  /** How many are in it, said behind it. */
  count: string
  weight: number
  family: string
  size: number
  line: number
  colour: Rgb
  fromRight: boolean
}

export const fontOf = ({ weight, size, family }: Name) => `${weight} ${size}px ${family}`

/** Between a name and how many are in it. */
const SPACE = 6

export function sizeOf(name: Name) {
  const font = fontOf(name)
  const widths = name.lines.map((line) => widthOf(line, font))
  if (name.count) widths[widths.length - 1] += SPACE + widthOf(name.count, countFont(name))
  return { w: Math.ceil(Math.max(...widths)), h: name.lines.length * name.line }
}

const countFont = ({ size, family }: Name) => `450 ${size - 1}px ${family}`

/** A name in its box, with a rim in the colour of the ground, so that a branch behind it does not cross it. */
export function writeName(
  paint: CanvasRenderingContext2D,
  name: Name,
  box: Box,
  side: Side,
  alpha: number,
  ink: Ink,
) {
  const { lines, count, line, colour, fromRight } = name
  const isLeft = side === "left" || side === "sw" || side === "nw"
  const isMiddle = side === "below" || side === "above" || side === "low" || side === "high"
  const isOne = lines.length === 1
  const align = isMiddle ? "center" : (isLeft && isOne) || (fromRight && !isOne) || isLeft ? "right" : "left"
  const x = align === "center" ? box.x + box.w / 2 : align === "right" ? box.x + box.w : box.x
  paint.globalAlpha = alpha
  paint.textBaseline = "middle"
  paint.direction = fromRight ? "rtl" : "ltr"
  paint.lineJoin = "round"
  paint.lineWidth = 5
  paint.strokeStyle = css(ink.ground)
  const font = fontOf(name)
  const after = count ? SPACE + widthOf(count, countFont(name)) : 0
  const write = (text: string, at: number, y: number, way: CanvasTextAlign, fill: string) => {
    paint.textAlign = way
    paint.strokeText(text, at, y)
    paint.fillStyle = fill
    paint.fillText(text, at, y)
  }
  lines.forEach((text, i) => {
    const y = box.y + (i + 0.5) * line + 0.5
    const isLast = i === lines.length - 1
    paint.font = font
    const back = isLast && after ? (align === "right" ? after : align === "center" ? after / 2 : 0) : 0
    write(text, x - back, y, align, css(colour))
    if (!isLast || !after) return
    const width = widthOf(text, font)
    const end = align === "left" ? x + width : align === "center" ? x - back + width / 2 : x - after
    paint.font = countFont(name)
    write(count, end + SPACE, y, "left", css(mix(ink.ground, ink.text, 0.6)))
  })
  paint.globalAlpha = 1
}
