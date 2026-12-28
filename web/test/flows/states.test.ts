import { readdirSync, readFileSync } from "node:fs"
import { gzipSync } from "node:zlib"
import { expect } from "@playwright/test"
import { test } from "./test"
import { ask, details, open, search } from "./open"

test("without a ticket the window says how to open it", async ({ page }) => {
  await page.goto("/")
  await expect(page.getByRole("heading", { name: "Open it from your terminal" })).toBeVisible()
  await expect(page.getByText("nightbook open")).toBeVisible()
})

test("the command is copied also where another app forbids it", async ({ page }) => {
  await page.addInitScript(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error("forbidden"))
    addEventListener("copy", (event) => (document.title = event.clipboardData!.getData("text/plain")))
  })
  await open(page, "wrong")
  await page.getByRole("button", { name: "Copy" }).click()
  await expect(page.getByRole("status")).toHaveText("Copied")
  await expect(page).toHaveTitle("nightbook open")
})

test("a program that stops is noticed, and so is its return", async ({ page, context }) => {
  await page.route(/api\/(?!session)/, (route) => route.abort())
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("heading", { name: "Nightbook is not running" })).toBeVisible()
  await page.unrouteAll()
  await page.getByRole("button", { name: "Try again" }).click()
  await expect(page.getByText("These disagree")).toBeVisible()

  await context.setOffline(true)
  await page.getByRole("tab", { name: "Notes" }).click()
  await page.getByRole("button", { name: /^Uses pnpm/ }).click()
  await expect(page.getByRole("alert").first()).toContainText("Nightbook is not running.")
  await context.setOffline(false)
})

test("while the program starts the window says that it connects, and then what to do", async ({ page }) => {
  await page.clock.install()
  await page.route(/api\/(?!session)/, () => {})
  const asked = page.waitForRequest("**/api/changes")
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("status")).toHaveText("NightbookConnecting")
  await asked
  await page.clock.runFor(9000)
  await expect(page.getByRole("heading", { name: "Nightbook does not answer" })).toBeVisible()
  await page.unrouteAll()
  await page.getByRole("button", { name: "Try again" }).click()
  await expect(page.getByText("These disagree")).toBeVisible()
})

