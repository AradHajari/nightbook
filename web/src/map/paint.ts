import type { Box } from "./camera"
import type { Curve } from "./curves"
import { css, mix, type Ink, type Rgb } from "./ink"
import type { Side } from "./labels"
import type { Point } from "./layout"
import { widthOf } from "./text"

const { PI, hypot } = Math

export function thin(paint: Path2D, [from, a, b, to]: Curve) {
  paint.moveTo(from.x, from.y)
  paint.bezierCurveTo(a.x, a.y, b.x, b.y, to.x, to.y)
}

/** From the dot to where its curve begins, and along that. */
export function stemmed(paint: Path2D, hub: Point, curve: Curve) {
  paint.moveTo(hub.x, hub.y)
  paint.lineTo(curve[0].x, curve[0].y)
  thin(paint, curve)
}

/** To one of many rows below each other: all of them share the way down. */
export function hooked(paint: Path2D, hub: Point, to: Point, stem: number) {
  const side = Math.sign(to.x - hub.x)
  const x = hub.x + side * stem
  const r = Math.min(stem, Math.abs(to.x - x), (to.y - hub.y) / 2, 14)
  paint.moveTo(hub.x, hub.y)
  paint.lineTo(x - side * r, hub.y)
  paint.quadraticCurveTo(x, hub.y, x, hub.y + r)
  paint.lineTo(x, to.y - r)
  paint.quadraticCurveTo(x, to.y, x + side * r, to.y)
  paint.lineTo(to.x, to.y)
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
  /** It goes. */
  isStruck: boolean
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
  const { lines, count, line, colour, fromRight, isStruck } = name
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
    if (isStruck) {
      const wide = widthOf(text, font)
      const from = align === "left" ? x : align === "center" ? x - wide / 2 : x - wide
      paint.fillRect(from, y, wide, 1.25)
    }
    if (!isLast || !after) return
    const width = widthOf(text, font)
    const end = align === "left" ? x + width : align === "center" ? x - back + width / 2 : x - after
    paint.font = countFont(name)
    write(count, end + SPACE, y, "left", css(mix(ink.ground, ink.text, 0.6)))
  })
  paint.globalAlpha = 1
}
