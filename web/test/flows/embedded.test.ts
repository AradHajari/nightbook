import { readFileSync, statSync } from "node:fs"
import AxeBuilder from "@axe-core/playwright"
import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import { found, heard, openChat, openMemory } from "./chat"

const asksForFullscreen = (page: Page) => heard(page, "ui/request-display-mode")

test("the map comes up inside a chat, in its colours and without a network", async ({ baseURL, page }) => {
  const errors: string[] = []
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()))
  const asked: string[] = []
  page.on("request", (request) => request.frame() !== page.mainFrame() && asked.push(request.url()))

  const card = await openChat(page)
  await expect(card.getByRole("application", { name: /^Map/ })).toBeVisible()
  await expect(card.locator(".frame")).toHaveAttribute("data-card")
  // There is no room for more buttons.
  await expect(card.locator(".map-tools").getByRole("button")).toHaveAccessibleName("Show everything")
  await expect(page.locator("iframe")).toHaveCSS("height", "420px")
  await expect(card.locator("body")).toHaveCSS("background-color", "rgb(22, 22, 22)")
  expect(await heard(page, "ui/initialize")).toMatchObject([{ protocolVersion: "2026-01-26" }])

  await card.getByRole("application").focus()
  await expect(async () => {
    await page.keyboard.press("ArrowUp")
    await expect(card.locator(".map ~ [role=status]").first()).not.toBeEmpty({ timeout: 100 })
  }).toPass()
  await page.keyboard.press("Enter")
  await expect(card.locator(".panel")).toBeVisible()

  expect(asked.filter((url) => !url.startsWith("data:"))).toEqual([`${baseURL}/host/window`])
  expect(errors.filter((text) => !text.includes("404"))).toEqual([])
})

test("what the agent was asked to show is searched for at once", async ({ page }) => {
  const card = await openChat(page, "query=charts")
  await expect(card.getByRole("combobox", { name: "Search your memories" })).toHaveValue("charts")
  await expect(card.locator(".results mark").first()).toBeVisible()
  // The chat keeps the keyboard.
  expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BODY")

  await found(card).first().click()
  await expect(card.locator(".panel")).toBeVisible()
  await card.getByRole("button", { name: "Clear the search" }).click()
  await expect(card.locator(".results")).toBeHidden()
})

test("with nothing saved it says what to say, and not to connect what is connected", async ({ page }) => {
  const card = await openChat(page, "ticket=empty")
  await expect(card.getByRole("button", { name: "I'm vegetarian. Remember that." })).toBeVisible()
  await expect(card.getByRole("button", { name: "Connect an AI app" })).toHaveCount(0)
})

test("where nothing may be changed, a memory says where it can be", async ({ page }) => {
  const card = await openChat(page)
  await openMemory(card, "Uses pnpm in every project")
  await expect(card.locator(".panel .actions")).toHaveCount(0)
  await page.keyboard.press("e")
  await expect(card.locator("textarea")).toHaveCount(0)
  await expect(card.locator(".panel")).toContainText("vixi-memory open")
  await expect(card.getByRole("button", { name: /to check$/ })).toHaveCount(0)

  await openMemory(card, "Offline charts reach 25 kilometres")
  await expect(card.getByRole("heading", { name: "These disagree" })).toBeVisible()
  await expect(card.getByRole("button", { name: /^This one/ })).toHaveCount(0)
  expect(await heard(page, "tools/call")).toEqual([])
})

test("the whole window has everything to read and nothing to change", async ({ page }) => {
  const card = await openChat(page)
  await card.getByRole("button", { name: "Use the whole window" }).click()
  await expect(card.getByRole("button", { name: "Show as a list" })).toBeVisible()
  expect(await asksForFullscreen(page)).toEqual([{ mode: "fullscreen" }])
  await openMemory(card, "Uses pnpm in every project")
  for (const name of ["Edit", "Move", "Forget", "Settings"]) {
    await expect(card.getByRole("button", { name, exact: true })).toHaveCount(0)
  }
  // Out of the memory, out of its topics, and then back into the chat.
  await expect(async () => {
    await page.keyboard.press("Escape")
    await expect(card.locator(".frame")).toHaveAttribute("data-card", "true", { timeout: 200 })
  }).toPass()
  expect(await asksForFullscreen(page)).toEqual([{ mode: "fullscreen" }, { mode: "inline" }])
})

test("an app that may change the memory has all buttons", async ({ page }) => {
  const card = await openChat(page, "write&page")
  await card.getByRole("button", { name: /to check$/ }).click()
  await card.locator(".panel").getByRole("button", { name: "Yes" }).click()
  await expect
    .poll(() => heard(page, "tools/call"))
    .toMatchObject([
      {
        name: "window",
        arguments: {
          method: "POST",
          path: "/api/marks",
          body: { marks: [{ field: "confirmed", on: true }] },
        },
      },
    ])
  await card.getByRole("button", { name: "Settings" }).click()
  await expect(card.getByRole("heading", { name: "Settings" })).toBeVisible()
  await expect(card.getByRole("heading", { name: "Look" })).toHaveCount(0)
})

test("an edit keeps what was typed if the memory was changed meanwhile, though no app tells the status", async ({
  page,
}) => {
  const card = await openChat(page, "write&page")
  await openMemory(card, "Uses pnpm in every project")
  await page.keyboard.press("e")
  const panel = card.locator(".panel")
  const title = panel.getByRole("textbox", { name: "Title" })
  await title.fill("Uses pnpm 11 everywhere")
  await page.evaluate(async () => {
    const { notes } = await window.ask("GET", "/api/map")
    const { id } = notes.find((note: { title: string }) => note.title === "Uses pnpm in every project")
    await window.ask("PUT", `/api/notes/${id}`, { title: "Uses pnpm and mise" })
  })
  await panel.getByRole("button", { name: "Save" }).click()
  await expect(panel.getByRole("alert")).toContainText("This memory was changed meanwhile.")
  await expect(title).toHaveValue("Uses pnpm 11 everywhere")
  await panel.getByRole("button", { name: "Save" }).click()
  await expect(panel.getByRole("heading", { name: "Uses pnpm 11 everywhere" })).toBeVisible()
})

