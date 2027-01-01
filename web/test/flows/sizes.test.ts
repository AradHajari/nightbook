import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import { memories, open, openMemory, panel } from "./open"
import { SCREENS } from "./screens"

/** What still moves can lie under something else for a moment. */
const isStill = (page: Page) =>
  page.waitForFunction(() => document.getAnimations().every(({ playState }) => playState !== "running"))

/** Everything that can be pressed, but answers in less than `least` pixels in some direction. */
const small = async (page: Page, least: number) => {
  await isStill(page)
  return page.evaluate((least) => {
    const inside = document.querySelector("dialog[open]") ?? document
    const all = [...inside.querySelectorAll<HTMLElement>("button, input, textarea, summary, label")]
    return all.flatMap((element) => {
      // What is in a label is pressed with it, and a word in a sentence is as large as the sentence.
      if (element.closest("label") && !element.matches("label")) return []
      // The field of a label is right below it.
      if (element.closest("[inert]") || element.matches("label[for]")) return []
      // In a list only what is wholly in view can be measured.
      element.scrollIntoView({ block: "center", behavior: "instant" })
      const { x, y, width, height } = element.getBoundingClientRect()
      const [left, top] = [x + width / 2, y + height / 2]
      const isIt = (dx: number, dy: number) => {
        const there = document.elementFromPoint(left + dx, top + dy)
        return there !== null && element.contains(there)
      }
      const isThere = element.checkVisibility({ visibilityProperty: true, opacityProperty: true })
      if (!isThere || !isIt(0, 0)) return []
      const far = (dx: number, dy: number) => {
        let steps = 0
        while (steps < least && isIt(dx * (steps + 1), dy * (steps + 1))) steps++
        return steps
      }
      const [across, down] = [far(-1, 0) + far(1, 0) + 1, far(0, -1) + far(0, 1) + 1]
      const name = element.getAttribute("aria-label") ?? element.textContent
      return Math.min(across, down) < least ? [`${name}: ${across} by ${down}`] : []
    })
  }, least)
}

for (const [name, screen] of Object.entries(SCREENS)) {
  test(`${name}: everything is large enough for a mouse, and for a finger`, async ({
    page,
    browser,
    baseURL,
  }) => {
    await open(page, screen.ticket, screen)
    await screen.go?.(page)
    expect(await small(page, 32)).toEqual([])

    const size = { width: 390, height: 844 }
    const phone = await browser.newContext({ viewport: size, hasTouch: true, isMobile: true, baseURL })
    const touched = await phone.newPage()
    await open(touched, screen.ticket, screen)
    await screen.go?.(touched)
    expect(await small(touched, 44)).toEqual([])
    await phone.close()
  })
}

/** Words that lie over others, or are cut off without a sign of it. */
const unreadable = async (page: Page) => {
  await isStill(page)
  return page.evaluate(() => {
    const inside = document.querySelector("dialog[open]") ?? document.body
    const walker = document.createTreeWalker(inside, NodeFilter.SHOW_TEXT)
    type Word = { text: string; parent: Element; box: DOMRect }
    const words: Word[] = []
    const faults: string[] = []
    for (let node = walker.nextNode(); node; node = walker.nextNode()) {
      const text = node.textContent!.trim().slice(0, 40)
      const parent = node.parentElement!
      if (!text || parent.closest(".unseen, [inert], title, option")) continue
      if (!parent.checkVisibility({ visibilityProperty: true, opacityProperty: true })) continue
      const range = document.createRange()
      range.selectNodeContents(node)
      let clip = { left: 0, top: 0, right: innerWidth, bottom: innerHeight }
      let isShortened = false
      let isCut = false
      for (let one: Element | null = parent; one; one = one.parentElement) {
        const { overflowX, overflowY, textOverflow, webkitLineClamp, fontSize, position } =
          getComputedStyle(one)
        if (overflowX !== "visible" || overflowY !== "visible") {
          const box = one.getBoundingClientRect()
          isShortened ||= textOverflow === "ellipsis" || webkitLineClamp !== "none"
          clip = {
            left: Math.max(clip.left, box.left),
            top: Math.max(clip.top, box.top),
            right: Math.min(clip.right, box.right),
            bottom: Math.min(clip.bottom, box.bottom),
          }
          // Where not even one letter has room, the words are only for a screen reader.
          if (box.width < parseFloat(fontSize)) clip.right = clip.left
        }
        if (position === "fixed") break
      }
      if (clip.right > clip.left && !isShortened)
        isCut = [...range.getClientRects()].some((r) => r.right > clip.right + 1 || r.left < clip.left - 1)
      if (isCut) faults.push(`cut off: ${text}`)
      for (const r of range.getClientRects()) {
        const [left, right] = [Math.max(r.left, clip.left), Math.min(r.right, clip.right)]
        // The space above and below the letters may lie over that of the next line.
        const [top, bottom] = [
          Math.max(r.top + r.height / 4, clip.top),
          Math.min(r.bottom - r.height / 4, clip.bottom),
        ]
        if (right - left > 2 && bottom - top > 2)
          words.push({ text, parent, box: new DOMRect(left, top, right - left, bottom - top) })
      }
    }
    /** Whether something with a colour of its own lies between them, so that only the upper one is to be seen. */
    const isCovered = (one: Word, other: Word, x: number, y: number) => {
      const stack = document.elementsFromPoint(x, y)
      const [upper, lower] = [stack.indexOf(one.parent), stack.indexOf(other.parent)].sort((a, b) => a - b)
      if (upper < 0) return true
      return stack.slice(upper, lower).some((element) => {
        const { backgroundColor, backdropFilter } = getComputedStyle(element)
        return (
          backdropFilter !== "none" ||
          !/^rgba\(.*, 0(\.[0-8]\d*)?\)$|\/ 0(\.[0-8]\d*)?\)$/.test(backgroundColor)
        )
      })
    }
    words.forEach((one, i) => {
      for (const other of words.slice(i + 1)) {
        // The last line of what is shortened comes in two parts.
        if (one.parent === other.parent && one.box.top === other.box.top) continue
        const across = Math.min(one.box.right, other.box.right) - Math.max(one.box.left, other.box.left)
        const down = Math.min(one.box.bottom, other.box.bottom) - Math.max(one.box.top, other.box.top)
        const x = Math.max(one.box.left, other.box.left) + across / 2
        const y = Math.max(one.box.top, other.box.top) + down / 2
        if (across > 2 && down > 2 && !isCovered(one, other, x, y)) faults.push(`${one.text} | ${other.text}`)
      }
    })
    return [...new Set(faults)]
  })
}

