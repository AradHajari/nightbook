import { readFileSync, statSync } from "node:fs"
import AxeBuilder from "@axe-core/playwright"
import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import { heard, openChat, openNote } from "./chat"

const asksForFullscreen = (page: Page) => heard(page, "ui/request-display-mode")

test("the map comes up inside a chat, in its colours and without a network", async ({ baseURL, page }) => {
  const errors: string[] = []
  page.on("console", (message) => message.type() === "error" && errors.push(message.text()))
  const asked: string[] = []
  page.on("request", (request) => request.frame() !== page.mainFrame() && asked.push(request.url()))

  const card = await openChat(page)
  await expect(card.getByRole("application", { name: /^Map/ })).toBeVisible()
  await expect(card.locator(".frame")).toHaveAttribute("data-card")
  await expect(card.getByRole("tab")).toHaveCount(0)
  await expect(page.locator("iframe")).toHaveCSS("height", "420px")
  await expect(card.locator("body")).toHaveCSS("background-color", "rgb(22, 22, 22)")
  expect(await heard(page, "ui/initialize")).toMatchObject([{ protocolVersion: "2026-01-26" }])

  await card.getByRole("application").focus()
  await expect(async () => {
    await page.keyboard.press("ArrowUp")
    await expect(card.locator(".sky [role=status]")).not.toBeEmpty({ timeout: 100 })
  }).toPass()
  await page.keyboard.press("Enter")
  await expect(card.locator(".details")).toBeVisible()

  expect(asked.filter((url) => !url.startsWith("data:"))).toEqual([`${baseURL}/host/window`])
  expect(errors.filter((text) => !text.includes("404"))).toEqual([])
})

test("what the agent was asked to show is searched for at once", async ({ page }) => {
  const card = await openChat(page, "query=charts")
  await expect(card.getByRole("textbox", { name: "Search" })).toHaveValue("charts")
  await expect(card.locator(".list mark").first()).toBeVisible()
  await expect(card.getByText("Search by meaning")).toBeHidden()
  // The chat keeps the keyboard.
  expect(await page.evaluate(() => document.activeElement?.tagName)).toBe("BODY")

  await card.locator(".list .row-open").first().click()
  await expect(card.getByRole("region", { name: "Note" })).toBeVisible()
  await card.getByRole("button", { name: "Close" }).click()
  await expect(card.locator(".list mark").first()).toBeVisible()
  await card.getByRole("button", { name: "Clear search" }).click()
  await expect(card.locator(".list")).toBeHidden()
})

test("where nothing may be changed, a note says where it can be", async ({ page }) => {
  const card = await openChat(page)
  await openNote(card, "Map tiles come from")
  await expect(card.locator(".details .actions")).toHaveCount(0)
  await page.keyboard.press("e")
  await expect(card.getByRole("textbox", { name: "Search" })).toBeVisible()
  await expect(card.locator("textarea")).toHaveCount(0)

  await expect(card.getByText("To change this, run nightbook open")).toBeVisible()
  await expect(card.getByRole("button", { name: "Copy" })).toBeVisible()

  await card.getByRole("button", { name: /Open the conversation/ }).click()
  await expect(card.locator(".messages")).toBeVisible()
  await expect(card.locator(".details .actions")).toHaveCount(0)
  await card.getByRole("button", { name: "Back" }).click()
  await expect(card.getByRole("region", { name: "Note" })).toBeVisible()

  await openNote(card, "Offline charts cover 25")
  await expect(card.getByRole("button", { name: /^Keep/ })).toHaveCount(0)
  await card.locator(".details .row-open", { hasText: "the whole coast" }).click()
  await expect(card.getByRole("heading", { name: /the whole coast/ })).toBeVisible()
  expect(await heard(page, "tools/call")).toEqual([])
  // The words do not touch the line above them.
  const free = await card.locator(".details").evaluate((one) => {
    const [words, bar] = [".sentence", ".details-bar"].map((name) =>
      one.querySelector(name)!.getBoundingClientRect(),
    )
    return words.top - bar.bottom
  })
  expect(free).toBeGreaterThanOrEqual(12)
})

test("the whole window has everything to read and nothing to change", async ({ page }) => {
  const card = await openChat(page)
  await card.getByRole("button", { name: "Use the whole window" }).click()
  await expect(card.getByRole("tab", { name: "Review" })).toBeVisible()
  expect(await asksForFullscreen(page)).toEqual([{ mode: "fullscreen" }])

  await card.getByRole("tab", { name: "Review" }).click()
  await expect(card.getByText("Not approved yet")).toBeVisible()
  // Nothing is asked where nobody can answer.
  await expect(card.getByText("These disagree", { exact: true })).toBeVisible()
  await expect(card.getByText("Open Nightbook to approve or change notes: run nightbook open")).toBeVisible()
  await expect(card.getByRole("button", { name: "Copy" })).toBeVisible()
  for (const name of ["Approve", "Approve all", "Forget", "Settings"]) {
    await expect(card.getByRole("button", { name, exact: true })).toHaveCount(0)
  }
  await card.getByRole("tab", { name: "Notes" }).click()
  await page.keyboard.press("Escape")
  await expect(card.locator(".frame")).toHaveAttribute("data-card")
  expect(await asksForFullscreen(page)).toEqual([{ mode: "fullscreen" }, { mode: "inline" }])
})

test("an app that may change the memory has all buttons", async ({ page }) => {
  const card = await openChat(page, "write&page")
  await card.getByRole("button", { name: /^Map tiles come from/ }).click()
  await card.locator(".details").getByRole("button", { name: "Approve" }).click()
  await expect(card.locator(".details").getByRole("button", { name: "Approve" })).toHaveCount(0)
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
  await openNote(card, "Map tiles come from")
  await page.evaluate(() => (window.asleep = true))
  await page.clock.fastForward(5000)
  await expect(card.getByRole("alert")).toContainText("Nightbook is stopped.")
  await page.evaluate(() => (window.asleep = false))
  await page.clock.fastForward(5000)
  await expect(card.getByRole("alert")).toHaveCount(0)
})

test("a conversation in the damaged part is not called gone, and can be tried again", async ({ page }) => {
  const json = { error: "The file with your memory is damaged.", help: "Run `nightbook repair`." }
  await page.route("**/api/sessions/*", (route) => route.fulfill({ status: 500, json }))
  const card = await openChat(page, "page")
  await card.getByRole("tab", { name: "Conversations" }).click()
  await card.locator(".list .row-open").first().click()
  const details = card.locator(".details")
  await expect(details.getByRole("alert")).toContainText(json.error)
  await expect(details.getByRole("button", { name: "Try again" })).toBeVisible()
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
  await expect(card.getByRole("heading", { name: "Nightbook is stopped" })).toBeVisible()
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
  await expect(card.getByRole("button", { name: "Closer" })).toBeVisible()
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
  ["a note", "", "Map tiles come from"],
  ["a note that can be changed", "write", "Offline charts cover 25"],
  ["nothing", "ticket=empty", null],
  ["a failure", "ticket=broken", null],
] as const) {
  for (const width of [700, 360]) {
    test(`${name} in a card of ${width} pixels, night and paper`, async ({ page }) => {
      await page.emulateMedia({ reducedMotion: "reduce" })
      const card = await openChat(page, `${asked}&width=${width}`)
      await expect(card.getByRole("application")).toBeAttached()
      if (asked.startsWith("query")) await expect(card.locator(".list mark").first()).toBeVisible()
      if (words) await openNote(card, words)
      const wider = await card
        .locator(".list, .details, .top")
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
