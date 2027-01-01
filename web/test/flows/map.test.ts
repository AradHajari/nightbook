import { expect, type Page } from "@playwright/test"
import { empty, find, names, pressOn, settled } from "./drawn"
import { ask, memories, open, openMemory, openTopic, panel, search } from "./open"
import { test } from "./test"

const SECTIONS = ["Me", "How I work", "Taste", "People", "Work", "Projects", "Devices & tools"]

/** Everything on the map that is not as it should be. */
async function faults(page: Page) {
  const texts = await names(page)
  return page.evaluate((texts) => {
    const map = document.querySelector(".map canvas")!.getBoundingClientRect()
    const over = [...document.querySelectorAll("[data-over], [data-covers]")]
      .map((one) => one.getBoundingClientRect())
      .filter(({ width }) => width)
    const said: string[] = []
    texts.forEach((one, i) => {
      if (one.x < 0 || one.y < 0 || one.x + one.w > map.width || one.y + one.h > map.height)
        said.push(`cut off: ${one.text}`)
      const [left, top] = [one.x + map.x, one.y + map.y]
      for (const box of over)
        if (left < box.right && left + one.w > box.left && top < box.bottom && top + one.h > box.top)
          said.push(`covered: ${one.text}`)
      for (const other of texts.slice(i + 1)) {
        const across = Math.min(one.x + one.w, other.x + other.w) - Math.max(one.x, other.x)
        const down = Math.min(one.y + one.h, other.y + other.h) - Math.max(one.y, other.y)
        if (across > 1 && down > 1) said.push(`${one.text} | ${other.text}`)
      }
    })
    return said
  }, texts)
}

const said = async (page: Page) => (await names(page)).map(({ text }) => text)

for (const [width, height] of [
  [1440, 900],
  [1100, 700],
  [728, 900],
  [390, 844],
  [320, 640],
  [2560, 1440],
]) {
  for (const ticket of ["1", "12", "137", "1000", "odd"]) {
    test(`${ticket} at ${width} by ${height}: every name can be read, whatever is open`, async ({ page }) => {
      await page.setViewportSize({ width, height })
      await open(page, ticket, { started: true })
      await ask(page, "POST", "/api/settings", { window: { started: true, view: "map" } })
      await page.reload()
      expect.soft(await faults(page)).toEqual([])
      const all = await memories(page)
      const sections = new Set(all.map(({ place }) => place[0]))
      expect.soft(await said(page)).toEqual(expect.arrayContaining([...sections]))
      if (ticket === "1") return
      const deep = all.toSorted((a, b) => b.place.length - a.place.length)[0]
      await openTopic(page, ...deep.place)
      expect.soft(await faults(page), "a topic").toEqual([])
      await openTopic(page, deep.place[0])
      expect.soft(await faults(page), "a section").toEqual([])
      await openMemory(page, deep.title)
      expect.soft(await faults(page), "a memory").toEqual([])
    })
  }
}

test("a topic with sixty memories shows all of their titles, whole", async ({ page }) => {
  await open(page, "odd")
  const all = await memories(page)
  const inTopic = (place: string) => all.filter((note) => note.place.join("/") === place)
  const places = [...new Set(all.map(({ place }) => place.join("/")))]
  const place = places.toSorted((a, b) => inTopic(b).length - inTopic(a).length)[0]
  const inside = inTopic(place)
  expect(inside.length).toBeGreaterThanOrEqual(60)
  await openTopic(page, ...place.split("/"))
  const seen = new Set<string>()
  const map = page.locator(".map canvas")
  const { x, y, height } = (await map.boundingBox())!
  await page.mouse.move(x + 200, y + height / 2)
  // What has no room is reached with the wheel, as on every page.
  for (let i = 0; i < 12; i++) {
    for (const text of await said(page)) seen.add(text)
    await page.mouse.wheel(0, 300)
  }
  const lines = [...seen].join(" ").replace(/\s/g, "")
  for (const { title } of inside) for (const word of title.split(/\s+/)) expect(lines).toContain(word)
})

test("a section stands in rows, its topics with how much is in them", async ({ page }) => {
  await open(page, "demo")
  const all = await memories(page)
  await pressOn(page, "Projects")
  const topics = new Set(all.filter(({ place }) => place[0] === "Projects").map(({ place }) => place[1]))
  const texts = await names(page)
  for (const topic of topics) expect(texts.map(({ text }) => text)).toContain(topic)
  // Below each other, at one side or both.
  const lefts = new Set(texts.filter(({ text }) => topics.has(text)).map(({ x, w }) => `${x} ${x + w}`))
  expect(lefts.size).toBeGreaterThan(1)
  expect(await said(page)).not.toContain("Opens on the last harbour")
})

