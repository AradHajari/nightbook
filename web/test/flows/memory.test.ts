import { expect, type Page } from "@playwright/test"
import type { Note } from "../../src/api/types"
import { find, names, pressOn } from "./drawn"
import { ask, field, memories, mustKnow, open, openMemory, openTopic, panel, titled } from "./open"
import { test } from "./test"

const needsYou = (note: Note) => !(note.confirmed || note.accepted) || note.conflictsWith.length > 0
const waiting = async (page: Page) => (await memories(page)).filter(needsYou).length
const undo = (page: Page) => page.getByRole("button", { name: "Undo" }).click()

/** Counts what the window asks the program to change. */
function changes(page: Page, path: RegExp) {
  const asked: unknown[] = []
  page.on("request", (request) => {
    if (request.method() !== "GET" && path.test(request.url())) asked.push(request.postDataJSON())
  })
  return asked
}

test("a memory says its place, its sentence, where it is from and how often it is used", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Uses pnpm in every project")
  await expect(panel(page).locator(".way")).toHaveText("How I work › Tools")
  await expect(panel(page)).toContainText(/saved this (on \d+ \w+|today|yesterday)/)
  await expect(panel(page)).toContainText(/Used \d+ times, last/)
  // Nothing is asked about one that is settled, and nothing of a chat is shown but the quoted words.
  await expect(panel(page)).not.toContainText("Is this right?")
  await expect(panel(page)).not.toContainText(/chat|conversation|session/i)
})

test("it is edited, saved once, and taken back", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Uses pnpm in every project")
  await page.keyboard.press("e")
  const title = panel(page).getByRole("textbox", { name: "Title" })
  const sentence = panel(page).getByRole("textbox", { name: "Sentence" })
  await expect(title).toBeFocused()
  await sentence.fill("")
  await expect(panel(page).getByRole("button", { name: "Save" })).toBeDisabled()
  await title.fill("Uses pnpm 11 everywhere")
  await sentence.fill("Uses pnpm 11 in every project, and never npm.")
  // What was written is still there after a look at something else.
  await panel(page).getByRole("button", { name: "Close" }).click()
  await page.goBack()
  await expect(sentence).toHaveValue("Uses pnpm 11 in every project, and never npm.")

  const saved = changes(page, /\/api\/notes\//)
  const { changed } = await titled(page, "Uses pnpm in every project")
  await sentence.evaluate((element) => {
    for (let i = 0; i < 2; i++) {
      element.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }))
    }
  })
  await expect(panel(page).getByRole("heading", { name: "Uses pnpm 11 everywhere" })).toBeVisible()
  await expect(panel(page).getByText(/^Replaced/)).toBeVisible()
  expect(saved).toEqual([
    { title: "Uses pnpm 11 everywhere", text: "Uses pnpm 11 in every project, and never npm.", changed },
  ])
  await undo(page)
  await expect(panel(page).getByRole("heading", { name: "Uses pnpm in every project" })).toBeVisible()
  await expect.poll(async () => (await memories(page)).some(({ title }) => title.includes("11"))).toBe(false)
})

test("an edit that is left out can be brought back", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Uses pnpm in every project")
  await panel(page).getByRole("button", { name: "Edit" }).click()
  await panel(page).getByRole("textbox", { name: "Title" }).fill("Something else")
  await page.keyboard.press("Escape")
  await expect(page.getByText("Your changes were left out")).toBeVisible()
  await undo(page)
  await expect(panel(page).getByRole("textbox", { name: "Title" })).toHaveValue("Something else")
})

test("nothing moves away from under the hand while there is something to choose from", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Uses pnpm in every project")
  await panel(page).getByRole("button", { name: "Edit" }).click()
  const cancel = panel(page).getByRole("button", { name: "Cancel" })
  // The panel comes in from the side.
  await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0)
  const before = await cancel.boundingBox()
  for (const name of ["Place", "Also about"]) {
    await panel(page).getByRole("combobox", { name }).click()
    await expect(panel(page).getByRole("listbox", { name })).toBeVisible()
    expect(await cancel.boundingBox()).toEqual(before)
    await page.keyboard.press("Escape")
    await expect(panel(page).getByRole("listbox", { name })).toBeHidden()
  }
  await cancel.click()
  await expect(panel(page).getByRole("button", { name: "Edit" })).toBeVisible()
})

