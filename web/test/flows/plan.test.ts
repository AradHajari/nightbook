import { expect, type Page } from "@playwright/test"
import type { Plan } from "../../src/api/types"
import { names } from "./drawn"
import { ask, memories, open, titled } from "./open"
import { openCheckpoint, openPlan } from "./screens"
import { test } from "./test"

/** The window below has one too. */
const title = (page: Page) => page.locator("h1:not(.unseen)")
const became = (page: Page) => page.locator(".became")
const sum = (page: Page) => page.locator(".sum")
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true })
const toggle = (page: Page, name: string) => page.getByRole("switch", { name, exact: true })
const side = (page: Page, name: RegExp) => page.getByRole("radio", { name }).check({ force: true })
const words = async (page: Page) => (await names(page)).map(({ text }) => text)
const placeOf = async (page: Page, title: string) => (await titled(page, title)).place.join("/")
const plans = async (page: Page): Promise<Plan[]> => (await ask(page, "GET", "/api/plans")).plans
/** An agent asks for something. */
const rearrange = (page: Page, asked: object) =>
  ask(page, "POST", "/api/tool", { name: "rearrange", arguments: asked })
/** The person, or another computer, changes something meanwhile. */
async function forget(page: Page, title: string) {
  const { id } = await titled(page, title)
  await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
}

const RENAMED = "Tidemark is now called Seamark"

test("a plan says what it is about, what is there now, and what takes its place", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await expect(title(page)).toHaveText(RENAMED)
  await expect(title(page)).toBeFocused()
  await expect(sum(page)).toHaveText("23 memories become 204 merged2 reworded16 moved1 goes")
  await expect(became(page)).toContainText("Claude suggests this, just now. Nothing has changed yet.")
  const kinds = page.locator(".change-top strong")
  await expect(kinds).toHaveText(["Rename", "Reword", "Reword", "Merge", "Merge", "Let go", "Move"])
  // Few words changed: they are marked. Many did: two plain sentences.
  await expect(page.locator("ins")).toHaveText(["Seamark"])
  await expect(page.locator("del")).toHaveText(["Tidemark"])
  await expect(page.locator(".change").nth(1)).toContainText("The wind overlay uses knots.")
  // The topic of a memory is only said where it is another one than that of the new one.
  await expect(page.locator(".old .place")).toHaveText(["Projects › Tidemark › Anchor alarm"])
})

test("the map shows both, and only what changes moves", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  const where = async () =>
    (await names(page))
      .filter(({ text }) => ["Releases", "Watch app", "Projects"].includes(text))
      .map(({ text, x, y }) => ({ text, x, y }))
      .sort((a, b) => (a.text < b.text ? -1 : 1))
  const after = await where()
  expect(after.length).toBe(3)
  expect(await words(page)).toEqual(expect.arrayContaining(["Seamark", "Harbours", "Wind in knots"]))
  await side(page, /Before/)
  expect(await words(page)).toEqual(expect.arrayContaining(["Tidemark", "Wind in metres per second"]))
  expect(await words(page)).not.toContain("Harbours")
  // Only the dots are a little larger or smaller, with how much is in a topic.
  const before = await where()
  for (const [i, { text, x, y }] of before.entries())
    expect(Math.hypot(x - after[i].x, y - after[i].y), text).toBeLessThan(4)
  // Somebody who looks at one line sees only that on the map.
  await page.locator(".change").nth(1).hover()
  await expect.poll(() => words(page)).not.toContain("Works fully offline")
  expect(await words(page)).toContain("Wind in metres per second")
})

test("one yes does all of it, and undo takes all of it back", async ({ page }) => {
  await open(page, "plan")
  const before = await memories(page)
  await openPlan(page)
  await button(page, "Yes, do it").click()
  await expect(became(page)).toHaveText("Done. Your memory looks like this now.")
  await expect(page.getByRole("switch")).toHaveCount(0)
  expect(await placeOf(page, "Wind in knots")).toBe("Projects/Seamark")
  expect(await placeOf(page, "Search ignores accents")).toBe("Projects/Seamark/Harbours")
  expect((await memories(page)).length).toBe(before.length - 3)
  await button(page, "Undo").click()
  await expect(became(page)).toHaveText("Undone. Everything is as it was before.")
  expect(new Set(await memories(page))).toEqual(new Set(before))
  await page.locator(".compare-foot").getByText("Close").click()
  await expect(page.locator(".plans")).toHaveCount(0)
})