test("what does not fit says how many more are below, and a press goes there", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 700 })
  await open(page, "odd")
  await openTopic(page, "Projects", "Harbour guide")
  const more = page.getByRole("button", { name: /^\d+ more below$/ })
  await expect(more).toBeVisible()
  const count = async () => Number.parseInt((await more.textContent())!)
  const before = await count()
  await more.click()
  await expect.poll(count).toBeLessThan(before)
  await expect(async () => {
    if (await more.count()) await more.click({ timeout: 500 })
    await expect(more).toHaveCount(0, { timeout: 600 })
  }).toPass()
})

test("rows that are scrolled behind the search fade with their dots", async ({ page }) => {
  await page.setViewportSize({ width: 1100, height: 700 })
  await open(page, "odd")
  await openTopic(page, "Projects", "Harbour guide")
  await settled(page)
  const above = page.locator(".more-above")
  await expect(above).toHaveCount(0)
  await page.mouse.move(400, 400)
  await page.mouse.wheel(0, 300)
  await expect(above).toBeVisible()
  await page.mouse.wheel(0, -2000)
  await expect(above).toHaveCount(0)
})

test("one steps in with a press, and out with Escape or on the empty map", async ({ page }) => {
  await open(page, "demo")
  const before = await said(page)
  expect(before).toEqual(expect.arrayContaining(SECTIONS))

  await pressOn(page, "Projects")
  await expect(panel(page).getByRole("heading", { name: "Projects" })).toBeVisible()
  await expect(panel(page)).toContainText(/\d+ memories, \d+ topics/)
  await pressOn(page, "Tidemark")
  await expect(panel(page).getByRole("heading", { name: "Tidemark" })).toBeVisible()
  await pressOn(page, /^Opens on the last/)
  await expect(panel(page).getByRole("heading", { name: "Opens on the last harbour" })).toBeVisible()
  await expect(panel(page).getByRole("button", { name: "Tidemark" })).toBeVisible()

  await page.keyboard.press("Escape")
  await expect(panel(page).getByRole("heading", { name: "Tidemark" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(panel(page).getByRole("heading", { name: "Projects" })).toBeVisible()
  const { x, y } = await empty(page)
  await page.mouse.click(x, y)
  await expect(panel(page)).toHaveCount(0)
  expect(await said(page)).toEqual(before)
})

test("going back in the browser goes back on the map", async ({ page }) => {
  await open(page, "demo")
  await pressOn(page, "Projects")
  await pressOn(page, "Tidemark")
  await expect(panel(page).getByRole("heading", { name: "Tidemark" })).toBeVisible()
  await page.goBack()
  await expect(panel(page).getByRole("heading", { name: "Projects" })).toBeVisible()
  await page.goBack()
  await expect(panel(page)).toHaveCount(0)
})

test("who goes far enough away closes what is open, and comes back to where they were", async ({ page }) => {
  await open(page, "demo")
  const before = await find(page, "Taste")
  await pressOn(page, "Tidemark")
  await settled(page)
  await page.mouse.move(400, 400)
  await expect(async () => {
    await page.mouse.wheel(0, 120)
    await expect(panel(page)).toHaveCount(0, { timeout: 100 })
  }).toPass()
  const after = await find(page, "Taste")
  expect(Math.hypot(after.x - before.x, after.y - before.y)).toBeLessThan(2)
})

test("the map is dragged, zoomed under the pointer, and shown whole again", async ({ page }) => {
  await open(page, "demo")
  const start = await find(page, "Taste")
  const free = await empty(page)
  await page.mouse.move(free.x, free.y)
  await page.mouse.down()
  await page.mouse.move(free.x + 60, free.y + 40, { steps: 5 })
  await page.mouse.up()
  const dragged = await find(page, "Taste")
  expect(dragged.x - start.x).toBeCloseTo(60, 0)
  await expect(panel(page)).toHaveCount(0)

  const work = await find(page, "Work")
  await page.mouse.move(work.x, work.y)
  await page.mouse.wheel(0, -200)
  const nearer = await find(page, "Work")
  expect(Math.hypot(nearer.x - work.x, nearer.y - work.y)).toBeLessThan(40)

  await page.getByRole("button", { name: "Show everything" }).click()
  const whole = await find(page, "Taste")
  expect(Math.hypot(whole.x - start.x, whole.y - start.y)).toBeLessThan(2)
})

test("a new memory comes to its place, and nothing else moves", async ({ page }) => {
  await open(page, "demo")
  const before = new Map((await names(page)).map((one) => [one.text, one]))
  await ask(page, "POST", "/api/pretend", { text: "Likes the window seat.", place: ["Taste", "Travel"] })
  await expect.poll(async () => await said(page)).toContain("Travel")
  for (const { text, x, y } of await names(page)) {
    const old = before.get(text)
    if (old && SECTIONS.includes(text)) expect(Math.hypot(old.x - x, old.y - y), text).toBeLessThan(30)
  }
})

test("a memory that is replaced by a newer one changes its words, and no row moves", async ({ page }) => {
  await open(page, "demo")
  const old = (await memories(page)).find((note) => !note.confirmed && !note.conflictsWith.length)!
  await openTopic(page, ...old.place)
  const before = await names(page)
  await page.evaluate(() => {
    const { fillText } = CanvasRenderingContext2D.prototype
    const seen = Object.assign(window, { least: 1 })
    CanvasRenderingContext2D.prototype.fillText = function (text, ...at) {
      if (text === "Something newer") seen.least = Math.min(seen.least, this.globalAlpha)
      fillText.call(this, text, ...at)
    }
  })
  const words = { text: "Something newer.", title: "Something newer" }
  await ask(page, "POST", "/api/pretend", { ...words, place: old.place, replaces: [old.id] })
  await expect.poll(() => said(page)).toContain("Something newer")
  const isSame = ({ text }: { text: string }) => text === old.title || text === "Something newer"
  const places = (all: typeof before) =>
    all.map((one) => `${isSame(one) ? "This one" : one.text} ${Math.round(one.y)}`).sort()
  expect(places(await names(page))).toEqual(places(before))
  // It was there all the time, and did not fade in.
  expect(await page.evaluate(() => (window as unknown as { least: number }).least)).toBeGreaterThan(0.9)
})

test("topics that share memories are joined while the pointer rests on one, and the rest fades", async ({
  page,
}) => {
  await open(page, "demo")
  const { x, y } = await find(page, "Tidemark")
  await page.mouse.move(x, y)
  const alphaOf = (name: string) =>
    page.evaluate((name) => window.picture.texts.find(({ text }) => text === name)?.alpha ?? 0, name)
  await expect.poll(() => alphaOf("Taste")).toBeLessThan(0.5)
  expect(await alphaOf("Tidemark")).toBeGreaterThan(0.9)
  await page.mouse.move(5, 500)
  await expect.poll(() => alphaOf("Taste")).toBeGreaterThan(0.9)
})

test("everything on the map can be done with the keyboard, and is said", async ({ page }) => {
  await open(page, "demo")
  const status = page.locator(".map ~ [role=status]").first()
  await page.locator(".map").focus()
  await page.keyboard.press("ArrowRight")
  await expect(status).toHaveText(/^Projects\. Section, \d+ memories$/)
  await page.keyboard.press("Enter")
  await expect(panel(page).getByRole("heading", { name: "Projects" })).toBeVisible()
  // The keys go on at what was opened.
  await expect(page.locator(".map")).toBeFocused()
  await page.keyboard.press("ArrowRight")
  await expect(status).toHaveText(/Topic/)
  await page.keyboard.press("Enter")
  await expect(panel(page)).toHaveAttribute("aria-label", "Topic")
  await page.keyboard.press("ArrowRight")
  await expect(status).toHaveText(/Memory/)
  const title = (await status.textContent())!.split(". Memory")[0]
  await page.keyboard.press("Enter")
  await expect(panel(page).getByRole("heading", { name: title })).toBeVisible()
  await expect(panel(page)).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(page.locator(".map")).toBeFocused()
  await page.keyboard.press("Escape")
  await page.keyboard.press("Escape")
  await expect(panel(page)).toHaveCount(0)
})

test("what a search found stays bright, and the rest is still there", async ({ page }) => {
  await open(page, "demo")
  await search(page, "charts")
  await expect(page.getByRole("option").first()).toBeVisible()
  const bright = await said(page)
  // The topic on the way there, and the memories.
  expect(bright).toContain("Tidemark")
  expect(bright.some((text) => /^charts are/i.test(text))).toBe(true)
  expect(bright).not.toContain("Coffee without milk")
})

test("with less motion nothing flies", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" })
  await open(page, "demo")
  await settled(page)
  await openTopic(page, "Projects", "Tidemark")
  await expect(panel(page)).toBeVisible()
  await page.evaluate(() => new Promise((done) => requestAnimationFrame(() => requestAnimationFrame(done))))
  const first = await page.evaluate(() => JSON.stringify(window.picture))
  await page.waitForTimeout(300)
  expect(await page.evaluate(() => JSON.stringify(window.picture))).toBe(first)
})

test("words of other scripts are on the map as they are written", async ({ page }) => {
  await open(page, "odd")
  const all = await memories(page)
  const foreign = all.find(({ title }) => /[\u0590-\u06ff]/.test(title))!
  await openTopic(page, ...foreign.place)
  const lines = (await said(page)).join(" ")
  for (const word of foreign.title.split(" ")) expect(lines).toContain(word)
})
