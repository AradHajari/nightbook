import { expect, type Page } from "@playwright/test"
import { find, names, pressOn } from "./drawn"
import { ask, memories, open, titled } from "./open"
import { openCheckpoint, openPlan } from "./screens"
import { test } from "./test"

/** The window below has one too. */
const title = (page: Page) => page.locator("h1:not(.unseen)")
const rows = (page: Page) => page.locator(".rows li")
const row = (page: Page, title: string) => rows(page).filter({ hasText: title })
const button = (page: Page, name: string) => page.getByRole("button", { name, exact: true })
const side = (page: Page, name: string) => page.getByRole("radio", { name }).check({ force: true })
const words = async (page: Page) => (await names(page)).map(({ text }) => text)
const placeOf = async (page: Page, title: string) => (await titled(page, title)).place.join("/")
/** The person, or another computer, changes something meanwhile. */
async function forget(page: Page, title: string) {
  const { id } = await titled(page, title)
  await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
}

/** Something changes between the last that the window heard and what the person presses. */
const justBefore = (page: Page, path: string, sent: [method: string, path: string, body: object]) =>
  page.evaluate(
    ([path, [method, way, body]]) => {
      const send = window.fetch
      window.fetch = async (asked, options) => {
        if (options?.method !== "POST" || !String(asked).startsWith(path)) return send(asked, options)
        window.fetch = send
        await send(way, { method, headers: options.headers, body: JSON.stringify(body) })
        return send(asked, options)
      }
    },
    [path, sent] as const,
  )
const hides = async (page: Page, title: string): Promise<["POST", string, object]> => {
  const { id } = await titled(page, title)
  return ["POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] }]
}

const RENAMED = "Tidemark is now called Seamark"
const CHANGED = "Claude changed 24 memories"

test("the page says what became of each, in the words of the card", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  await expect(title(page)).toHaveText(CHANGED)
  await expect(title(page)).toBeFocused()
  await expect(page.locator(".compare-head")).toContainText(`24 became 21, just now${RENAMED}`)
  await expect(rows(page)).toHaveText([
    "TidemarkNow called Seamark",
    /^Sails a 1978 Albin Vega/,
    "Works without a connectionOne memory instead of two",
    "Tide data from SMHI, kept six hoursOne memory instead of two",
    "Wind in knotsWas called “Wind in metres per second”",
    "Noor reviews the designChanged",
    "Version 3 ships before 1 MayRemoved",
    "Low tide is amber, never redNow under Seamark › Charts",
    "Old forecasts are grey, with their ageNow under Seamark › Charts",
    "Search ignores accentsNow under Seamark › Harbours",
    "Opens on the last harbourNow under Seamark › Harbours",
  ])
  await page.getByRole("button", { name: /^Wind in knots/ }).click()
  await expect(row(page, "Wind in knots")).toContainText(/Before.*metres per second.*Now.*uses knots/)
  await expect(page.getByRole("switch")).toHaveCount(0)
})

test("the map shows both, and only what changes moves", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  const where = async () =>
    (await names(page))
      .filter(({ text }) => ["Releases", "Watch app", "Projects"].includes(text))
      .map(({ text, x, y }) => ({ text, x, y }))
      .sort((a, b) => (a.text < b.text ? -1 : 1))
  const all = expect.arrayContaining(["Seamark", "Harbours", "Wind in knots"])
  await expect.poll(() => words(page)).toEqual(all)
  const after = await where()
  expect(after.length).toBe(3)
  await side(page, "Before")
  expect(await words(page)).toEqual(expect.arrayContaining(["Tidemark", "Wind in metres per second"]))
  expect(await words(page)).not.toContain("Harbours")
  // Only the dots are a little larger or smaller, with how much is in a topic.
  const before = await where()
  for (const [i, { text, x, y }] of before.entries())
    expect(Math.hypot(x - after[i].x, y - after[i].y), text).toBeLessThan(4)
  // Somebody who looks at one line sees only that on the map.
  await row(page, "Wind in knots").hover()
  await expect.poll(() => words(page)).not.toContain("Works fully offline")
  expect(await words(page)).toContain("Wind in metres per second")
})