test("undo leaves what was changed since, and says so", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await button(page, "Yes, do it").click()
  await expect(became(page)).toContainText("Done.")
  await forget(page, "Wind in knots")
  await button(page, "Undo").click()
  await expect(became(page)).toHaveText("Undone, except for what was changed since.")
  const wind = page.locator(".change", { hasText: "Wind in knots" })
  await expect(wind).toContainText("Changed since. It stays as it is.")
  await expect(page.locator(".since")).toHaveCount(1)
  const all = (await memories(page)).map(({ title }) => title)
  expect(all).toContain("Works fully offline")
  expect(all).not.toContain("Wind in metres per second")
})

test("single changes too many wait in a plan that has their names", async ({ page }) => {
  await open(page, "demo")
  const { id } = await titled(page, "Uses pnpm in every project")
  await ask(page, "POST", "/api/tool", { name: "forget", arguments: { id, waits: true } })
  await openPlan(page)
  await expect(title(page)).toHaveText("Uses pnpm in every project")
  await expect(sum(page)).toHaveText("1 memory goes")
})

test("what is left out is not counted and not done, and takes along what needs it", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await toggle(page, "Noor reviews the design").click()
  await expect(sum(page)).toContainText("1 reworded")
  await expect(page.getByText("1 left out")).toBeVisible()
  // Seamark is the new name, and five of the others go there.
  await toggle(page, "Seamark").click()
  await expect(page.getByText("1 left out")).toHaveCount(0)
  await expect(toggle(page, "Wind in knots")).toHaveAttribute("aria-checked", "false")
  await expect(toggle(page, "Version 3 ships before 1 May")).toHaveAttribute("aria-checked", "true")
  await toggle(page, "Wind in knots").click()
  await expect(toggle(page, "Seamark")).toHaveAttribute("aria-checked", "true")
  await button(page, "Yes, do it").click()
  await expect(became(page)).toContainText("Done.")
  expect((await titled(page, "Noor reviews the design")).text).toContain("Tidemark")
  expect(await placeOf(page, "Wind in knots")).toBe("Projects/Seamark")
  const all = (await memories(page)).map(({ title }) => title)
  expect(all).toContain("Works fully offline")
  expect(all).not.toContain("Version 3 ships before 1 May")
})

test("without anything chosen there is nothing to say yes to", async ({ page }) => {
  await open(page, "small-plan")
  await openPlan(page)
  await page.getByRole("switch").click()
  await expect(button(page, "Yes, do it")).toBeDisabled()
  await page.keyboard.press("y")
  expect((await plans(page))[0].state).toBe("waiting")
})

test("simple moves are one line that opens", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  const fold = page.getByRole("button", { name: /^4 memories to/ })
  await expect(page.locator(".inner")).toHaveCount(0)
  await fold.click()
  await expect(page.locator(".inner")).toHaveCount(4)
  await toggle(page, "Search ignores accents").click()
  await expect(toggle(page, "All moves")).toHaveAttribute("aria-checked", "true")
  await toggle(page, "All moves").click()
  await expect(toggle(page, "Opens on the last harbour")).toHaveAttribute("aria-checked", "false")
  // They still go along with their topic, until it keeps its name too.
  await expect(sum(page)).toContainText("16 moved")
  await toggle(page, "Seamark").click()
  await expect(sum(page)).not.toContainText("moved")
})

test("what only gets another name does not go anywhere", async ({ page }) => {
  await open(page, "demo")
  const changes = []
  for (const name of ["Vegetarian", "Config is TOML", "Coffee without milk"])
    changes.push({ from: [(await titled(page, name)).id], to: [{ title: `${name}, always` }] })
  await rearrange(page, { changes })
  await openPlan(page)
  await expect(page.locator(".change-top strong")).toHaveText("Rename")
  await expect(sum(page)).toHaveText("3 memories renamed")
  await expect(page.locator(".fold")).toHaveText("3 memories with another name")
  await page.locator(".fold").click()
  await expect(page.locator(".inner").first()).toContainText("Vegetarian, always")
  await expect(page.locator(".inner .from-to")).toHaveCount(0)
})