for (const [width, height, side] of [
  [1100, 700, "below"],
  [390, 640, "above"],
] as const) {
  test(`at ${width} by ${height} the places open ${side} the field, and all of them can be reached`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height })
    await open(page, "demo")
    await page.getByRole("button", { name: "Write a memory" }).click()
    const place = panel(page).getByRole("combobox", { name: "Place" })
    await place.click()
    const list = panel(page).getByRole("listbox", { name: "Place" })
    await expect(list).toBeVisible()
    await expect.poll(() => list.evaluate(() => document.getAnimations().length)).toBe(0)
    const [field, box, top] = await Promise.all(
      [place, list, panel(page).locator(".panel-top")].map(async (one) => (await one.boundingBox())!),
    )
    if (side === "below") expect(box.y).toBeGreaterThan(field.y + field.height)
    else expect(box.y + box.height).toBeLessThan(field.y)
    expect(box.y).toBeGreaterThan(top.y + top.height)
    expect(box.y + box.height).toBeLessThan(height)
    await list.getByRole("option").last().click()
    await expect(place).not.toHaveValue("")
  })
}

test("without a title it is called by its sentence again", async ({ page }) => {
  await open(page, "demo")
  const { id, title } = await titled(page, "Secrets live in 1Password")
  await openMemory(page, title)
  await page.keyboard.press("e")
  await panel(page).getByRole("textbox", { name: "Title" }).fill("")
  await panel(page).getByRole("button", { name: "Save" }).click()
  const now = async () => (await memories(page)).find((note) => note.id === id)!
  await expect.poll(async () => (await now()).title).not.toBe(title)
  await expect(panel(page).getByRole("heading", { name: (await now()).title })).toBeVisible()
  await undo(page)
  await expect.poll(async () => (await now()).title).toBe(title)
})

test("an edit is not taken back once somebody has changed the memory again", async ({ page }) => {
  await open(page, "demo")
  const { id, title } = await titled(page, "Secrets live in 1Password")
  await openMemory(page, title)
  await page.keyboard.press("e")
  await panel(page).getByRole("textbox", { name: "Title" }).fill("Keeps secrets in 1Password")
  await panel(page).getByRole("button", { name: "Save" }).click()
  await expect(page.getByText("Saved", { exact: true })).toBeVisible()
  await ask(page, "POST", "/api/places", { agent: "vixi-memory", notes: [{ id, place: ["Work"] }] })
  await undo(page)
  await expect(page.getByText("1 memory changed since then, and stayed")).toBeVisible()
  await expect(panel(page).getByRole("heading", { name: "Keeps secrets in 1Password" })).toBeVisible()
  await expect(panel(page).locator(".way")).toHaveText("Work")
})

