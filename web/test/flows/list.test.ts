import { expect } from "@playwright/test"
import { memories, open, openMemory, panel, search } from "./open"
import { test } from "./test"

test("the list has the same as the map, and stays as it was chosen", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Show as a list" }).click()
  const tree = page.getByRole("tree", { name: "Your memories" })
  await expect(tree.getByRole("treeitem", { name: /^Projects/ })).toHaveAttribute("aria-expanded", "true")
  await tree.getByRole("treeitem", { name: /^Tidemark/ }).click()
  await expect(panel(page).getByRole("heading", { name: "Tidemark" })).toBeVisible()
  await tree.getByRole("treeitem", { name: /^Opens on the last harbour/ }).click()
  await expect(panel(page).getByRole("heading", { name: "Opens on the last harbour" })).toBeVisible()
  await expect(tree.getByRole("treeitem", { selected: true })).toHaveText("Opens on the last harbour")
  await page.reload()
  await expect(tree).toBeVisible()
  await page.getByRole("button", { name: "Show the map" }).click()
  await expect(page.locator(".map")).toBeVisible()
})

test("every memory is in it", async ({ page }) => {
  await open(page, "12", { started: true })
  await page.getByRole("button", { name: "Show as a list" }).click()
  const all = await memories(page)
  await expect(page.locator(".tree-leaf")).toHaveCount(all.length)
})

test("it is gone through with the keys of every tree", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Show as a list" }).click()
  const here = page.locator("[role=treeitem]:focus")
  await page.locator("[role=treeitem][tabindex='0']").focus()
  await page.keyboard.press("End")
  await page.keyboard.press("Home")
  await expect(here).toHaveText(/^Me/)
  await page.keyboard.press("ArrowLeft")
  await expect(here).toHaveAttribute("aria-expanded", "false")
  await page.keyboard.press("ArrowDown")
  await expect(here).toHaveText(/^How I work/)
  await page.keyboard.press("ArrowRight")
  await page.keyboard.press("ArrowRight")
  await expect(here).toHaveAttribute("aria-expanded", "true")
  await page.keyboard.press("ArrowRight")
  await expect(here).toHaveClass("tree-leaf")
  const title = (await here.locator(".tree-name").textContent())!
  await page.keyboard.press("Enter")
  await expect(panel(page).getByRole("heading", { name: title })).toBeVisible()
  await expect(panel(page)).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(here).toContainText(title)
})

test("a narrow window begins with it, and what is open covers only a part of it", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page, "demo")
  await expect(page.getByRole("tree")).toBeVisible()
  await openMemory(page, "Coffee without milk")
  const row = page.getByRole("treeitem", { name: "Coffee without milk" })
  await expect(row).toBeInViewport({ ratio: 1 })
  const [line, sheet] = [(await row.boundingBox())!, (await panel(page).boundingBox())!]
  expect(line.y + line.height).toBeLessThanOrEqual(sheet.y)
  await search(page, "pnpm")
  await expect(page.getByRole("option").first()).toBeVisible()
})