test("undo takes all of it back, also with the keys", async ({ page }) => {
  await open(page, "demo")
  const before = await memories(page)
  await openPlan(page)
  expect(await placeOf(page, "Wind in knots")).toBe("Projects/Seamark")
  expect((await memories(page)).length).toBe(before.length - 3)
  await button(page, "Undo").click()
  await expect(title(page)).toHaveText("Undone")
  await expect(button(page, "Undo")).toHaveCount(0)
  expect(new Set(await memories(page))).toEqual(new Set(before))
  await openPlan(page, { size: "one" })
  await expect(title(page)).toHaveText("Claude changed a memory")
  await page.keyboard.press("ControlOrMeta+z")
  await expect(title(page)).toHaveText("Undone")
  await page.keyboard.press("Escape")
  await expect(page.locator(".compare")).toHaveCount(0)
})

test("one of several is undone alone, or with those that need it, and the line says so", async ({ page }) => {
  await open(page, "demo")
  const before = await memories(page)
  await openPlan(page)
  await row(page, "Wind in knots").getByRole("button").click()
  await expect(row(page, "Wind in knots")).not.toContainText("with it")
  await button(page, "Undo Wind in knots").click()
  await expect(row(page, "Wind in knots")).toHaveText("Wind in knotsUndone")
  await expect(title(page)).toHaveText(CHANGED)
  expect((await memories(page)).map(({ title }) => title)).toContain("Wind in metres per second")
  await expect.poll(() => words(page)).not.toContain("Wind in knots")
  // Nobody looks at that one any more, so all the others are marked again.
  await expect.poll(() => words(page)).toContain("Works without a connection")
  await row(page, "TidemarkNow").getByRole("button").click()
  await expect(row(page, "TidemarkNow")).toContainText("Undoes 7 more with it")
  await button(page, "Undo Tidemark").click()
  // One is not in this topic. Nothing else is left, so the button for all is enough.
  await expect(rows(page).filter({ hasNotText: "Undone" })).toHaveText([/^Noor reviews/])
  await expect(page.locator(".row-undo")).toHaveCount(0)
  await button(page, "Undo").click()
  await expect(title(page)).toHaveText("Undone")
  expect(new Set(await memories(page))).toEqual(new Set(before))
})

test("undo leaves what was changed since, and the map shows what there is then", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  await forget(page, "Wind in knots")
  const foot = page.locator(".compare-foot")
  await expect(foot).toContainText("Some of it was changed since, and that stays.")
  await button(page, "Undo").click()
  await expect(title(page)).toHaveText("Undone")
  // There is one map, and it is that of now.
  await expect(page.getByRole("radio")).toHaveCount(0)
  await expect.poll(() => words(page)).toContain("Tidemark")
  expect(await words(page)).not.toContain("Seamark")
  expect(await words(page)).not.toContain("Harbours")
  const all = (await memories(page)).map(({ title }) => title)
  expect(all).toContain("Works fully offline")
  expect(all).not.toContain("Wind in metres per second")
})

test("what was changed since says so in its row, before the undo and after it", async ({ page }) => {
  await open(page, "demo")
  const ids = await Promise.all(
    ["Vegetarian", "Coffee without milk"].map(async (title) => (await titled(page, title)).id),
  )
  await openPlan(page, { changes: ids.map((id) => ({ from: [id], to: [{ place: "Me/Food" }] })) })
  await forget(page, "Vegetarian")
  const foot = page.locator(".compare-foot")
  await expect(rows(page)).toHaveText([
    "VegetarianChanged since, stays",
    "Coffee without milkNow under Me › Food",
  ])
  await expect(foot).toContainText("Some of it was changed since, and that stays.")
  await button(page, "Undo").click()
  await expect(rows(page)).toHaveText(["VegetarianChanged since, stays", "Coffee without milkUndone"])
  await expect(foot).toHaveText("What was changed since stays.")
})

test("an undo of what is something else by now asks again", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  await justBefore(page, "/api/plans/", await hides(page, "Wind in knots"))
  await button(page, "Undo").click()
  await expect(page.locator(".compare-foot")).toContainText("Something in it changed since you read it")
  await expect(title(page)).toHaveText(CHANGED)
  await button(page, "Undo").click()
  await expect(title(page)).toHaveText("Undone")
})

test("where everything was changed since there is nothing to undo", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page, { size: "one" })
  await forget(page, "Wind in knots")
  await expect(page.locator(".compare-foot")).toHaveText("It was changed since, and that stays.")
})