for (const [name, screen] of Object.entries(SCREENS)) {
  test(`${name}: letters of twice the size can be read`, async ({ page }) => {
    await page.addInitScript(() =>
      addEventListener("DOMContentLoaded", () => (document.documentElement.style.fontSize = "200%")),
    )
    await open(page, screen.ticket, screen)
    await screen.go?.(page)
    for (const [width, height] of [
      [1280, 800],
      [390, 844],
    ]) {
      await page.setViewportSize({ width, height })
      // An open list follows its field with the next picture.
      await page.evaluate(
        () => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))),
      )
      expect.soft(await unreadable(page), `${width} pixels`).toEqual([])
    }
  })
}

for (const [width, height] of [
  [1280, 800],
  [728, 620],
  [390, 844],
] as const) {
  test(`at ${width} pixels what was done covers nothing that can be pressed`, async ({ page }) => {
    await page.setViewportSize({ width, height })
    await open(page, "demo")
    await openMemory(page, "Uses pnpm in every project")
    await panel(page).getByRole("button", { name: "Forget" }).click()
    await expect(page.locator(".toast")).toBeVisible()
    await isStill(page)
    const toast = (await page.locator(".toast").boundingBox())!
    for (const button of await page.locator(".panel button, .bar button, .map-tools button").all()) {
      const box = (await button.boundingBox())!
      const isOver =
        box.x < toast.x + toast.width &&
        box.x + box.width > toast.x &&
        box.y < toast.y + toast.height &&
        box.y + box.height > toast.y
      expect(isOver, (await button.getAttribute("aria-label")) ?? "a button").toBe(false)
    }
  })
}

for (const width of [320, 400, 768, 1024]) {
  test(`everything fits at ${width} pixels`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await open(page, "demo")
    for (const place of ["", "topic/Projects/Tidemark", "settings", "chats", "add", "recovery"]) {
      await page.goto(`/#/${place}`)
      const wider = await page.evaluate(() => {
        const inside = [...document.querySelectorAll<HTMLElement>(".tree, .panel, .page, .stage, .bar")]
        return inside.filter((element) => element.scrollWidth > element.clientWidth).map((e) => e.className)
      })
      expect(wider, place).toEqual([])
    }
  })
}

test("a long memory is read to its end, in a panel that scrolls", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 700 })
  await open(page, "odd")
  const longest = (await memories(page)).toSorted((a, b) => b.text.length - a.text.length)[0]
  await openMemory(page, longest.title)
  await panel(page)
    .getByText(/saved this|You wrote this|Imported/)
    .first()
    .scrollIntoViewIfNeeded()
  await expect(
    panel(page)
      .getByText(/saved this|You wrote this|Imported/)
      .first(),
  ).toBeInViewport()
  await expect(panel(page).getByRole("button", { name: "Close" })).toBeInViewport({ ratio: 1 })
})

test("the way out of the settings stays in reach", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/settings/kept")
  await expect(page.getByRole("heading", { name: "What is kept" })).toBeInViewport()
  await expect(page.getByRole("button", { name: "Close settings" })).toBeInViewport()
})
