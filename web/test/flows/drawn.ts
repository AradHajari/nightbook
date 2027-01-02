import { expect, type Page } from "@playwright/test"

type Text = { text: string; x: number; y: number; w: number; h: number; alpha: number }
type Disc = { x: number; y: number; r: number; alpha: number }
declare global {
  interface Window {
    /** What the last picture of the map consists of. */
    picture: { texts: Text[]; discs: Disc[] }
  }
}

/** Notes what is drawn on the map, so that a test can read it and press on a name. */
export const readMap = (page: Page) =>
  page.addInitScript(() => {
    if (window.picture) return
    window.picture = { texts: [], discs: [] }
    const paint = CanvasRenderingContext2D.prototype
    const { clearRect, fillText, arc } = paint
    /** What changed has a map of its own, over that of the window. */
    const isMap = (canvas: HTMLCanvasElement) =>
      canvas.parentElement?.classList.contains("map") &&
      (canvas.closest(".compare") || !document.querySelector(".compare"))
    paint.clearRect = function (...box) {
      if (isMap(this.canvas)) window.picture = { texts: [], discs: [] }
      clearRect.apply(this, box)
    }
    paint.fillText = function (text, x, y) {
      const w = this.measureText(text).width
      const h = Number(/([\d.]+)px/.exec(this.font)![1])
      const left = this.textAlign === "center" ? x - w / 2 : this.textAlign === "right" ? x - w : x
      if (isMap(this.canvas))
        window.picture.texts.push({ text, x: left, y: y - h / 2, w, h, alpha: this.globalAlpha })
      fillText.call(this, text, x, y)
    }
    paint.arc = function (x, y, r, ...angles) {
      if (isMap(this.canvas)) window.picture.discs.push({ x, y, r, alpha: this.globalAlpha })
      arc.call(this, x, y, r, ...angles)
    }
  })

/** Waits until the map stands still: two pictures, some time apart, are the same. */
export async function settled(page: Page) {
  let before = ""
  await expect
    .poll(async () => {
      const now = JSON.stringify(await page.evaluate(() => window.picture))
      const isSame = now === before && now.length > 40
      before = now
      return isSame
    })
    .toBe(true)
}

/** The names that can be read now. `least`: how bright they have to be for that. */
export const names = async (page: Page, least = 0.6) => {
  await settled(page)
  const { texts } = await page.evaluate(() => window.picture)
  return texts.filter(({ alpha }) => alpha > least)
}

/** Where something with this name is, in the window. */
export async function find(page: Page, name: string | RegExp, least?: number) {
  const isIt = ({ text }: Text) => (typeof name === "string" ? text === name : name.test(text))
  const found = (await names(page, least)).find(isIt)
  expect(found, `${name} is on the map`).toBeDefined()
  // A plan has a map of its own, over that of the window.
  const { x, y } = (await page.locator(".map canvas").last().boundingBox())!
  return { x: x + found!.x + found!.w / 2, y: y + found!.y + found!.h / 2 }
}

export async function pressOn(page: Page, name: string | RegExp, least?: number) {
  const { x, y } = await find(page, name, least)
  await page.mouse.click(x, y)
}

/** A place on the map with nothing near it. */
export async function empty(page: Page) {
  await settled(page)
  return page.evaluate(() => {
    const canvas = document.querySelector(".map canvas")!.getBoundingClientRect()
    const { texts, discs } = window.picture
    for (let y = 120; y < canvas.height - 120; y += 20)
      for (let x = 90; x < canvas.width - 420; x += 20) {
        const isNear = (a: { x: number; y: number }, w = 0, h = 0) =>
          x > a.x - 45 && x < a.x + w + 45 && y > a.y - 45 && y < a.y + h + 45
        if (!discs.some((one) => isNear(one)) && !texts.some((one) => isNear(one, one.w, one.h)))
          return { x: x + canvas.x, y: y + canvas.y }
      }
    throw new Error("There is something everywhere")
  })
}