test("a refused plan changes nothing", async ({ page }) => {
  await open(page, "plan")
  const before = await memories(page)
  await openPlan(page)
  await button(page, "Refuse").click()
  await expect(became(page)).toHaveText("You refused this. Nothing was changed.")
  expect(await memories(page)).toEqual(before)
  expect((await plans(page))[0].state).toBe("refused")
})

test("a plan for later stays", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await button(page, "Later").click()
  await expect(page.locator(".compare")).toHaveCount(0)
  await openPlan(page)
  await expect(became(page)).toContainText("Nothing has changed yet.")
})

test("everything can be done with the keys", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await page.keyboard.press("y")
  await expect(became(page)).toContainText("Done.")
  await page.keyboard.press("ControlOrMeta+z")
  await expect(became(page)).toContainText("Undone.")
  await page.keyboard.press("Escape")
  await expect(page.locator(".compare")).toHaveCount(0)
  await rearrange(page, { size: "one" })
  await openPlan(page)
  await page.keyboard.press("r")
  await expect(became(page)).toContainText("You refused this.")
  await page.keyboard.press("l")
  await expect(page.locator(".compare")).toHaveCount(0)
})

test("what was changed since is left as it is, and the rest can be done", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await forget(page, "Works with no signal at all")
  const merge = page.locator(".change", { hasText: "Works fully offline" })
  await expect(merge).toContainText("Changed since. It stays as it is.")
  await expect(merge).toHaveAttribute("data-off")
  await expect(sum(page)).toContainText("2 merged")
  await button(page, "Yes, do it").click()
  await expect(became(page)).toContainText("Done.")
  await expect(merge).toHaveCount(0)
  expect((await memories(page)).map(({ title }) => title)).toContain("Works fully offline")
})

test("a plan can be too old", async ({ page }) => {
  await open(page, "small-plan")
  await openPlan(page)
  await forget(page, "Wind in metres per second")
  await expect(became(page)).toHaveText("Your memory has changed since, so this cannot be done any more.")
  await expect(button(page, "Yes, do it")).toHaveCount(0)
})

test("a yes that comes too late does nothing, and shows what is asked now", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  const before = await memories(page)
  // The window has not heard of the newer one yet when the person presses.
  await page.route("**/api/changes*", (route) => route.abort())
  await page.evaluate(() => {
    const send = window.fetch
    window.fetch = async (path, asked) => {
      if (asked?.method !== "POST" || !String(path).startsWith("/api/plans/")) return send(path, asked)
      const headers = asked.headers
      const body = JSON.stringify({ name: "rearrange", arguments: { size: "one" } })
      await send("/api/tool", { method: "POST", headers, body })
      return send(path, asked)
    }
  })
  await button(page, "Yes, do it").click()
  await expect(title(page)).toHaveText("The wind is in knots from now on")
  await expect(became(page)).toContainText(
    "Claude has a newer plan, and this is it. Nothing has changed yet.",
  )
  expect(await memories(page)).toEqual(before)
})

test("after one plan comes the next", async ({ page }) => {
  await open(page, "small-plan")
  const { id } = await titled(page, "Uses pnpm in every project")
  await rearrange(page, { why: "pnpm is a rule", changes: [{ from: [id], to: [{ place: "Work" }] }] })
  await page.getByRole("button", { name: "2 plans" }).click()
  await expect(title(page)).toHaveText("pnpm is a rule")
  await expect(sum(page)).toHaveText("1 memory moved")
  await button(page, "Yes, do it").click()
  await button(page, "Next plan").click()
  await expect(title(page)).toHaveText("The wind is in knots from now on")
})

test("without the program nothing can be decided, and the plan stays", async ({ page }) => {
  await open(page, "plan")
  await openPlan(page)
  await page.route(/api\//, (route) => route.abort())
  await button(page, "Yes, do it").click()
  await expect(page.locator(".compare .failed")).toBeVisible()
  await expect(title(page)).toHaveText(RENAMED)
  await expect(became(page)).toContainText("Nothing has changed yet.")
})

test("a plan that is not there leads back", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/plan/nothing")
  await expect(page.getByRole("alert")).toContainText("This plan no longer exists")
  await button(page, "Back").click()
  await expect(page.locator(".map")).toBeVisible()
})