for (const other of ["title", "text"] as const) {
  test(`an edit keeps what was typed if somebody else changed the ${other} meanwhile`, async ({ page }) => {
    await open(page, "demo")
    const { id, title } = await titled(page, "Uses pnpm in every project")
    await openMemory(page, title)
    await page.keyboard.press("e")
    const field = (name: string) => panel(page).getByRole("textbox", { name })
    await field("Title").fill("Uses pnpm 11 everywhere")
    const theirs = {
      title: { title: "Uses pnpm and mise", place: ["Work"] },
      text: { text: "Uses bun in every project.", place: ["Work"] },
    }[other]
    await ask(page, "PUT", `/api/notes/${id}`, theirs)
    const saved = changes(page, /\/api\/notes\//)
    await panel(page).getByRole("button", { name: "Save" }).click()
    const said = panel(page).getByRole("alert")
    await expect(said).toContainText("This memory was changed meanwhile.")
    await expect(said).toContainText(other === "title" ? "Uses pnpm and mise" : "Uses bun in every project.")
    await expect(said).toContainText("Work")
    await expect(field("Title")).toHaveValue("Uses pnpm 11 everywhere")
    await expect(panel(page).getByRole("combobox", { name: "Place" })).toHaveValue("Work")
    await panel(page).getByRole("button", { name: "Save" }).click()
    await expect(panel(page).getByRole("heading", { name: "Uses pnpm 11 everywhere" })).toBeVisible()
    await expect(panel(page).locator(".way")).toHaveText("Work")
    expect(saved.map((sent) => Object.keys(sent as object).sort())).toEqual([
      ["changed", "title"],
      ["changed", "title"],
    ])
  })
}

test("it is also about topics that are there, and about nothing else", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Uses pnpm in every project")
  await page.keyboard.press("e")
  const about = panel(page).getByRole("combobox", { name: "Also about" })
  await about.fill("deployment")
  await expect(page.getByRole("option")).toHaveCount(0)
  await about.fill("kett")
  await expect(page.getByRole("option")).toHaveText(["Kettle"])
  await page.keyboard.press("Enter")
  await panel(page).getByRole("button", { name: "Save" }).click()
  await expect(panel(page).getByRole("button", { name: "Kettle" })).toBeVisible()
})

test("the person writes one in an open topic, and one without a place", async ({ page }) => {
  await open(page, "demo")
  await openTopic(page, "How I work", "Git")
  await panel(page).getByRole("button", { name: "Add" }).click()
  const sentence = panel(page).getByRole("textbox", { name: "Sentence" })
  const place = panel(page).getByRole("combobox", { name: "Place" })
  await expect(sentence).toBeFocused()
  await expect(place).toHaveValue("How I work › Git")
  await expect(panel(page).getByRole("button", { name: "Save" })).toBeDisabled()
  await page.keyboard.type("Signs every commit.")
  await panel(page).getByRole("button", { name: "Save" }).click()
  await expect(panel(page).getByRole("heading", { name: "Signs every commit" })).toBeVisible()
  await expect(panel(page)).toContainText("You wrote this today")
  expect(await titled(page, "Signs every commit")).toMatchObject({
    place: ["How I work", "Git"],
    confirmed: true,
  })
  await undo(page)
  await expect.poll(async () => (await memories(page)).some(({ title }) => /^Signs/.test(title))).toBe(false)
  await expect(panel(page).getByRole("heading", { name: "Git" })).toBeVisible()

  await panel(page).getByRole("button", { name: "Close" }).click()
  await page.getByRole("button", { name: "Write a memory" }).click()
  await expect(place).toHaveValue("")
  await page.keyboard.type("Sneezes in spring.")
  await panel(page).getByRole("button", { name: "Save" }).click()
  await expect.poll(async () => (await titled(page, "Sneezes in spring")).place).toEqual(["Unsorted"])
})

test("a topic that is pressed while one writes is its place, and what was written is not lost", async ({
  page,
}) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Write a memory" }).click()
  await page.keyboard.type("Tea after lunch.")
  await pressOn(page, "Cooking")
  const place = panel(page).getByRole("combobox", { name: "Place" })
  await expect(place).toHaveValue("Taste › Cooking")
  await panel(page).getByRole("button", { name: "Close" }).click()
  await expect(page.getByText("Not saved")).toBeVisible()
  await undo(page)
  await expect(panel(page).getByRole("textbox", { name: "Sentence" })).toHaveValue("Tea after lunch.")
  await expect(place).toHaveValue("Taste › Cooking")
})

test("one that nobody approved can be moved and taken back, and is not approved by that", async ({
  page,
}) => {
  await open(page, "demo")
  const one = (await memories(page)).find(
    (note) => needsYou(note) && !note.conflictsWith.length && note.place[0] !== "Me",
  )!
  await openMemory(page, one.title)
  await expect(panel(page)).toContainText("Is this right?")
  await page.keyboard.press("m")
  await pressOn(page, "Home")
  const now = async () => (await memories(page)).find(({ id }) => id === one.id)!
  await expect.poll(async () => (await now()).place).toEqual(["Me", "Home"])
  expect((await now()).confirmed).toBe(false)
  await undo(page)
  await expect.poll(async () => (await now()).place).toEqual(one.place)
  expect((await now()).confirmed).toBe(false)
})