test("a computer can be added from inside another app", async ({ page }) => {
  const card = await openChat(page, "write&page")
  await card.getByRole("button", { name: "Settings" }).click()
  await card.getByRole("button", { name: "Add a computer" }).click()
  await expect(card.locator(".code")).toBeVisible()
  // There is no stream of changes, so the numbers come with the next look, every five seconds.
  await expect(card.locator(".numbers")).toBeVisible({ timeout: 12_000 })
})

test("the window follows the look of the app", async ({ page }) => {
  const card = await openChat(page)
  await expect(card.locator("html")).toHaveAttribute("data-theme", "dark")
  await expect(card.getByRole("application")).toBeVisible()
  await page.evaluate(() => window.change({ theme: "light" }))
  await expect(card.locator("html")).toHaveAttribute("data-theme", "light")
  await expect(card.locator("body")).toHaveCSS("background-color", "rgb(255, 255, 255)")
})

test("changes and a sleeping program are noticed without a stream", async ({ page }) => {
  await page.clock.install()
  const card = await openChat(page)
  await openMemory(card, "Uses pnpm in every project")
  await page.evaluate(() => (window.asleep = true))
  await page.clock.fastForward(5000)
  await expect(card.getByRole("alert")).toContainText("Vixi Memory is stopped.")
  await page.evaluate(() => (window.asleep = false))
  await page.clock.fastForward(5000)
  await expect(card.getByRole("alert")).toHaveCount(0)
})

test("a program that sleeps from the start can be tried again", async ({ page }) => {
  await page.addInitScript(() => {
    // The chat says itself that the program is awake, before anything is asked.
    let asleep = true
    Object.defineProperty(window, "asleep", {
      get: () => asleep,
      set: (to) => (asleep = to === "no" ? false : asleep),
    })
  })
  const card = await openChat(page)
  await expect(card.getByRole("heading", { name: "Vixi Memory is stopped" })).toBeVisible()
  await page.evaluate(() => Object.assign(window, { asleep: "no" }))
  await card.getByRole("button", { name: "Try again" }).click()
  await expect(card.getByRole("application", { name: /^Map/ })).toBeVisible()
})

test("without an answer the window goes its own way after a second", async ({ page }) => {
  const card = await openChat(page, "silent")
  await expect(card.locator("html")).toHaveAttribute("data-theme", /./)
  await expect(card.locator("h1")).toHaveCount(0)
  await expect(card.getByRole("heading", { name: "Open it from your terminal" })).toBeVisible()
  await expect(card.locator("html")).not.toHaveAttribute("data-embedded")
})

test("fullscreen is not offered where the app does not have it", async ({ page }) => {
  const card = await openChat(page, "small")
  await expect(card.getByRole("button", { name: "Show everything" })).toBeVisible()
  await expect(card.getByRole("button", { name: "Use the whole window" })).toHaveCount(0)
})

test("the wheel belongs to the chat, a pinch to the map", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 420 })
  const card = await openChat(page)
  await expect(card.getByRole("application")).toBeVisible()
  await page.mouse.move(600, 330)
  await page.mouse.wheel(0, 120)
  await expect.poll(() => page.evaluate(() => scrollY)).toBeGreaterThan(60)
})

for (const [name, asked, words] of [
  ["the map", "", null],
  ["results", "query=charts", null],
  ["a memory", "", "Uses pnpm in every project"],
  ["memories that disagree", "write", "Offline charts reach 25 kilometres"],
  ["nothing", "ticket=empty", null],
  ["a failure", "ticket=broken", null],
] as const) {
  for (const width of [700, 360]) {
    test(`${name} in a card of ${width} pixels, night and paper`, async ({ page }) => {
      await page.emulateMedia({ reducedMotion: "reduce" })
      const card = await openChat(page, `${asked}&width=${width}`)
      await expect(card.getByRole("application")).toBeAttached()
      if (asked.startsWith("query")) await expect(card.locator(".results mark").first()).toBeVisible()
      if (words) await openMemory(card, words)
      const wider = await card
        .locator(".results, .panel, .bar")
        .evaluateAll((all) =>
          all.filter((one) => one.scrollWidth > one.clientWidth).map((one) => one.className),
        )
      expect(wider).toEqual([])
      for (const theme of ["dark", "light"]) {
        await page.evaluate((theme) => window.change({ theme }), theme)
        await expect(card.locator("html")).toHaveAttribute("data-theme", theme)
        const { violations } = await new AxeBuilder({ page }).include("iframe").analyze()
        expect(
          violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(" | ")}`),
        ).toEqual([])
      }
    })
  }
}

test("the one file is whole, small and holds nothing made up", () => {
  const html = readFileSync("dist/embedded.html", "utf8")
  console.log(`  ${(statSync("dist/embedded.html").size / 1000).toFixed(0)} KB in one file`)
  expect(html.length).toBeLessThan(700_000)
  expect(html.startsWith("<!doctype html>")).toBe(true)
  expect(html.match(/@font-face/g)).toHaveLength(2)
  expect(html).not.toMatch(/<script[^>]* src=|<link|url\((?!data:|#)/)
  expect(html).not.toMatch(/maralind|tidemark|Marstrand/)
})