test("what is pressed on the map is shown in the list", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  await expect(row(page, "Wind in knots").getByRole("button")).toHaveAttribute("aria-expanded", "false")
  await expect.poll(() => words(page)).toContain("Wind in knots")
  await pressOn(page, "Wind in knots")
  await expect(row(page, "Wind in knots").locator(".row-head")).toHaveAttribute("aria-expanded", "true")
  await expect(row(page, "Wind in knots")).toBeInViewport()
})

test("nothing flashes for who wants less motion", async ({ page }) => {
  await page.emulateMedia({ reducedMotion: "reduce" })
  await open(page, "demo")
  await openPlan(page)
  await expect.poll(() => words(page)).toContain("Wind in knots")
  await pressOn(page, "Wind in knots")
  await expect(row(page, "Wind in knots").locator(".row-head")).toHaveAttribute("aria-expanded", "true")
  const moving = () => document.getAnimations().filter(({ effect }) => effect!.getTiming().duration === 1200)
  expect(await page.evaluate(`(${moving})().length`)).toBe(0)
})

test("the arrow keys find what changes on the map", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page, { size: "one" })
  await find(page, "Wind in knots")
  await page.locator(".compare .map").focus()
  const said = page.locator(".compare-map").getByRole("status")
  const heard = new Set<string | null>()
  for (const way of ["Right", "Right", "Up", "Up", "Right", "Down", "Left", "Down", "Right", "Up"]) {
    await page.keyboard.press(`Arrow${way}`)
    heard.add(await said.textContent())
  }
  expect([...heard].filter((words) => words?.startsWith("Wind in knots."))).toHaveLength(1)
})

test("an approved memory that goes with another one has a row too", async ({ page }) => {
  await open(page, "odd")
  const wanted = (await memories(page)).find(({ text }) => text.startsWith("Tags a build first"))!
  const before = (await memories(page)).length
  await openPlan(page, { changes: [{ from: [wanted.id], to: [] }] })
  await expect(title(page)).toHaveText("Claude removed 2 memories")
  await expect(rows(page)).toHaveCount(2)
  await expect(rows(page).last()).toContainText("Removed")
  expect((await memories(page)).length).toBe(before - 2)
})

test("without the program nothing can be undone, and the page stays", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  await page.route(/api\//, (route) => route.abort())
  await button(page, "Undo").click()
  await expect(page.locator(".compare .failed")).toBeVisible()
  await expect(title(page)).toHaveText(CHANGED)
})

test("a change that is not there leads back", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/plan/nothing")
  await expect(page.getByRole("alert")).toContainText("This plan no longer exists")
  await button(page, "Back").click()
  await expect(page.locator(".map")).toBeVisible()
})

test("many changes have room for all their words", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page, { size: "many" })
  const list = page.locator(".compare-list")
  expect(await list.evaluate((one) => one.scrollWidth - one.clientWidth)).toBe(0)
})

test("a row that opens shows that it does", async ({ page }) => {
  await open(page, "demo")
  const { id } = await titled(page, "Coffee without milk")
  const to = [
    { title: "Coffee is black", text: "Drinks coffee black.", place: "Me/Food" },
    { title: "No milk at home", text: "Never buys milk.", place: "Taste/Cooking" },
  ]
  await openPlan(page, { changes: [{ from: [id], to }] })
  await expect(row(page, "Coffee").locator("button .icon")).toBeVisible()
  await row(page, "Coffee").locator(".row-head").click()
  await expect(row(page, "Coffee")).toHaveText(
    /NowCoffee is blackMe › FoodDrinks coffee black\.No milk at homeNever buys milk\.$/,
  )
})

test("on a phone all of it is one page, and Undo is always there", async ({ page }) => {
  await page.setViewportSize({ width: 390, height: 844 })
  await open(page, "demo")
  await openPlan(page)
  await rows(page).last().scrollIntoViewIfNeeded()
  await expect(button(page, "Undo")).toBeInViewport()
  expect(await page.evaluate(() => document.documentElement.scrollWidth)).toBe(390)
})

