import { readdirSync, readFileSync } from "node:fs"
import { gzipSync } from "node:zlib"
import { expect } from "@playwright/test"
import { test } from "./test"
import { pressOn } from "./drawn"
import { ask, memories, open, openTopic, panel, titled } from "./open"

test("without a ticket the window says how to open it", async ({ page }) => {
  await page.goto("/")
  await expect(page.getByRole("heading", { name: "Open it from your terminal" })).toBeVisible()
  await expect(page.getByRole("button", { name: "vixi-memory open" })).toBeVisible()
})

test("the command is copied also where another app forbids it", async ({ page }) => {
  await page.addInitScript(() => {
    navigator.clipboard.writeText = () => Promise.reject(new Error("forbidden"))
    addEventListener("copy", (event) => (document.title = event.clipboardData!.getData("text/plain")))
  })
  await open(page, "wrong")
  await page.getByRole("button", { name: "vixi-memory open" }).click()
  await expect(page.getByRole("status")).toHaveText("Copied")
  await expect(page).toHaveTitle("vixi-memory open")
})

test("a program that stops is noticed, and so is its return", async ({ page, context }) => {
  await page.route(/api\/(?!session)/, (route) => route.abort())
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("heading", { name: "Vixi Memory is not running" })).toBeVisible()
  await page.unrouteAll()
  await page.getByRole("button", { name: "Try again" }).click()
  await expect(page.locator(".map")).toBeVisible()

  const { id } = await titled(page, "Coffee without milk")
  await context.setOffline(true)
  await page.evaluate((id) => (location.hash = `#/note/${id}`), id)
  await expect(page.getByRole("alert").first()).toContainText("Vixi Memory is not running.")
  await context.setOffline(false)
})

test("while the program starts the window says that it connects, and then what to do", async ({ page }) => {
  await page.clock.install()
  await page.route(/api\/(?!session)/, () => {})
  const asked = page.waitForRequest("**/api/changes")
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("status")).toHaveText("Vixi MemoryConnecting")
  await asked
  await page.clock.runFor(9000)
  await expect(page.getByRole("heading", { name: "Vixi Memory does not answer" })).toBeVisible()
  await page.unrouteAll()
  await page.getByRole("button", { name: "Try again" }).click()
  await expect(page.locator(".map")).toBeVisible()
})

