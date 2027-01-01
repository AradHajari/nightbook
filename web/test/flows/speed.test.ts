import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import { settled } from "./drawn"
import { field, open } from "./open"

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
  expect(at(work, 0.95)).toBeLessThan(8)
}

const framesWhile = (page: Page, time: number) =>
  page.evaluate(async (time) => {
    window.drawn = []
    await new Promise((done) => setTimeout(done, time))
    return window.drawn.length
  }, time)

test.describe.configure({ mode: "serial" })

const DO = {
  zoomed: (canvas: Element, i: number) => {
    // In and out again, so that everything is on the screen for part of it.
    const deltaY = Math.sin((i / 240) * Math.PI * 4) * 60
    canvas.dispatchEvent(
      new WheelEvent("wheel", { deltaY, clientX: 720, clientY: 430, cancelable: true, bubbles: true }),
    )
  },
  dragged: (canvas: Element, i: number) => {
    const at = { clientX: 700 + Math.sin(i / 20) * 200, clientY: 850 - 90 * (1 - Math.cos(i / 20)) }
    const how = { ...at, pointerId: 1, button: 0, buttons: 1, isPrimary: true, bubbles: true }
    if (!i) canvas.dispatchEvent(new PointerEvent("pointerdown", how))
    canvas.dispatchEvent(new PointerEvent("pointermove", how))
  },
  "pointed at": (canvas: Element, i: number) => {
    const at = { clientX: 200 + i * 4, clientY: 430 + Math.sin(i / 9) * 200 }
    canvas.dispatchEvent(
      new PointerEvent("pointermove", { ...at, pointerId: 1, isPrimary: true, bubbles: true }),
    )
  },
}

for (const [how, act] of Object.entries(DO)) {
  test(`1,000 memories are ${how} at 60 frames a second`, async ({ page }) => {
    await watchFrames(page)
    await open(page, "1000", { started: true })
    await settled(page)
    judge(
      await page.evaluate(async (act) => {
        const run = new Function(`return ${act}`)() as (canvas: Element, i: number) => void
        const canvas = document.querySelector(".map canvas")!
        window.drawn = []
        const frames: number[] = []
        let before = 0
        for (let i = 0; i < 240; i++) {
          run(canvas, i)
          const now = await window.nextFrame()
          if (before) frames.push(now - before)
          before = now
        }
        return { frames, work: window.drawn }
      }, act.toString()),
    )
  })
}

test("a topic of 1,000 memories opens at 60 frames a second", async ({ page }) => {
  await watchFrames(page)
  await open(page, "1000", { started: true })
  await settled(page)
  const work = await page.evaluate(async () => {
    window.drawn = []
    for (const place of ["Projects", "Projects/Tidemark", "Projects", ""]) {
      location.hash = `#/topic/${place}`
      for (let i = 0; i < 40; i++) await window.nextFrame()
    }
    return window.drawn
  })
  console.log(`  drawing takes ${at(work, 0.5).toFixed(1)} ms, at most ${Math.max(...work).toFixed(1)} ms`)
  expect(at(work, 0.95)).toBeLessThan(12)
})

test("an idle map does nothing", async ({ page }) => {
  await watchFrames(page)
  await open(page, "demo")
  await settled(page)
  expect(await framesWhile(page, 1500)).toBe(0)
})

test("each letter in the search has its rows in the same moment", async ({ page }) => {
  await open(page, "5000", { started: true })
  await settled(page)
  const times = await field(page).evaluate(async (input: HTMLInputElement) => {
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
      const marks = [...document.querySelectorAll(".results mark")].map((mark) =>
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