test("a large plan has room for all its words, and a long sentence opens", async ({ page }) => {
  await open(page, "large-plan")
  await openPlan(page)
  await expect(title(page)).toHaveAttribute("data-long")
  const more = page.getByRole("button", { name: "Show all of it" }).first()
  await more.click()
  await expect(page.getByRole("button", { name: "Show less" })).toBeVisible()
  const list = page.locator(".compare-list")
  expect(await list.evaluate((one) => one.scrollWidth - one.clientWidth)).toBe(0)
})

test("on a phone all of it is one page, and the answer is always there", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page, "plan")
  await openPlan(page)
  await page.locator(".change").last().scrollIntoViewIfNeeded()
  await expect(button(page, "Yes, do it")).toBeInViewport()
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390)
})

test("before each plan that is done the map is kept, and the person can go back", async ({ page }) => {
  await open(page, "plan")
  const before = await memories(page)
  await openPlan(page)
  await button(page, "Yes, do it").click()
  await expect(became(page)).toContainText("Done.")
  await page.goto("/#/settings/kept")
  await page.getByRole("button", { name: /^Checkpoints/ }).click()
  await page.getByRole("button", { name: new RegExp(`Before “${RENAMED}”`) }).click()
  await expect(became(page)).toContainText(`with ${before.length} memories. Nothing has changed yet.`)
  await expect(page.locator(".change", { hasText: "Wind in knots" })).toContainText("Goes")
  await expect(page.locator(".change", { hasText: "Wind in metres" })).toContainText("Comes back")
  await expect(page.getByRole("radio", { name: new RegExp(`^After ${before.length}$`) })).toBeChecked()
  await expect(page.locator(".change", { hasText: "Version 3 ships" })).toContainText("Comes back")
  await button(page, "Go back to this").click()
  await expect(page.locator(".toast")).toContainText("You went back to this checkpoint")
  const now = async () =>
    (await memories(page)).map(({ title, place }) => `${title} ${place.join("/")}`).sort()
  const was = before.map(({ title, place }) => `${title} ${place.join("/")}`).sort()
  expect(await now()).toEqual(was)
  // Going back can be taken back too.
  await page.locator(".toast").getByRole("button", { name: "Undo" }).click()
  await expect(page.locator(".toast")).toContainText("as it was before you went back")
  expect(await placeOf(page, "Wind in knots")).toBe("Projects/Seamark")
})

test("what was saved after a checkpoint stays, unless the person says something else", async ({ page }) => {
  await open(page, "demo")
  await openCheckpoint(page)
  const since = page.locator(".change", { hasText: "saved since then" })
  await since.getByRole("button", { name: "They stay. Turn off what should go." }).click()
  await since.getByRole("switch", { name: "Summaries before code" }).click()
  await button(page, "Go back to this").click()
  await expect(page.locator(".toast")).toContainText("You went back")
  const all = (await memories(page)).map(({ title }) => title)
  expect(all).not.toContain("Summaries before code")
  expect(all).toContain("Opens on the last harbour")
  expect(await placeOf(page, "One number on the watch")).toBe("Projects/Watch app")
})

test("what is said at the bottom covers no button", async ({ page }) => {
  await open(page, "demo")
  await openCheckpoint(page)
  await button(page, "Go back to this").click()
  await expect(page.locator(".toast")).toBeVisible()
  await openCheckpoint(page)
  const [toast, foot] = [page.locator(".toast"), page.locator(".compare-foot")]
  await expect(toast).toBeVisible()
  const { y, height } = (await toast.boundingBox())!
  expect(y + height).toBeLessThanOrEqual((await foot.boundingBox())!.y)
})

test("a checkpoint can be left as it is", async ({ page }) => {
  await open(page, "demo")
  const before = await memories(page)
  await openCheckpoint(page)
  await page.keyboard.press("Escape")
  await expect(title(page)).toHaveText("Checkpoints")
  await page.keyboard.press("Escape")
  await expect(title(page)).toHaveText("Settings")
  expect(await memories(page)).toEqual(before)
})

test("nothing was ever changed at once", async ({ page }) => {
  await open(page, "empty", { started: true })
  await page.goto("/#/checkpoints")
  await expect(page.locator(".page")).toContainText("There was none yet.")
})