test("when the program stops, what was read stays, with the time it is from", async ({ page }) => {
  await open(page, "demo")
  await page.route(/api\//, (route) => route.abort())
  await page.getByRole("button", { name: /^Map tiles come from/ }).click()
  const strip = page.locator(".offline")
  await expect(strip).toHaveText(
    /^Nightbook is not running\. You see how things were at \d\d:\d\d\. To start it again, run nightbook open$/,
  )
  // It is said once, the note that is known stays, and nothing can be pressed that would not work.
  await expect(page.getByText("Nightbook is not running")).toHaveCount(1)
  await expect(details(page).getByRole("heading", { name: /^Map tiles come from/ })).toBeVisible()
  await expect(details(page).locator(".actions")).toHaveJSProperty("inert", true)
  // It takes a place of its own and lies over nothing.
  const [above, inside] = [await strip.boundingBox(), await page.locator(".frame").boundingBox()]
  expect(inside!.y).toBeGreaterThanOrEqual(above!.y + above!.height)
  await expect(page.getByRole("tab", { name: "Notes" })).toBeVisible()
  await page.unrouteAll()
  await expect(strip).toHaveCount(0, { timeout: 9000 })
})

for (const late of ["state", "changes"]) {
  test(`an answer from before does not hide that the program stopped: ${late}`, async ({ page }) => {
    let letGo = () => {}
    const held = new Promise<void>((done) => (letGo = done))
    await page.route(`**/api/${late}`, async (route) => {
      await held
      await route.continue()
    })
    await page.goto("/#ticket=demo")
    const note = page.getByRole("button", { name: /^Map tiles come from/ })
    await expect(note).toBeVisible()
    await page.route(/api\//, (route) => route.abort())
    const answered = page.waitForResponse(`**/api/${late}`)
    const again = page.waitForRequest("**/api/map")
    await note.click()
    await expect(page.getByRole("alert").first()).toContainText("Nightbook is not running.")
    letGo()
    await answered
    await again
    await expect(page.locator(".offline")).toBeVisible()
  })
}

test("a damaged file is said first, leads to what to do, and hides nothing that can be read", async ({
  page,
}) => {
  await open(page, "broken")
  await expect(page.getByRole("alert")).toContainText("A part of your memory is damaged.")
  await expect(page.getByText("These disagree")).toBeVisible()
  await page.getByRole("button", { name: "What to do" }).click()
  await expect(page.getByRole("heading", { name: "Where it is kept" })).toBeFocused()
  await page.getByRole("button", { name: "Repair it" }).click()
  await expect(page.locator("#kept").getByRole("status")).toBeFocused()
  await expect(page.locator("#kept").getByRole("status")).toContainText("Your memory is repaired.")
  await expect(page.getByRole("alert")).toHaveCount(0)
})

test("a memory that was mended meanwhile says that nothing is damaged", async ({ page }) => {
  await open(page, "broken")
  await page.route("**/api/repair", (route) => route.fulfill({ json: { saved: null } }))
  await page.goto("/#/settings/kept")
  await page.getByRole("button", { name: "Repair it" }).click()
  await expect(page.locator("#kept").getByRole("status")).toHaveText("Nothing is damaged.")
})

test("the window hears when the system turns from dark to light", async ({ page }) => {
  // Chrome does not tell of a change if the same object was asked just before. So nobody may ask while the window draws.
  await page.addInitScript(() => {
    const { get } = Object.getOwnPropertyDescriptor(MediaQueryList.prototype, "matches")!
    const counts = window as unknown as { asked: number }
    counts.asked = 0
    Object.defineProperty(MediaQueryList.prototype, "matches", {
      get(this: MediaQueryList) {
        if (/color-scheme|width/.test(this.media)) counts.asked++
        return get!.call(this)
      },
    })
  })
  await open(page, "demo")
  const asked = () => page.evaluate(() => (window as unknown as { asked: number }).asked)
  const before = await asked()
  for (const name of ["Notes", "Conversations"]) await page.getByRole("tab", { name }).click()
  await expect(page.getByRole("tab", { name: "Conversations", selected: true })).toBeVisible()
  expect(await asked()).toBe(before)
  for (const colorScheme of ["light", "dark"] as const) {
    await page.emulateMedia({ colorScheme })
    await expect(page.locator("html")).toHaveAttribute("data-theme", colorScheme)
  }
})

test("search models that are only just asked for are on their way", async ({ page }) => {
  await open(page, "demo")
  await page.route("**/api/state", async (route) => {
    const response = await route.fetch()
    const models = { state: "missing", done: 0, total: 325_044_860, waiting: 0, error: null, next: null }
    await route.fulfill({ response, json: { ...(await response.json()), models } })
  })
  await page.reload()
  await page.goto("/#/settings/search")
  const search = page.locator("#search")
  await expect(search).toContainText("On the way")
  await expect(search.getByRole("switch", { name: "Search by meaning" })).toBeChecked()
})

test("what needs a look is opened at its place in the settings", async ({ page }) => {
  await open(page, "trouble")
  await page.getByRole("button", { name: "Your computers need a look" }).click()
  await expect(page.getByRole("heading", { name: "Computers", exact: true })).toBeFocused()
  await expect(page.getByRole("heading", { name: "Computers", exact: true })).toBeInViewport()
})

test("search models that did not arrive say why, and when the next try is", async ({ page }) => {
  await open(page, "trouble")
  await page.goto("/#/settings/search")
  const search = page.locator("#search")
  await expect(search).toContainText("The search models did not arrive.")
  await expect(search).toContainText("It tries again in 5 minutes.")
  await search.getByRole("button", { name: "Try again" }).click()
  await expect(search.getByRole("progressbar")).toBeVisible()
  await expect(search.getByRole("alert")).toHaveCount(0)
})

test("a memory that cannot be read at all says so", async ({ page }) => {
  const said = { error: "The file with your memory is damaged.", help: "Run `nightbook stop`." }
  await page.route("**/api/map", (route) => route.fulfill({ status: 500, json: said }))
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("alert")).toContainText("The file with your memory is damaged.")
  await expect(page.getByRole("alert")).toContainText("Run nightbook stop")
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
})

test("a memory with conversations and no notes opens on the conversations", async ({ page }) => {
  await page.route("**/api/map", async (route) => {
    const answer = await route.fetch()
    await route.fulfill({ json: { ...(await answer.json()), notes: [] } })
  })
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("tab", { name: "Conversations", selected: true })).toBeVisible()
})

test("an empty memory says how it fills up", async ({ page }) => {
  await open(page, "empty")
  await expect(page.getByRole("heading", { name: "No conversations yet" })).toBeVisible()
  await page.getByRole("button", { name: "Skip setup" }).click()
  await expect(page.getByRole("heading", { name: "No notes yet" })).toBeVisible()
  await page.keyboard.press("3")
  await expect(page.getByRole("heading", { name: "No conversations yet" })).toBeVisible()
  await page.keyboard.press("1")
  await expect(page.getByRole("heading", { name: "Nothing waits for you" })).toBeVisible()

  const first = {
    text: "Kettles are descaled on the first of the month.",
    project: "github.com/maralind/kettle",
  }
  await ask(page, "POST", "/api/notes", { ...first, about: [], agent: "claude" })
  await page.getByRole("button", { name: first.text }).click()
  await expect(page.getByRole("heading", { name: first.text })).toBeVisible()
})

