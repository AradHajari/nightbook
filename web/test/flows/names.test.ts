import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import type { Memory } from "../../src/api/types"
import { needsYou } from "../../src/needs-you"
import { readMap, type Name, type Star } from "./drawn"
import { ask, details, open, settled } from "./open"

test("the first view is full of names, and every large star has its own", async ({ page }) => {
  await readMap(page)
  await open(page, "demo")
  await settled(page)
  const { names } = await page.evaluate(() => window.pictures.at(-1)!)
  expect(names.filter(({ large }) => large)).toHaveLength(17)
  // Most of them have two lines.
  expect(names.filter(({ large }) => !large).length).toBeGreaterThan(60)
})

test("a map with few stars stands together in the middle", async ({ page }) => {
  await page.setViewportSize({ width: 1000, height: 620 })
  await readMap(page)
  let many = 1
  await page.route("**/api/map", async (route) => {
    const { projects } = await (await route.fetch()).json()
    await route.fulfill({ json: { projects: projects.slice(0, many), notes: [] } })
  })
  const places = async () => {
    await page.goto("/#ticket=demo")
    await page.waitForFunction(() => sessionStorage.getItem("nightbook.token"))
    await page.reload()
    await expect(page.getByRole("tab", { name: "Conversations", selected: true })).toBeVisible()
    await settled(page)
    const { stars } = await page.evaluate(() => window.pictures.at(-1)!)
    const map = (await page.locator(".sky-map").boundingBox())!
    const list = (await page.locator("#list").boundingBox())!
    const left = list.x + list.width
    // The specks of the sky are far smaller.
    const large = stars.filter(({ r }) => r > 3)
    return large.map(({ x, y }) => [(x - left) / (map.width - left), y / map.height] as const)
  }
  const [[x, y]] = await places()
  expect(Math.abs(x - 0.5)).toBeLessThan(0.08)
  expect(Math.abs(y - 0.5)).toBeLessThan(0.08)
  many = 4
  for (const [x, y] of await places()) {
    expect(Math.abs(x - 0.5)).toBeLessThan(0.36)
    expect(Math.abs(y - 0.5)).toBeLessThan(0.36)
  }
})

const SIZES = [
  { width: 1440, height: 900 },
  { width: 1080, height: 800 },
  { width: 728, height: 760 },
  { width: 390, height: 844 },
]

/** How far a line of a name is from the nearest of these stars. */
const distance = ({ x, y, w }: Name, stars: Star[]) =>
  Math.min(
    ...stars.map((star) => {
      const [dx, dy] = [Math.max(x - star.x, 0, star.x - x - w), Math.max(Math.abs(star.y - y) - 8, 0)]
      return Math.hypot(dx, dy) - star.r
    }),
  )
/** The second line of a name is farther away than the first one. */
const LINE = 18

for (const ticket of ["demo", "huge", "brought", "trouble"]) {
  for (const colorScheme of ["dark", "light"] as const) {
    test(`every name stands at its star, clear of all others and of the edges: ${ticket}, ${colorScheme}`, async ({
      page,
    }) => {
      await page.emulateMedia({ colorScheme })
      await readMap(page)
      await open(page, ticket)
      const { notes }: Memory = await ask(page, "GET", "/api/map")
      const waiting = notes.filter(needsYou).length
      for (const size of SIZES) {
        await page.setViewportSize(size)
        await settled(page)
        const { names, stars, rings } = await page.evaluate(() => window.pictures.at(-1)!)
        const map = (await page.locator(".sky-map").boundingBox())!
        const at = `${size.width} px`
        const said = (names: Name[]) => names.map(({ text }) => text)
        const seen = stars.filter(({ alpha }) => alpha > 0.05)
        const [large, small] = [names.filter((one) => one.large), names.filter((one) => !one.large)]

        // What glows has a name, and what has none does not glow.
        expect(rings.length, at).toBeGreaterThanOrEqual(Math.min(4, waiting))
        for (const ring of rings) {
          expect(Math.min(...small.map((name) => distance(name, [ring]))), at).toBeLessThan(28 + LINE)
        }
        const bright = seen.filter(({ r }) => r > 5)
        const nameless = bright.filter((star) => !large.some((name) => distance(name, [star]) <= 28 + LINE))
        expect(nameless, at).toEqual([])
        expect(said(names.filter((name) => distance(name, seen) > 28 + LINE)), at).toEqual([])
        expect(said(names.filter((name) => distance(name, [...seen, ...rings]) < 0)), at).toEqual([])
        const atEdge = names.filter(
          ({ x, y, w }) => x < 12 || x + w > map.width - 12 || y - 8 < 12 || y + 8 > map.height - 12,
        )
        expect(said(atEdge), at).toEqual([])
      }
    })
  }
}