test("it is moved by pressing a topic on the map", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Coffee without milk")
  await panel(page).getByRole("button", { name: "Move" }).click()
  await expect(panel(page).getByRole("combobox", { name: "Move to" })).toBeFocused()
  await pressOn(page, "Home")
  await expect(page.getByText("Moved to Me › Home")).toBeVisible()
  await expect(panel(page).locator(".way")).toHaveText("Me › Home")
  await expect.poll(async () => (await titled(page, "Coffee without milk")).place).toEqual(["Me", "Home"])
  await undo(page)
  await expect(panel(page).locator(".way")).toHaveText("Taste › Cooking")
  await expect
    .poll(async () => (await titled(page, "Coffee without milk")).place)
    .toEqual(["Taste", "Cooking"])
})

test("or by writing a place, also one that does not exist yet", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Coffee without milk")
  await page.keyboard.press("m")
  await page.keyboard.type("Drinks")
  await expect(page.getByRole("option")).toHaveText([/Taste › DrinksNew/, /DrinksNew/])
  await page.keyboard.press("Enter")
  await expect(panel(page).locator(".way")).toHaveText("Taste › Drinks")
  // Nothing is left of the way there.
  await page.keyboard.press("m")
  await page.keyboard.press("Escape")
  await expect(panel(page).getByRole("heading", { name: "Coffee without milk" })).toBeVisible()
})

test("it is forgotten and comes back", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Coffee without milk")
  await page.keyboard.press("f")
  await expect(panel(page).getByRole("heading", { name: "Cooking" })).toBeVisible()
  await expect
    .poll(async () => (await memories(page)).some(({ title }) => title === "Coffee without milk"))
    .toBe(false)
  await page.keyboard.press("ControlOrMeta+z")
  await expect
    .poll(async () => (await memories(page)).some(({ title }) => title === "Coffee without milk"))
    .toBe(true)
})

test("a topic goes with the last memory in it, and the map shows where it grew", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Reads sea stories")
  await page.keyboard.press("f")
  await expect(panel(page).getByRole("heading", { name: "Taste" })).toBeVisible()
  const onMap = async () => (await names(page)).map(({ text }) => text)
  await expect.poll(onMap).not.toContain("Books")
  await undo(page)
  await expect.poll(onMap).toContain("Books")
  await expect(panel(page).getByRole("heading", { name: "Taste" })).toBeVisible()
})

test("where two disagree, one stays and the other goes, and that is taken back as a whole", async ({
  page,
}) => {
  await open(page, "demo")
  const before = await memories(page)
  const one = before.find(({ conflictsWith }) => conflictsWith.length)!
  const other = before.find(({ id }) => id === one.conflictsWith[0])!
  const marks = changes(page, /\/api\/marks/)
  await openMemory(page, one.title)
  await expect(panel(page).getByRole("heading", { name: "Which one is right?" })).toBeVisible()
  await expect(panel(page)).toContainText(one.title)
  await expect(panel(page)).toContainText(other.title)
  // No key decides it.
  for (const key of ["y", "f", "e"]) await page.keyboard.press(key)
  expect(marks).toEqual([])
  await panel(page)
    .getByRole("button", { name: `This one: ${other.title}` })
    .click()
  await expect(panel(page).getByRole("heading", { name: other.title })).toBeVisible()
  await expect.poll(async () => (await memories(page)).some(({ id }) => id === one.id)).toBe(false)
  await undo(page)
  await expect(panel(page).getByRole("heading", { name: "Which one is right?" })).toBeVisible()
  await expect.poll(() => memories(page)).toEqual(before)
})

