import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import { open, settled } from "./open"

declare global {
  interface Window {
    drawn: number[]
    nextFrame: () => Promise<number>
  }
}

/** Counts the frames the map asks for, and how long each one takes. */
const watchFrames = (page: Page) =>
  page.addInitScript(() => {
    window.drawn = []
    const ask = window.requestAnimationFrame.bind(window)
    window.nextFrame = () => new Promise(ask)
    window.requestAnimationFrame = (draw) =>
      ask((now) => {
        const start = performance.now()
        draw(now)
        window.drawn.push(performance.now() - start)
      })
  })

const at = (list: number[], part: number) => [...list].sort((a, b) => a - b)[Math.floor(list.length * part)]

function judge({ frames, work }: { frames: number[]; work: number[] }) {
  console.log(
    `  ${(1000 / at(frames, 0.5)).toFixed(0)} frames a second, 95 of 100 within ${at(frames, 0.95).toFixed(1)} ms,`,
    `drawing takes ${at(work, 0.5).toFixed(1)} ms, at most ${Math.max(...work).toFixed(1)} ms`,
  )
  expect(at(frames, 0.95)).toBeLessThan(20)
  expect(work.length).toBeGreaterThan(100)
  expect(at(work, 0.95)).toBeLessThan(8)
}

const framesWhile = (page: Page, time: number) =>
  page.evaluate(async (time) => {
    window.drawn = []
    await new Promise((done) => setTimeout(done, time))
    return window.drawn.length
  }, time)

test.describe.configure({ mode: "serial" })

test("2,000 marks move at 60 frames a second", async ({ page }) => {
  await watchFrames(page)
  await open(page, "huge")
  await settled(page)

  const { frames, work } = await page.evaluate(async () => {
    const canvas = document.querySelector(".sky canvas")!
    const box = canvas.getBoundingClientRect()
    const [clientX, clientY] = [box.left + box.width / 2, box.top + box.height / 2]
    window.drawn = []
    const frames: number[] = []
    let before = 0
    for (let i = 0; i < 240; i++) {
      // In and out again, so that every mark is on the screen for part of it.
      const deltaY = Math.sin((i / 240) * Math.PI * 4) * 30
      canvas.dispatchEvent(
        new WheelEvent("wheel", { deltaY, clientX, clientY, cancelable: true, bubbles: true }),
      )
      const now = await window.nextFrame()
      if (before) frames.push(now - before)
      before = now
    }
    return { frames, work: window.drawn }
  })
  judge({ frames, work })
})

test("a star is dragged at 60 frames a second, pulls others along, and then all is still", async ({
  page,
}) => {
  await watchFrames(page)
  await open(page, "huge")
  await settled(page)
  const result = await page.evaluate(async () => {
    const map = document.querySelector(".sky-map canvas")!
    const box = map.getBoundingClientRect()
    const send = (type: string, x: number, y: number) =>
      map.dispatchEvent(
        new PointerEvent(type, {
          clientX: box.left + x,
          clientY: box.top + y,
          pointerId: 1,
          button: 0,
          buttons: 1,
          isPrimary: true,
          bubbles: true,
        }),
      )
    const middle = [box.width / 2, box.height / 2]
    send("pointermove", middle[0], middle[1])
    send("pointerdown", middle[0], middle[1])
    window.drawn = []
    const frames: number[] = []
    let before = 0
    for (let i = 0; i < 180; i++) {
      send("pointermove", middle[0] + Math.sin(i / 20) * 160, middle[1] + Math.cos(i / 20) * 90 - 90)
      const now = await window.nextFrame()
      if (before) frames.push(now - before)
      before = now
    }
    send("pointerup", middle[0], middle[1])
    const work = window.drawn
    return { frames, work }
  })
  judge(result)
  await settled(page)
  expect(await framesWhile(page, 1000)).toBe(0)
})

test("an idle map does nothing", async ({ page }) => {
  await watchFrames(page)
  await open(page, "demo")
  await settled(page)
  expect(await framesWhile(page, 1500)).toBe(0)
})

test("each letter in the search has its rows in the same moment", async ({ page }) => {
  await open(page, "huge")
  await settled(page)
  const field = page.getByRole("textbox", { name: "Search" })
  const times = await field.evaluate(async (input: HTMLInputElement) => {
    const write = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, "value")!.set!
    const times: number[] = []
    for (const text of [
      "t",
      "th",
      "the",
      "the t",
      "the ti",
      "the tid",
      "the tide",
      "c",
      "ch",
      "cha",
      "a",
      "ab",
    ]) {
      const start = performance.now()
      write.call(input, text)
      input.dispatchEvent(new Event("input", { bubbles: true }))
      await null
      times.push(performance.now() - start)
      const marks = [...document.querySelectorAll("#list mark")].map((mark) =>
        mark.textContent!.toLowerCase(),
      )
      if (!marks.length || !marks.every((mark) => text.includes(mark)))
        throw new Error(`Old rows for ${text}`)
      await new Promise((done) => setTimeout(done, 60))
    }
    return times
  })
  console.log(
    `  half of the letters within ${at(times, 0.5).toFixed(1)} ms, all within ${Math.max(...times).toFixed(1)} ms`,
  )
  expect(at(times, 0.5)).toBeLessThan(16)
  expect(Math.max(...times)).toBeLessThan(50)
})