test("when all notes wait every large star keeps its name, and a phone names five or six of them", async ({
  page,
}) => {
  test.slow()
  await readMap(page)
  const seen: Record<string, { large: string[]; rings: number }[]> = {}
  for (const ticket of ["demo", "brought"]) {
    await page.goto("about:blank")
    await open(page, ticket)
    seen[ticket] = []
    for (const size of SIZES) {
      await page.setViewportSize(size)
      await settled(page)
      const { names, rings } = await page.evaluate(() => window.pictures.at(-1)!)
      const large = names.filter(({ large }) => large).map(({ text }) => text)
      seen[ticket].push({ large: large.sort(), rings: rings.length })
    }
  }
  // A phone shows a part of the map, and where most waits is another part.
  const named = (seen: { large: string[] }[]) => seen.slice(0, -1).map(({ large }) => large)
  expect(named(seen.brought)).toEqual(named(seen.demo))
  const [wide, , , phone] = seen.brought
  expect(wide.rings).toBeGreaterThan(50)
  expect([5, 6]).toContain(phone.rings)
})

test("pointing at stars leaves the names of the others where they are", async ({ page }) => {
  test.slow()
  await readMap(page)
  await open(page, "brought")
  await settled(page)
  const map = (await page.locator(".sky-map canvas").boundingBox())!
  const look = () => page.evaluate(() => window.pictures.at(-1)!)
  const { names, stars } = await look()
  for (const { x, y } of stars.filter((_, i) => i % 12 === 0)) {
    await page.mouse.move(map.x + x, map.y + y)
    await settled(page)
    const now = (await look()).names
    // Its own name steps aside for the ring, and at most two beside it make room. Each has up to two lines.
    const moved = names.filter((one) => !now.some((other) => other.text === one.text && other.x === one.x))
    expect(moved.length, `at ${Math.round(x)}, ${Math.round(y)}`).toBeLessThanOrEqual(6)
  }
  await page.mouse.move(map.x + 2, map.y + 2)
  await settled(page)
  const inOrder = (names: Name[]) => names.map(({ text, x, y }) => `${text} ${x} ${y}`).sort()
  expect(inOrder((await look()).names)).toEqual(inOrder(names))
})

test("among hundreds of results every large star keeps its name", async ({ page }) => {
  test.slow()
  await readMap(page)
  await open(page, "huge")
  const large = async () => {
    await settled(page)
    const { names } = await page.evaluate(() => window.pictures.at(-1)!)
    return names.flatMap(({ text, large }) => (large ? [text] : [])).sort()
  }
  for (const size of [SIZES[0], SIZES[2], SIZES[3]]) {
    await page.setViewportSize(size)
    const field = page.getByRole("textbox", { name: "Search" })
    await field.fill("")
    const before = await large()
    await field.fill("the")
    await expect(page.getByRole("button", { name: /more notes$/ })).toBeAttached()
    expect(await large(), `${size.width} px`).toEqual(expect.arrayContaining(before))
  }
})

test("a large map is filled evenly from the first moment on", async ({ page }) => {
  await readMap(page)
  await open(page, "huge")
  for (const size of SIZES) {
    await page.setViewportSize(size)
    await settled(page)
    const { drawn, free } = await page.evaluate(() => {
      const [map, list] = [".sky-map", "[data-panel]"].map((one) =>
        document.querySelector(one)!.getBoundingClientRect(),
      )
      const left = list.width < map.width * 0.65 ? list.right : 0
      const { stars, names } = window.pictures.at(-1)!
      const drawn = [...stars, ...names.map(({ x, y, w }) => ({ x: x + w / 2, y }))]
      return { drawn, free: { x: left, w: map.width - left, h: map.height } }
    })
    // Where the names are there is less room for stars.
    const quarters = [0, 0, 0, 0]
    for (const { x, y } of drawn) quarters[(x > free.x + free.w / 2 ? 1 : 0) + (y > free.h / 2 ? 2 : 0)]++
    expect(Math.min(...quarters) / drawn.length, `${size.width} px: ${quarters}`).toBeGreaterThan(0.1)
  }
})