test("the map before a change is kept, also after an undo, and the person can go back", async ({ page }) => {
  await open(page, "demo")
  const before = await memories(page)
  await openPlan(page)
  await page.goto("/#/settings/kept")
  await page.getByRole("button", { name: /^Checkpoints/ }).click()
  await page.getByRole("button", { name: new RegExp(`Before “${RENAMED}”`) }).click()
  const lead = page.locator(".compare-head")
  await expect(lead).toContainText(`with ${before.length} memories. Nothing has changed yet.`)
  await expect(row(page, "Wind in knots")).toContainText("Goes")
  await expect(row(page, "Wind in metres")).toContainText("Comes back")
  await expect(page.getByRole("radio", { name: "After" })).toBeChecked()
  await expect(row(page, "Version 3 ships")).toContainText("Comes back")
  await expect(row(page, "Search ignores accents")).toContainText(/Back under/)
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

test("a row of a checkpoint says now and after, as the map beside it", async ({ page }) => {
  await open(page, "demo")
  const ids = await Promise.all(["Vegetarian", "Coffee without milk"].map((one) => titled(page, one)))
  const changes = ids.map(({ id }, i) => ({ from: [id], to: [{ title: `Food ${i}`, place: "Me/Food" }] }))
  await openPlan(page, { why: "Food in one place", changes })
  await page.goto("/#/checkpoints")
  await page.getByRole("button", { name: /Food in one place/ }).click()
  await page.getByRole("button", { name: /^Vegetarian/ }).click()
  await expect(row(page, "Vegetarian").locator("small")).toHaveText(["Now", "After"])
  await expect(row(page, "Vegetarian")).toContainText(/Now\s*Food 0.*After/)
  await expect(page.getByRole("radio")).toHaveCount(2)
})

test("what the person corrected since a checkpoint stays, each in a row of its own", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  for (const title of ["Vegetarian", "Coffee without milk"]) {
    const { id, changed } = await titled(page, title)
    await ask(page, "PUT", `/api/notes/${id}`, { text: `${title}, always.`, changed })
  }
  await page.goto("/#/checkpoints")
  await page.getByRole("button", { name: new RegExp(`Before “${RENAMED}”`) }).click()
  const stays = page.locator(".change", { hasText: "corrected by you" }).locator(".row-head")
  await expect(stays).toHaveCount(2)
  const keys = await stays.evaluateAll((all) => all.map((one) => (one as HTMLElement).dataset.n))
  expect(new Set(keys).size).toBe(2)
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

test("a checkpoint after which only more was saved has nothing to go back to", async ({ page }) => {
  await open(page, "demo")
  await openPlan(page)
  await button(page, "Undo").click()
  await expect(title(page)).toHaveText("Undone")
  await ask(page, "POST", "/api/notes", { text: "The dog is called Pixel.", title: "The dog", place: ["Me"] })
  await page.goto("/#/checkpoints")
  await page.getByRole("button", { name: new RegExp(`Before “${RENAMED}”`) }).click()
  await expect(page.locator(".compare-head")).toContainText("with")
  await expect(button(page, "Go back to this")).toHaveCount(0)
  await expect(page.getByRole("radio")).toHaveCount(0)
  await expect(page.locator(".compare-head")).not.toContainText("Nothing has changed yet.")
  // Unless the person wants to be without it.
  await page.getByRole("switch", { name: "The dog" }).click()
  await expect(page.getByRole("radio", { name: "After" })).toBeChecked()
  await button(page, "Go back to this").click()
  await expect(page.locator(".toast")).toContainText("You went back")
  expect((await memories(page)).map(({ title }) => title)).not.toContain("The dog")
})

test("going back to what is something else by now asks again", async ({ page }) => {
  await open(page, "demo")
  await openCheckpoint(page)
  await justBefore(page, "/api/checkpoints/", await hides(page, "Opens on the last harbour"))
  const before = (await memories(page)).length
  await button(page, "Go back to this").click()
  await expect(page.locator(".compare-foot")).toContainText("Something in it changed since you read it")
  expect((await memories(page)).length).toBe(before - 1)
  await button(page, "Go back to this").click()
  await expect(page.locator(".toast")).toContainText("You went back")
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

test("one change and its undo keep no map: there is none until several change at once", async ({ page }) => {
  await open(page, "empty", { started: true })
  await ask(page, "POST", "/api/notes", { text: "The dog is called Pixel.", title: "The dog", place: ["Me"] })
  const { id } = await titled(page, "The dog")
  await openPlan(page, { changes: [{ from: [id], to: [{ place: "Me/Home" }] }] })
  await button(page, "Undo").click()
  await expect(title(page)).toHaveText("Undone")
  await page.goto("/#/checkpoints")
  await expect(page.locator(".page")).toContainText("There was none yet.")
})
