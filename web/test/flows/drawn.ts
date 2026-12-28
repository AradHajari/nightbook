import type { Page } from "@playwright/test"

export type Name = { text: string; large: boolean; alpha: number; x: number; y: number; w: number }
export type Star = { x: number; y: number; r: number; alpha: number }
declare global {
  interface Window {
    /** The map as it was drawn, one after the other. `rings` are the dashed ones around what glows. */
    pictures: { names: Name[]; stars: Star[]; rings: Star[] }[]
  }
}

/** Notes what is drawn on every map of a page, also in the frames of a chat. */
export const readMap = (page: Page) =>
  page.addInitScript(() => {
    window.pictures = []
    const paint = CanvasRenderingContext2D.prototype
    const { clearRect, fillText, beginPath, arc, fill, stroke } = paint
    let circle: Star | null = null
    paint.clearRect = function (...box) {
      window.pictures.push({ names: [], stars: [], rings: [] })
      clearRect.apply(this, box)
    }
    paint.fillText = function (text, x, y) {
      const w = this.measureText(text).width
      const left = this.textAlign === "center" ? x - w / 2 : this.textAlign === "right" ? x - w : x
      const name = { text, large: this.font.startsWith("600"), alpha: this.globalAlpha, x: left, y, w }
      window.pictures.at(-1)?.names.push(name)
      fillText.call(this, text, x, y)
    }
    paint.beginPath = function () {
      circle = null
      beginPath.call(this)
    }
    paint.arc = function (x, y, r, ...angles) {
      circle = this.canvas.isConnected ? { x, y, r, alpha: this.globalAlpha } : null
      arc.call(this, x, y, r, ...angles)
    }
    paint.fill = function (...how: unknown[]) {
      if (circle) window.pictures.at(-1)?.stars.push(circle)
      Reflect.apply(fill, this, how)
    }
    paint.stroke = function (...how: unknown[]) {
      if (circle && this.getLineDash().length) window.pictures.at(-1)?.rings.push(circle)
      Reflect.apply(stroke, this, how)
    }
  })