test("while a star is dragged no name lies across another or is there twice", async ({ page }) => {
  await readMap(page)
  await open(page, "demo")
  await settled(page)
  const map = (await page.locator(".sky-map canvas").boundingBox())!
  const star = await page.evaluate(() =>
    window.pictures.at(-1)!.names.find(({ text }) => text === "tidemark")!,
  )
  const start = { x: map.x + star.x + star.w / 2, y: map.y + star.y }
  await page.mouse.move(start.x, start.y)
  await page.mouse.down()
  for (let i = 1; i <= 60; i++) {
    await page.mouse.move(start.x - Math.sin(i / 16) * 330, start.y - Math.sin(i / 11) * 200)
  }
  await page.mouse.up()
  await settled(page)
  const { crossing, twice } = await page.evaluate(() => {
    const seen = window.pictures.map(({ names }) => names.filter(({ alpha }) => alpha > 0.05))
    const isAcross = (one: Name, other: Name) =>
      Math.abs(one.y - other.y) < 10 && one.x + one.w > other.x + 2 && other.x + other.w > one.x + 2
    const pairs = seen.flatMap((names) =>
      names.flatMap((one, i) => names.slice(i + 1).map((other) => [one, other])),
    )
    const said = (pairs: Name[][]) => pairs.map((names) => names.map(({ text }) => text).join(" | "))
    return {
      crossing: said(pairs.filter(([one, other]) => isAcross(one, other))),
      twice: said(pairs.filter(([one, other]) => one.large && other.large && one.text === other.text)),
    }
  })
  expect(crossing).toEqual([])
  expect(twice).toEqual([])
})

test("in a chat the opened map stands in the middle, clear of the button of the chat", async ({ page }) => {
  await readMap(page)
  await page.goto("/host?calls=none")
  await page.waitForFunction(() => window.ready)
  await page.evaluate(() => window.makeCall("recall", { query: "What did we decide about offline charts?" }))
  const card = page.frameLocator("iframe")
  await card.getByRole("button", { name: "Open the map" }).press("Enter")
  await settled(card)
  const frame = page.frames().find((frame) => frame !== page.mainFrame())!
  const { names, stars } = await frame.evaluate(() => window.pictures.at(-1)!)
  const height = await frame.evaluate(() => document.querySelector(".sky")!.clientHeight)
  const [top, bottom] = [Math.min(...names.map(({ y }) => y)), Math.max(...names.map(({ y }) => y))]
  expect(height - bottom).toBeGreaterThan(56)
  expect(Math.abs((top + bottom) / 2 - (height - 56) / 2)).toBeLessThan(4)
  // Behind the notes of one star there is nothing else.
  expect(stars.length).toBeLessThanOrEqual(names.length)
})

test("no star is cut in two by the edge of a panel", async ({ page }) => {
  await readMap(page)
  await page.setViewportSize({ width: 1440, height: 900 })
  await open(page, "demo")
  const rows = page.locator("#list .row-open")
  for (let i = 0; i < (await rows.count()); i++) {
    await rows.nth(i).click()
    await settled(page)
    const edge = (await page.locator(".details").boundingBox())!.x
    const { width: list } = (await page.locator(".column").boundingBox())!
    const { stars, rings } = await page.evaluate(() => window.pictures.at(-1)!)
    const cut = [...stars, ...rings].filter(({ x, alpha }) => alpha > 0.05 && Math.abs(x - edge) < 11)
    // The edge of the list is soft, and nothing shines through it.
    cut.push(...stars.filter(({ x, r, alpha }) => alpha > 0.05 && r > 3 && x > list - 28 && x < list + 11))
    expect(cut, await rows.nth(i).innerText()).toEqual([])
  }
})

