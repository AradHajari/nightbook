// Films the real window one frame at a time. The clock of the page only moves when we say so, so that every frame is
// sharp and none is missing, however long it takes to draw.

import { mkdirSync, rmSync } from "node:fs"
import { createRequire } from "node:module"
import { join } from "node:path"

const web = createRequire(join(import.meta.dirname, "../web/package.json"))
const { chromium } = web("@playwright/test")

/** Pictures of the window are large and quickly made again, so they are not kept in the repository. */
export const FRAMES = process.env.HARBOR_FRAMES ?? "/tmp/harbor-frames"
/** How wide the window is in a film. It is itself smaller, and so shown closer than on a screen, to be readable. */
const SHOWN = 1280
/** Thin lines are only clean when each dot of the page is a whole number of dots in the picture. */
const DENSITY = 2
/** How many frames the pointer needs at least, so that a caption is there half a second before the click. */
const SHORTEST = 30

/**
 * `pointer` is where the pointer begins, as a part of the width and the height. What happens `before` is not filmed.
 * Several addresses are several windows beside each other, with one pointer for all: `shown` and `gap` are how wide each
 * of them and the space between them are in the film.
 */
export async function recordWindow(name, addresses, options, act) {
  const { width, height, pointer: begin, before, shown = SHOWN, gap = 0 } = options
  const closer = shown / width
  const folder = join(FRAMES, name)
  rmSync(folder, { recursive: true, force: true })
  mkdirSync(folder, { recursive: true })
  const browser = await chromium.launch()
  try {
    const pages = await Promise.all([addresses].flat().map((address) => openWindow(browser, address, width, height)))
    if (before) {
      await before(...pages)
      // What that began to move is at rest when the film begins.
      for (const page of pages) {
        await page.clock.runFor(1000)
        await page.evaluate(moveStyles, 1000)
        await page.evaluate(moveStyles, 1000)
      }
    }
    /** Where a window begins, for the pointer. */
    const left = (page) => pages.indexOf(page) * (width + gap / closer)

    /** Where the pointer is in each frame, in the size the film shows. */
    const pointer = []
    let at = { x: width * begin[0], y: height * begin[1], down: 0 }
    let passed = 0
    /** Windows that stand still for a while. */
    const resting = new Set()
    const frame = async () => {
      const step = Math.round(((pointer.length + 1) * 1000) / 60) - passed
      passed += step
      const draw = async (page, i) => {
        if (!resting.has(page)) {
          await page.clock.runFor(step)
          await page.evaluate(moveStyles, step)
        }
        await page.screenshot({ path: join(folder, `${pointer.length}-${i}.png`) })
      }
      await Promise.all(pages.map(draw))
      pointer.push([at.x * closer, at.y * closer, at.down].map((value) => Math.round(value * 100) / 100))
      return pointer.length - 1
    }
    const wait = async (time) => {
      for (let i = 0; i < Math.round((time * 60) / 1000); i++) await frame()
    }
    /** Waits for something without filming it. */
    const until = async (isThere) => {
      const end = Date.now() + 60_000
      while (!(await isThere())) {
        if (Date.now() > end) throw new Error("It did not happen")
        await new Promise((done) => setTimeout(done, 50))
        await Promise.all(pages.map((page) => resting.has(page) || page.clock.runFor(50)))
      }
    }
    const move = async (x, y) => {
      const from = at
      // A short way takes less time.
      const frames = Math.round(Math.min(46, SHORTEST + Math.hypot(x - from.x, y - from.y) / 25))
      for (let i = 1; i <= frames; i++) {
        const part = i / frames
        const eased = part < 0.5 ? 4 * part ** 3 : 1 - (-2 * part + 2) ** 3 / 2
        at = { x: from.x + (x - from.x) * eased, y: from.y + (y - from.y) * eased, down: 0 }
        for (const page of pages) await page.mouse.move(at.x - left(page), at.y)
        await frame()
      }
    }
    const click = async (target) => {
      const page = target.page()
      const box = await target.evaluate(wordsOf)
      await move(left(page) + box.x + box.width * 0.9, box.y + box.height * 0.8)
      await wait(120)
      at.down = 1
      await page.mouse.down()
      await wait(90)
      at.down = 0
      await page.mouse.up()
    }
    /** Types where the window waits for words already. */
    const keys = async (page, text) => {
      for (const letter of text) {
        await page.keyboard.type(letter)
        await wait(95)
      }
    }
    const type = async (field, text) => {
      await click(field)
      await wait(250)
      await keys(field.page(), text)
    }
    /** The frames at which something new begins, for the captions. */
    const steps = []
    const step = () => steps.push(pointer.length - 1)
    /** The film stays here until this can be read: words, or what is written in a part of the window. */
    const reads = []
    const stay = async (...parts) => {
      const all = await Promise.all(parts.map((part) => (typeof part === "string" ? part : part.innerText())))
      reads.push({ at: pointer.length - 1, words: all.join(" ").replace(/\s+/g, " ").trim() })
    }
    /** Moves the conversation up until these words can be read, or until they are at this height. */
    const read = async (target, top) => {
      const mover = await target.evaluateHandle((element) => {
        const moves = ({ scrollHeight, clientHeight }) =>
          scrollHeight > clientHeight + 1 && getComputedStyle(element).overflowY !== "visible"
        while (element.parentElement && !moves(element)) element = element.parentElement
        return element
      })
      const box = await target.boundingBox()
      const far = top ? box.y - top : Math.max(0, box.y + box.height + 28 - height)
      if (!far) return
      const frames = Math.ceil(30 + Math.abs(far) / 5)
      const start = await mover.evaluate((element) => element.scrollTop)
      for (let i = 1; i <= frames; i++) {
        const part = i / frames
        await mover.evaluate((element, top) => (element.scrollTop = top), start + far * part * part * (3 - 2 * part))
        await frame()
      }
    }
    await act({ pages, page: pages[0], frame, wait, until, move, click, keys, type, read, stay, step, resting })
    return { width: shown, height: height * closer, pointer, steps, reads }
  } finally {
    await browser.close()
  }
}

async function openWindow(browser, address, width, height) {
  const page = await browser.newPage({
    viewport: { width, height },
    deviceScaleFactor: DENSITY,
    colorScheme: "dark",
    locale: "en-US",
  })
  page.setDefaultTimeout(8000)
  page.on("pageerror", (error) => console.error(error))
  await page.clock.install({ time: Date.now() })
  await page.goto(address)
  await page.clock.pauseAt(Date.now() + 1000)
  return page
}

/** Runs in the page: where a button is, or the words of a link, which can be much shorter than its box. */
function wordsOf(element) {
  const box = element.getBoundingClientRect()
  if (element.matches("button, input, textarea") || !element.textContent) return box.toJSON()
  const range = document.createRange()
  range.selectNodeContents(element)
  return range.getBoundingClientRect().toJSON()
}

/** Runs in the page: moves everything that styles animate, which has a clock of its own. */
function moveStyles(step) {
  const seen = (window.seenAnimations ??= new WeakSet())
  for (const animation of document.getAnimations()) {
    const { endTime } = animation.effect.getComputedTiming()
    if (!seen.has(animation)) {
      seen.add(animation)
      animation.pause()
      animation.currentTime = 0
    }
    const next = Number(animation.currentTime) + step
    if (next >= endTime) animation.finish()
    else animation.currentTime = next
  }
}