test("neither of two that disagree is right, and both come back together", async ({ page }) => {
  await open(page, "demo")
  const before = await memories(page)
  const one = before.find(({ conflictsWith }) => conflictsWith.length)!
  const marks = changes(page, /\/api\/marks/)
  await openMemory(page, one.title)
  await panel(page).getByRole("button", { name: "Neither" }).click()
  await expect(page.getByText("2 memories forgotten")).toBeVisible()
  await expect.poll(async () => (await memories(page)).length).toBe(before.length - 2)
  expect(marks).toHaveLength(1)
  await undo(page)
  await expect.poll(() => memories(page)).toEqual(before)
})

test("what was forgotten before stays so when neither of two is taken back", async ({ page }) => {
  await open(page, "demo")
  const old = await titled(page, "Coffee without milk")
  const next = { place: ["Taste"], replaces: [old.id] }
  await ask(page, "POST", "/api/pretend", { text: "Coffee with oat milk.", ...next })
  await ask(page, "POST", "/api/pretend", { text: "Coffee with cream.", ...next })
  await ask(page, "POST", "/api/marks", { marks: [{ id: old.id, field: "hidden", on: true }] })
  const before = await memories(page)
  await openMemory(page, "Coffee with cream")
  await panel(page).getByRole("button", { name: "Neither" }).click()
  await expect.poll(async () => (await memories(page)).length).toBe(before.length - 2)
  await undo(page)
  await expect.poll(() => memories(page)).toEqual(before)
  const { note } = await ask(page, "GET", `/api/notes/${old.id}`)
  expect(note.hidden).toBe(true)
})

test("those to check come one after the other, and each answer leads to the next", async ({ page }) => {
  await open(page, "demo")
  // Two that disagree are one question.
  const all = (await waiting(page)) - 1
  await page.getByRole("button", { name: `${all} to check` }).click()
  await expect(panel(page)).toContainText(`1 of ${all}`)
  const titles: string[] = []
  for (let i = 1; i <= all; i++) {
    await expect(panel(page)).toContainText(`${i} of ${all}`)
    const heading = panel(page).getByRole("heading").first()
    titles.push((await heading.textContent())!)
    const isDisputed = titles.at(-1) === "Which one is right?"
    if (isDisputed)
      await panel(page)
        .getByRole("button", { name: /^This one/ })
        .first()
        .click()
    else await page.keyboard.press(i % 2 ? "y" : "l")
  }
  await expect(panel(page)).toHaveCount(0)
  expect(new Set(titles).size).toBe(all)
  expect(await waiting(page)).toBeLessThan(all)
  await expect(page.getByRole("button", { name: /^\d+ to check$/ })).toBeVisible()
})

test("an answer that is taken back is asked again, also the last one", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: /to check$/ }).click()
  const heading = panel(page).getByRole("heading").first()
  const first = (await heading.textContent())!
  await page.keyboard.press("y")
  await expect(panel(page)).toContainText("2 of 5")
  await undo(page)
  await expect(heading).toHaveText(first)
  await expect(panel(page)).toContainText("1 of 5")
  for (let i = 1; i < 5; i++) {
    await panel(page).getByRole("button", { name: "Later" }).click()
    await expect(panel(page)).toContainText(`${i + 1} of 5`)
  }
  const last = (await heading.textContent())!
  await panel(page)
    .getByRole("button", { name: /^(Yes|Neither)$/ })
    .click()
  await expect(panel(page)).toHaveCount(0)
  await undo(page)
  await expect(heading).toHaveText(last)
  await expect(panel(page)).toContainText("5 of 5")
})

test("neither of two is taken back at once, and both are asked again", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: /to check$/ }).click()
  const heading = panel(page).getByRole("heading").first()
  for (let i = 0; i < 5 && (await heading.textContent()) !== "Which one is right?"; i++)
    await panel(page).getByRole("button", { name: "Later" }).click()
  const said = (await panel(page).locator(".nth").textContent())!
  /** All that the panel says on the way back. */
  await page.evaluate(() => {
    const seen: string[] = []
    Object.assign(window, { seen })
    new MutationObserver(() => seen.push(document.querySelector(".panel")?.textContent ?? "")).observe(
      document.querySelector(".frame")!,
      { subtree: true, childList: true, characterData: true },
    )
  })
  await panel(page).getByRole("button", { name: "Neither" }).click()
  await undo(page)
  await expect(heading).toHaveText("Which one is right?")
  await expect(panel(page).locator(".nth")).toHaveText(said)
  await page.waitForTimeout(1500)
  await expect(heading).toHaveText("Which one is right?")
  expect(await page.evaluate(() => (window as unknown as { seen: string[] }).seen.join())).not.toMatch(
    /You forgot this|not there any more/,
  )
})