for (const width of [320, 400, 768, 1024]) {
  test(`everything fits at ${width} pixels`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await open(page, "demo")
    const project = encodeURIComponent("github.com/maralind/tidemark")
    for (const place of ["", `project/${project}`, "settings", "add", "recovery"]) {
      await page.goto(`/#/${place}`)
      const wider = await page.evaluate(() => {
        const inside = [...document.querySelectorAll<HTMLElement>(".list, .details, .page, .stage")]
        return inside.filter((element) => element.scrollWidth > element.clientWidth).map((e) => e.className)
      })
      expect(wider).toEqual([])
    }
    await page.goto("/#/")
    const map = (await page.locator(".sky").boundingBox())!
    expect(map.width).toBeGreaterThanOrEqual(width === 768 ? 700 : 320)
    expect(map.height).toBeGreaterThan(180)
  })
}

test("the build is small, asks nobody else for anything and holds nothing made up", async ({
  baseURL,
  page,
}) => {
  const asked: string[] = []
  page.on("request", (request) => asked.push(new URL(request.url()).origin))
  const errors: string[] = []
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()))
  await open(page, "demo")
  expect([...new Set(asked)]).toEqual([baseURL])
  expect(errors).toEqual([])

  const html = readFileSync("dist/index.html", "utf8").replaceAll("&#39;", "'")
  expect(html).toContain("default-src 'none'; script-src 'self'; style-src 'self'")
  expect(html).not.toMatch(/<script(?![^>]*src=)|<style/)
  const code = readdirSync("dist/assets").filter((name) => /\.(js|css)$/.test(name))
  const texts = code.map((name) => readFileSync(`dist/assets/${name}`, "utf8"))
  const zipped = texts.reduce((sum, text) => sum + gzipSync(text).length, gzipSync(html).length)
  console.log(`  ${(zipped / 1000).toFixed(1)} KB zipped, without fonts`)
  expect(zipped).toBeLessThan(400_000)
  expect(texts.join()).not.toMatch(/maralind|tidemark|Marstrand/)
})

for (const [what, address, after] of [
  ["the pairing", "**/api/sharing/pairing", /GitHub/],
  ["the ways", "**/api/sharing", /GitHub/],
] as const) {
  test(`adding a computer can be tried again when ${what} cannot be read`, async ({ page }) => {
    await open(page, "pair")
    await page.route(address, (route) => route.fulfill({ status: 500, json: { error: "No luck" } }))
    await page.goto("/#/add")
    await expect(page.getByRole("alert")).toContainText("No luck")
    await page.unroute(address)
    await page.getByRole("button", { name: "Try again" }).click()
    await expect(page.getByRole("button", { name: after }).first()).toBeVisible()
  })
}

for (const width of [900, 400]) {
  test(`at ${width} pixels an open note takes the place of the list, and gives it back`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await open(page, "demo")
    const row = page.getByRole("button", { name: /^Map tiles come from/ })
    await row.press("Enter")
    await expect(details(page)).toBeFocused()
    await expect(page.getByRole("button", { name: "Approve all" })).toBeHidden()
    await page.keyboard.press("Escape")
    await expect(row).toBeFocused()

    await row.press("Enter")
    await expect(details(page)).toBeFocused()
    await search(page, "charts")
    await expect(page.locator(".list mark").first()).toBeVisible()
    await expect(details(page)).toBeHidden()
    await expect(page.getByRole("textbox", { name: "Search" })).toHaveValue("charts")
    await expect(page.getByRole("textbox", { name: "Search" })).toBeFocused()
  })
}

test("a hidden window gives its connection back when another one is used, and catches up later", async ({
  page,
  context,
}) => {
  await open(page, "demo")
  const see = (state: "hidden" | "visible") =>
    page.evaluate((state) => {
      Object.defineProperty(document, "visibilityState", { value: state, configurable: true })
      document.dispatchEvent(new Event("visibilitychange"))
    }, state)

  const gone = page.waitForEvent("requestfailed", (request) => request.url().endsWith("/api/changes"))
  await see("hidden")
  await (await context.newPage()).goto("/#ticket=demo")
  await gone
  const back = page.waitForRequest("**/api/changes")
  const read = page.waitForRequest("**/api/map")
  await see("visible")
  await back
  await read
})

test("many windows are open at once, and the next one still gets an answer", async ({ page, context }) => {
  await open(page, "demo")
  for (let i = 0; i < 8; i++) {
    for (const old of context.pages()) {
      await old.evaluate(() =>
        Object.defineProperty(document, "visibilityState", { value: "hidden", configurable: true }),
      )
    }
    const next = await context.newPage()
    await next.goto("/#ticket=demo")
    await expect(next.getByText("These disagree")).toBeVisible()
  }
})
