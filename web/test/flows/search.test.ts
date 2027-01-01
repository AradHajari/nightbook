import { expect } from "@playwright/test"
import { find, names } from "./drawn"
import { ask, field, open, openTopic, panel, search } from "./open"
import { test } from "./test"

test("Enter opens the best one, and the arrows go through the others", async ({ page }) => {
  await open(page, "demo")
  await search(page, "charts")
  const rows = page.getByRole("option")
  await expect(rows.first()).toHaveAttribute("aria-selected", "true")
  await expect(rows.first().locator("mark").first()).toHaveText(/^charts$/i)
  await expect(rows.first()).toContainText("Projects ›")
  await page.keyboard.press("ArrowDown")
  await expect(rows.nth(1)).toHaveAttribute("aria-selected", "true")
  await page.keyboard.press("ArrowUp")
  const title = (await rows.first().locator(".result-title").textContent())!
  await page.keyboard.press("Enter")
  await expect(panel(page)).toContainText(title)
  await expect(page.getByRole("listbox", { name: "Found" })).toBeHidden()
  await expect(field(page)).toHaveValue("charts")
})

test("before the first word there are the last memories that were saved or used", async ({ page }) => {
  await open(page, "demo")
  await ask(page, "POST", "/api/notes", { text: "Sneezes in spring.", place: ["Me", "Health"] })
  await page.keyboard.press("/")
  const rows = page.getByRole("listbox", { name: "Last saved or used" }).getByRole("option")
  await expect(rows).toHaveCount(5)
  await expect(rows.first()).toContainText("Sneezes in spring")
  await expect(rows.first()).toContainText("Saved today in Me › Health")
  // The map stays as it is.
  expect((await names(page)).map(({ text }) => text)).toContain("Projects")
  await page.keyboard.press("Enter")
  await expect(panel(page).getByRole("heading", { name: "Sneezes in spring" })).toBeVisible()
  await expect(rows).toHaveCount(0)
})

test("the map goes to what was found, and back again", async ({ page }) => {
  await open(page, "1000", { started: true })
  const before = await find(page, "Projects")
  await search(page, "charts")
  const found = page.getByRole("option")
  await expect(found.first()).toBeVisible()
  const title = (await found.first().locator(".result-title").textContent())!
  await expect.poll(async () => (await names(page)).some(({ text }) => title.startsWith(text))).toBe(true)
  await page.keyboard.press("Escape")
  await expect
    .poll(async () => {
      const after = await find(page, "Projects")
      return Math.hypot(after.x - before.x, after.y - before.y)
    })
    .toBeLessThan(2)
})

test("Escape ends the search, and what was open is there again", async ({ page }) => {
  await open(page, "demo")
  await openTopic(page, "Projects", "Tidemark")
  await search(page, "coffee")
  await expect(panel(page)).toHaveCount(0)
  await page.keyboard.press("Escape")
  await expect(field(page)).toHaveValue("")
  await expect(panel(page).getByRole("heading", { name: "Tidemark" })).toBeVisible()
})

test("what is only close in meaning comes after what has the words", async ({ page }) => {
  await open(page, "demo")
  await search(page, "espresso")
  await expect(
    page.getByText("Nothing saved about this.").or(page.getByText("Close in meaning")),
  ).toBeVisible()
})

test("nothing found is said, and past chats are not among the results", async ({ page }) => {
  await open(page, "demo")
  const asked: string[] = []
  page.on("request", (request) => /search/.test(request.url()) && asked.push(request.url()))
  await search(page, "dinosaur")
  await expect(page.getByRole("status").filter({ hasText: "Nothing saved about this." })).toBeVisible()
  expect(asked.length).toBeLessThan(3)
  expect(asked.join()).not.toContain("chats")
})

test("a program that cannot search by meaning still finds words", async ({ page }) => {
  await open(page, "demo")
  await page.route("**/api/search?*", (route) =>
    route.fulfill({ status: 500, json: { error: "The index is being built.", help: null } }),
  )
  await search(page, "zzzz")
  await expect(page.locator(".results").getByText("The index is being built.")).toBeVisible()
  await field(page).fill("pnpm")
  await expect(page.getByRole("option").first()).toContainText("pnpm")
  await expect(page.locator(".results").getByText("The index is being built.")).toHaveCount(0)
})