test("all of a topic are right with one press, in one request, and that is taken back", async ({ page }) => {
  await open(page, "brought", { started: true })
  const before = await waiting(page)
  await page.getByRole("button", { name: /to check$/ }).click()
  const marks = changes(page, /\/api\/marks/)
  await panel(page)
    .getByRole("button", { name: /^All \d+ in .* are right$/ })
    .click()
  await expect(page.getByText(/^\d+ memories marked as right/)).toBeVisible()
  await expect.poll(() => waiting(page)).toBeLessThan(before - 1)
  expect(marks).toHaveLength(1)
  await undo(page)
  await expect.poll(() => waiting(page)).toBe(before)
})

test("who is faster than the program waits their turn", async ({ page }) => {
  await open(page, "demo")
  let underWay = 0
  await page.route("**/api/marks", async (route) => {
    expect(++underWay).toBe(1)
    await new Promise((done) => setTimeout(done, 150))
    const answer = await route.fetch()
    underWay--
    await route.fulfill({ response: answer })
  })
  const marks = changes(page, /\/api\/marks/)
  await page.getByRole("button", { name: /to check$/ }).click()
  await expect(panel(page)).toContainText("Is this right?")
  await page.keyboard.press("y")
  await page.keyboard.press("y")
  await expect.poll(() => marks.length).toBe(2)
  await expect(page.locator(".toast")).toBeVisible()
})

test("what could not be done is shown as it was", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Coffee without milk")
  await page.route("**/api/marks", (route) =>
    route.fulfill({ status: 500, json: { error: "The disk is full.", help: "Make some room." } }),
  )
  await page.keyboard.press("f")
  await expect(page.getByRole("alert")).toContainText("The disk is full.")
  await find(page, "Coffee without milk")
})

test("a topic gets another name, with all that is in it", async ({ page }) => {
  await open(page, "demo")
  await openTopic(page, "Projects", "Tidemark")
  await panel(page).getByRole("button", { name: "Rename" }).click()
  await page.keyboard.type("Tides")
  await page.keyboard.press("Enter")
  await expect(panel(page).getByRole("heading", { name: "Tides" })).toBeVisible()
  await expect(page.getByText(/^Tidemark is now Tides, with \d+ memories/)).toBeVisible()
  expect((await memories(page)).filter(({ place }) => place[1] === "Tidemark")).toEqual([])
  await undo(page)
  await expect
    .poll(async () => (await memories(page)).filter(({ place }) => place[1] === "Tides"))
    .toEqual([])
})

test("a section that every agent knows keeps its name", async ({ page }) => {
  await open(page, "demo")
  await openTopic(page, "Projects")
  await expect(panel(page).getByRole("button", { name: "Add" })).toBeVisible()
  await expect(panel(page).getByRole("button", { name: "Rename" })).toHaveCount(0)
})

test("what every answer brings says so, and keeps its name and place", async ({ page }) => {
  await open(page, "demo")
  await mustKnow(page, 12)
  const isKept = async () => {
    await expect(panel(page)).toContainText(
      "Your AI apps get these with every answer. What an AI wrote comes only after you approve it, or in your own words. Only 12 come: the approved ones first, then the newest.",
    )
    await expect(panel(page).getByRole("button", { name: "Add" })).toBeVisible()
    for (const name of ["Rename", "Move"])
      await expect(panel(page).getByRole("button", { name })).toHaveCount(0)
  }
  await isKept()
  await openMemory(page, "Coffee without milk")
  await panel(page).getByRole("button", { name: "Move" }).click()
  await page.keyboard.type("must know")
  await expect(page.getByRole("option")).toHaveText(["Me › Must know"])
  await page.keyboard.press("ArrowDown")
  await page.keyboard.press("Enter")
  await expect
    .poll(async () => (await titled(page, "Coffee without milk")).place)
    .toEqual(["Me", "Must know"])
  // What is in a topic in it comes too.
  await panel(page).getByRole("button", { name: "Move" }).click()
  await page.keyboard.type("must know / Health")
  await page.keyboard.press("ArrowDown")
  await page.keyboard.press("Enter")
  await expect
    .poll(async () => (await titled(page, "Coffee without milk")).place)
    .toEqual(["Me", "Must know", "Health"])
  await openTopic(page, "Me", "Must know", "Health")
  await expect(panel(page).getByRole("heading", { name: "Health" })).toBeVisible()
  await isKept()
})