test("when the program stops, what was read stays, with the time it is from", async ({ page }) => {
  await open(page, "demo")
  const { id } = await titled(page, "Coffee without milk")
  await page.route(/api\//, (route) => route.abort())
  await page.evaluate((id) => (location.hash = `#/note/${id}`), id)
  const strip = page.locator(".news")
  await expect(strip).toHaveText(
    /^Vixi Memory is not running\. You see how things were at \d\d:\d\d\. To start it again, run vixi-memory open$/,
  )
  // It is said once, the note that is known stays, and nothing can be pressed that would not work.
  await expect(page.getByText("Vixi Memory is not running")).toHaveCount(1)
  await expect(panel(page).getByRole("heading", { name: "Coffee without milk" })).toBeVisible()
  await expect(panel(page).locator(".actions")).toHaveJSProperty("inert", true)
  // It takes a place of its own and lies over nothing.
  const [above, inside] = [await strip.boundingBox(), await page.locator(".frame").boundingBox()]
  expect(inside!.y).toBeGreaterThanOrEqual(above!.y + above!.height)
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
    await expect(page.locator(".map")).toBeVisible()
    const { id } = await titled(page, "Coffee without milk")
    await page.route(/api\//, (route) => route.abort())
    const answered = page.waitForResponse(`**/api/${late}`)
    const again = page.waitForRequest("**/api/map")
    await page.evaluate((id) => (location.hash = `#/note/${id}`), id)
    await expect(page.getByRole("alert").first()).toContainText("Vixi Memory is not running.")
    letGo()
    await answered
    await again
    await expect(page.locator(".news.bad")).toBeVisible()
  })
}

test("a damaged file is said first, leads to what to do, and hides nothing that can be read", async ({
  page,
}) => {
  await open(page, "broken")
  await expect(page.getByRole("alert")).toContainText("A part of your memory is damaged.")
  await expect(page.locator(".map")).toBeVisible()
  await page.getByRole("button", { name: "What to do" }).click()
  await expect(page.getByRole("heading", { name: "What is kept" })).toBeFocused()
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
  for (const name of ["Projects", "Taste"]) {
    await openTopic(page, name)
    await expect(panel(page).getByRole("heading", { name })).toBeVisible()
  }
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
  await expect(page.getByText("Your computers need a look.")).toBeVisible()
  await page.getByRole("button", { name: "Show", exact: true }).click()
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
  const said = { error: "The file with your memory is damaged.", help: "Run `vixi-memory stop`." }
  await page.route("**/api/map", (route) => route.fulfill({ status: 500, json: said }))
  await page.goto("/#ticket=demo")
  await expect(page.getByRole("alert")).toContainText("The file with your memory is damaged.")
  await expect(page.getByRole("alert")).toContainText("Run vixi-memory stop")
  await expect(page.getByRole("button", { name: "Try again" })).toBeVisible()
})

test("an empty memory says what to do, and shows the first one as soon as it is saved", async ({ page }) => {
  await open(page, "0", { started: true })
  await expect(
    page.getByRole("heading", { name: "Tell any of your AI apps something it should remember." }),
  ).toBeVisible()
  await expect(page.getByText("I'm vegetarian. Remember that.")).toBeVisible()
  await expect(page.getByRole("button", { name: "Show as a list" })).toHaveCount(0)
  await ask(page, "POST", "/api/pretend", { text: "Likes short answers.", place: ["How I work"] })
  await expect(page.getByRole("combobox", { name: "Search your memories" })).toBeVisible()
  expect(await memories(page)).toHaveLength(1)
})

test("the first memory goes where the person presses on the empty map", async ({ page }) => {
  await open(page, "0", { started: true })
  await page.getByRole("button", { name: "Write a memory" }).click()
  await page.keyboard.type("Tea after lunch.")
  // All sections are faint as long as nothing is in them.
  await pressOn(page, "Taste", 0.2)
  await expect(panel(page).getByRole("combobox", { name: "Place" })).toHaveValue("Taste")
  await panel(page).getByRole("button", { name: "Save" }).click()
  await expect(panel(page).getByRole("heading", { name: "Tea after lunch" })).toBeVisible()
  expect((await memories(page)).map(({ place }) => place)).toEqual([["Taste"]])
})

test("where no agent is connected, that comes first", async ({ page }) => {
  await open(page, "fresh", { started: true })
  await page.getByRole("button", { name: "Connect an AI app" }).click()
  await expect(page.getByRole("heading", { name: "AI apps" })).toBeFocused()
})

test("where no app is that it knows, it says which there could be", async ({ page }) => {
  await open(page, "alone")
  const text = page.getByText("Vixi Memory found none of the AI apps it works with on this computer:")
  await expect(text).toContainText("Claude Code, Claude Desktop, Codex (also in the ChatGPT desktop app),")
  await expect(text).toContainText(", and T3 Code through the apps it runs.")
  await expect(text).toContainText("Another app that can start an MCP server can use it too")
  await expect(text).toContainText("vixi-memory mcp")
})

test("the first steps are two, and they do not come again", async ({ page }) => {
  await open(page, "fresh")
  await expect(page.getByRole("heading", { name: "Connect your AI apps" })).toBeVisible()
  await page.getByRole("button", { name: "Continue" }).click()
  await page
    .getByRole("button", { name: /Open the map|Done|Skip|Not now/ })
    .first()
    .click()
  await expect(page.locator(".map")).toBeVisible()
  await page.reload()
  await expect(page.locator(".map")).toBeVisible()
})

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
    await expect(next.locator(".map")).toBeVisible()
  }
})