async function linesOnTheMap(page: Page) {
  await settled(page)
  const { names } = await page.evaluate(() => window.pictures.at(-1)!)
  return names.map(({ text }) => text)
}

// Where the map is that small the two can say the same. The list below it has the whole sentences.
for (const height of [664, 740, 844, 932])
  test(`on a phone ${height} high two notes that disagree both have their name`, async ({ page }) => {
    await readMap(page)
    await page.setViewportSize({ width: 390, height })
    await open(page, "demo")
    const both = async () => (await linesOnTheMap(page)).filter((line) => line.startsWith("Offline"))
    expect(await both()).toHaveLength(2)
    await page.setViewportSize({ width: 390, height: height + 60 })
    expect(await both()).toHaveLength(2)
  })

test("beside the list the names of two notes that disagree say what the difference is", async ({ page }) => {
  await readMap(page)
  await open(page, "demo")
  for (const width of [1024, 1280, 1440]) {
    await page.setViewportSize({ width, height: 800 })
    const said = (await linesOnTheMap(page)).join(" ")
    expect(said, `${width}`).toContain("Offline charts cover 25 kilometres")
    expect(said, `${width}`).toContain("Offline charts cover the whole coast")
  }
})

test("on a phone an old conversation that is opened has a row at its project", async ({ page }) => {
  await readMap(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page, "demo")
  const project = "github.com/maralind/tidemark"
  const { sessions } = await ask(page, "GET", `/api/sessions?project=${project}&limit=100`)
  // One among the newest, and one that is older than all that stand there by themselves.
  for (const { id, title } of [sessions[7], sessions.at(-1)]) {
    await page.goto(`/#/session/${id}`)
    await expect(details(page).getByRole("heading", { level: 2 })).toBeVisible()
    await settled(page)
    const { names } = await page.evaluate(() => window.pictures.at(-1)!)
    expect(names.map(({ text }) => text)).toContain(title)
  }
})

test("on a phone an open note has its name, and stands clear of what comes with it", async ({ page }) => {
  await readMap(page)
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page, "demo")
  const rows = page.locator("#list .row-open")
  const waiting = await rows.count()
  for (let i = 0; i < waiting; i++) {
    const text = await rows.nth(i).locator(".row-text").innerText()
    await rows.nth(i).click()
    await settled(page)
    const { rings, stars } = await page.evaluate(() => window.pictures.at(-1)!)
    // The open one is among them. How many names have room beside it depends on how wide the letters are.
    expect(rings.length, text).toBeGreaterThan(waiting / 2)
    const near = (a: Star, b: Star) => Math.hypot(a.x - b.x, a.y - b.y)
    const met = rings.filter((ring) =>
      stars.some((star) => star.r > 2 && near(ring, star) > 4 && near(ring, star) < 12),
    )
    expect(met, text).toEqual([])
    await page.getByRole("button", { name: "Close", exact: true }).click()
  }
})

for (const { width, height } of [SIZES[0], SIZES[3]]) {
  test(`a new note that is opened stands clear of all others that wait, at ${width} pixels`, async ({
    page,
  }) => {
    await readMap(page)
    await page.setViewportSize({ width, height })
    await open(page, "demo")
    await settled(page)
    const near = (a: Star, b: Star) => Math.hypot(a.x - b.x, a.y - b.y)
    for (const text of [
      "يفضل النص العربي على اليمين، ويكتب أسماء الملفات مثل README.md باللاتينية.",
      "Two.",
      "Three.",
    ]) {
      const note = { text, project: "github.com/maralind/tidemark", agent: "claude", about: [] }
      await ask(page, "POST", "/api/notes", note)
      await page.locator("#list .row-open", { hasText: text }).click()
      await settled(page)
      const { rings } = await page.evaluate(() => window.pictures.at(-1)!)
      expect(rings.length).toBeGreaterThan(4)
      const met = rings.filter((ring) => rings.some((other) => other !== ring && near(ring, other) < 24))
      expect(met, text).toEqual([])
      await page.getByRole("button", { name: "Close", exact: true }).click()
    }
  })
}
