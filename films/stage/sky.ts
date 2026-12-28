// The night sky of the window, larger: the same dust, chart, threads and light, drawn by the same code.

import { night } from "../../web/src/sky/ink"
import { makeDust, makeHalo, paintChart } from "../../web/src/sky/paint"

export type Star = {
  x: number
  y: number
  r: number
  /** 0 is not there, 1 is a star at rest. */
  here: number
  /** 0 to 1: how much it shines at this moment. */
  lit: number
  /** 0 to 1: how far the ring that leaves it has come, or nothing. */
  ring?: number
}
/** A thread of light. It is drawn from the first point to the part `to`, and gone up to the part `from`. */
export type Thread = { path: [number, number][]; from: number; to: number; strength: number }

const DUST = 640
const TAU = Math.PI * 2

export class Night {
  private readonly behind: CanvasRenderingContext2D
  private readonly above: CanvasRenderingContext2D
  private readonly dust = makeDust(night, DUST, devicePixelRatio * 1.5)
  private readonly halo = makeHalo(night)
  private readonly glow = makeHalo({ ...night, needs: night.star })

  /** The threads of light are drawn above the page, everything else behind it. */
  constructor(
    behind: HTMLCanvasElement,
    above: HTMLCanvasElement,
    private readonly width: number,
    private readonly height: number,
  ) {
    const [first, second] = [behind, above].map((canvas) => {
      canvas.width = width * devicePixelRatio
      canvas.height = height * devicePixelRatio
      const paint = canvas.getContext("2d")!
      paint.scale(devicePixelRatio, devicePixelRatio)
      return paint
    })
    this.behind = first
    this.above = second
  }

  draw(middle: [number, number], stars: Star[], threads: Thread[]) {
    // A canvas does not tell what is on it, and a night that is there already is not painted again.
    const drawn = JSON.stringify([middle, stars, threads])
    if (this.behind.canvas.dataset.drawn === drawn) return
    this.behind.canvas.dataset.drawn = drawn
    const paint = this.behind
    paint.globalAlpha = 1
    paint.fillStyle = night.sky
    paint.fillRect(0, 0, this.width, this.height)
    const size = DUST * 1.5
    for (let x = 0; x < this.width; x += size)
      for (let y = 0; y < this.height; y += size) paint.drawImage(this.dust, x, y, size, size)
    paintChart(paint, night, ...middle, 1.05, 900)
    for (const star of stars) this.star(star)
    this.above.clearRect(0, 0, this.width, this.height)
    for (const thread of threads) this.thread(thread)
  }

  private thread({ path, from, to, strength }: Thread) {
    if (to <= from || !strength) return
    const paint = this.above
    const at = (part: number): [number, number] => {
      const [[ax, ay], [bx, by], [cx, cy], [dx, dy]] = path
      const rest = 1 - part
      const mix = (a: number, b: number, c: number, d: number) =>
        rest ** 3 * a + 3 * rest ** 2 * part * b + 3 * rest * part ** 2 * c + part ** 3 * d
      return [mix(ax, bx, cx, dx), mix(ay, by, cy, dy)]
    }
    // The front is bright and the tail fades.
    const light = paint.createLinearGradient(...at(from), ...at(to))
    light.addColorStop(0, `color-mix(in srgb, ${night.needs} 8%, transparent)`)
    light.addColorStop(1, night.needs)
    paint.globalAlpha = strength
    paint.lineWidth = 2.5
    paint.strokeStyle = light
    paint.beginPath()
    paint.moveTo(...at(from))
    for (let i = 1; i <= 60; i++) paint.lineTo(...at(from + ((to - from) * i) / 60))
    paint.stroke()
    if (to >= 1) return
    const [x, y] = at(to)
    paint.drawImage(this.glow, x - 16, y - 16, 32, 32)
  }

  private star({ x, y, r, here, lit, ring }: Star) {
    if (!here) return
    const paint = this.behind
    const reach = r * (3.2 + 5.5 * lit) * here
    paint.globalAlpha = here * (0.35 + 0.65 * lit)
    paint.drawImage(this.halo, x - reach, y - reach, reach * 2, reach * 2)
    paint.globalAlpha = here * lit * 0.9
    paint.drawImage(this.glow, x - reach / 2, y - reach / 2, reach, reach)
    paint.globalAlpha = here * (0.62 + 0.38 * lit)
    paint.fillStyle = night.core
    paint.beginPath()
    paint.arc(x, y, r * here * (1 + 0.22 * lit), 0, TAU)
    paint.fill()
    if (ring === undefined || ring <= 0 || ring >= 1) return
    paint.globalAlpha = 0.55 * (1 - ring)
    paint.strokeStyle = night.needs
    paint.lineWidth = 1.5
    paint.beginPath()
    paint.arc(x, y, r + ring * 150, 0, TAU)
    paint.stroke()
  }
}