test("two topics become one, and are two again", async ({ page }) => {
  await open(page, "demo")
  const before = await memories(page)
  await openTopic(page, "How I work", "Git")
  await panel(page).getByRole("button", { name: "Rename" }).click()
  await page.keyboard.type("writing")
  await expect(panel(page)).toContainText("There is one with this name already. The two become one.")
  await panel(page).getByRole("button", { name: "Make them one" }).click()
  await expect(panel(page).getByRole("heading", { name: "Writing" })).toBeVisible()
  await undo(page)
  await expect
    .poll(async () => (await memories(page)).map(({ id, place }) => [id, place.join("/")]).sort())
    .toEqual(before.map(({ id, place }) => [id, place.join("/")]).sort())
})

test("a topic is moved on the map, but never into itself", async ({ page }) => {
  await open(page, "demo")
  await openTopic(page, "Projects", "Kettle")
  await panel(page).getByRole("button", { name: "Move" }).click()
  await page.keyboard.type("Kettle")
  await expect(page.getByRole("option")).toHaveCount(0)
  await panel(page).getByRole("combobox").fill("")
  // It cannot go into what is dark on the map.
  const dark = () =>
    page.evaluate(() => window.picture.texts.filter(({ alpha }) => alpha < 0.6).map(({ text }) => text))
  await expect.poll(dark).toEqual(expect.arrayContaining(["Projects", "Unsorted", "Charts"]))
  await pressOn(page, "Work")
  await expect(panel(page).locator(".way")).toHaveText("Work")
  await expect(panel(page).getByRole("heading", { name: "Kettle" })).toBeVisible()
  await expect
    .poll(async () => (await memories(page)).filter(({ place }) => place[1] === "Kettle").length)
    .toBeGreaterThan(1)
})

test("what has no place yet can be sorted by an agent", async ({ page }) => {
  await open(page, "demo")
  await pressOn(page, "Unsorted")
  const ask = panel(page).getByRole("button", { name: "Sort my unsorted memories" })
  await ask.click()
  await expect(panel(page).getByRole("status")).toHaveText("Copied")
  await expect(panel(page).getByRole("button", { name: "Rename" })).toHaveCount(0)
})

test("a memory that another window forgets leaves this one, and says so", async ({ page }) => {
  await open(page, "demo")
  const { id } = await titled(page, "Coffee without milk")
  await openMemory(page, "Coffee without milk")
  await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
  await expect(panel(page)).toContainText("You forgot this.")
  await panel(page).getByRole("button", { name: "Bring back" }).click()
  await expect(panel(page).getByRole("button", { name: "Edit" })).toBeVisible()
  await ask(page, "POST", "/api/erase", { id, notes: false })
  await expect(panel(page)).toContainText("This memory is not there any more.")
})

for (const width of [1280, 400]) {
  test(`at ${width} pixels the focus goes back to where it was`, async ({ page }) => {
    await page.setViewportSize({ width, height: 800 })
    await open(page, "demo")
    await page.keyboard.press("/")
    await page.keyboard.type("coffee")
    await page.keyboard.press("Enter")
    await expect(panel(page)).toBeFocused()
    await page.keyboard.press("e")
    await page.keyboard.press("Escape")
    await expect(panel(page)).toBeFocused()
    await page.keyboard.press("Escape")
    await expect(field(page)).toBeFocused()
  })
}
