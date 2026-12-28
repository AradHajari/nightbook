import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import type { Note } from "../../src/api/types"
import { ask, details, open } from "./open"

const list = (page: Page) => page.getByRole("tabpanel")
const row = (page: Page, text: RegExp) => list(page).getByRole("button", { name: text })
const TILES = /^Map tiles come from/
const PHONE = /^Reads diffs on a phone/
const PNPM = /^Uses pnpm in every project/

const memory = (page: Page) => ask(page, "GET", "/api/map")

/** Counts what the window asks the program to change. */
function changes(page: Page, path: string) {
  const asked: unknown[] = []
  page.on("request", (request) => {
    if (request.method() === "POST" && request.url().endsWith(path)) asked.push(request.postDataJSON())
  })
  return asked
}

test("a key means one note: the row with the focus, or else the open one", async ({ page }) => {
  await open(page, "demo")
  const marks = changes(page, "/api/marks")
  await row(page, TILES).click()
  await expect(details(page).getByRole("button", { name: "Approve" })).toBeVisible()
  await row(page, PHONE).focus()
  await page.keyboard.press("f")
  await expect(row(page, PHONE)).toBeHidden()
  await expect(row(page, TILES)).toBeVisible()
  await expect(details(page).getByRole("heading", { name: TILES })).toBeVisible()

  await details(page).getByRole("heading", { name: TILES }).click()
  await page.keyboard.press("a")
  await expect(row(page, TILES)).toBeHidden()
  // The second waits until the first is done.
  await expect
    .poll(() => marks)
    .toMatchObject([
      { marks: [{ field: "hidden", on: true }] },
      { marks: [{ field: "confirmed", on: true }] },
    ])
})

test("where notes disagree a key only opens them, and the choice is taken back as a whole", async ({
  page,
}) => {
  await open(page, "demo")
  const marks = changes(page, "/api/marks")
  const before = await memory(page)
  await row(page, /^Offline charts cover 25/).focus()
  await page.keyboard.press("a")
  const other = details(page).getByText("The other one says")
  const choices = details(page).getByRole("button", { name: /^Keep this, forget the other/ })
  await expect(other).toBeVisible()
  await expect(details(page)).toContainText("the whole coast")
  await page.keyboard.press("a")
  await expect(other).toBeVisible()
  expect(marks).toEqual([])

  // What can be done with the note stands below it and above the other one, and the newer one is the obvious choice.
  const erase = await details(page).getByRole("button", { name: "Erase for good" }).boundingBox()
  expect(erase!.y).toBeLessThan((await other.boundingBox())!.y)
  await expect(choices.first()).not.toHaveClass(/strong/)
  await expect(choices.last()).toHaveClass(/strong/)
  await choices.last().click()
  await expect(details(page).getByRole("heading", { name: /the whole coast/ })).toBeVisible()
  await expect(other).toBeHidden()
  // The program forgets the other one with it, so there is one request.
  expect(marks).toHaveLength(1)
  expect(await memory(page)).not.toEqual(before)

  await page.getByRole("button", { name: "Undo" }).press("Enter")
  await expect(other).toBeVisible()
  await expect(page.getByText("These disagree")).toBeVisible()
  expect(await memory(page)).toEqual(before)
  await expect(page.locator(":focus")).toBeAttached()
})

test("many notes are approved in one step, and who is faster than the program waits their turn", async ({
  page,
}) => {
  await open(page, "brought")
  const marks = changes(page, "/api/marks")
  const waiting = async () =>
    (await memory(page)).notes.filter((note: Note) => !note.confirmed && !note.accepted).length
  const before = await waiting()
  let underWay = 0
  await page.route("**/api/marks", async (route) => {
    expect(++underWay).toBe(1)
    await new Promise((done) => setTimeout(done, 150))
    const answer = await route.fetch()
    underWay--
    await route.fulfill({ response: answer })
  })
  const all = list(page).getByRole("button", { name: /^Approve all/ })
  await all.click()
  await expect(all).toBeHidden({ timeout: 100 })
  await page.getByRole("button", { name: "Undo" }).click()
  await all.click()
  await expect(page.getByText(/notes approved/)).toBeVisible()
  expect(marks).toHaveLength(3)
  expect(await waiting()).toBeLessThan(before - 10)
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(waiting).toBe(before)
})

test("what could not be done is shown as it was", async ({ page }) => {
  await open(page, "demo")
  await page.route("**/api/marks", (route) => route.abort())
  await list(page)
    .getByRole("button", { name: /^Approve all/ })
    .click()
  await expect(page.getByRole("alert")).toBeVisible()
  await expect(list(page).getByRole("button", { name: /^Approve all/ })).toBeVisible()
})

test("erasing a project says how much goes, and asks about notes from elsewhere", async ({ page }) => {
  await open(page, "demo")
  await page.goto(`/#/project/${encodeURIComponent("github.com/maralind/tidemark")}`)
  await details(page).getByRole("button", { name: "Erase" }).click()
  const warning = page.getByRole("dialog")
  const { projects } = await memory(page)
  const { id } = projects.find(({ name }: { name: string }) => name.endsWith("/tidemark"))
  const { sessions, notes, taken } = await ask(page, "GET", `/api/erase?id=${id}`)
  await expect(warning).toContainText(`Erases ${sessions} conversations and ${notes} notes`)
  await expect(warning).toContainText("This cannot be undone.")
  await expect(warning.getByRole("checkbox")).toHaveCount(taken.length ? 1 : 0)
  await expect(warning.getByRole("button", { name: "Cancel" })).toBeFocused()

  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toBeHidden()
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(row(page, /^tidemark \d/)).toHaveCount(0)
})

test("erasing a conversation shows the notes that came from it", async ({ page }) => {
  await open(page, "demo")
  const { notes } = await memory(page)
  const note = notes.find(
    (one: { source: string | null; replacedBy?: string }) => one.source && !one.replacedBy,
  )
  const { session } = await ask(page, "GET", `/api/notes/${note.id}`)
  await page.goto(`/#/session/${session.id}`)
  await details(page).getByRole("button", { name: "Erase" }).click()
  const warning = page.getByRole("dialog")
  await expect(warning.getByRole("list", { name: "These notes" })).toContainText(note.text)
  await expect(warning).toContainText("that came from this conversation and quote")
  const back = warning.getByRole("list", { name: "These count again" })
  const { again, againWithNotes } = await ask(page, "GET", `/api/erase?id=${session.id}`)
  await expect(back.getByRole("listitem")).toHaveCount(again.length)
  await warning.getByRole("checkbox").check()
  await expect(back.getByRole("listitem")).toHaveCount(againWithNotes.length)
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toBeHidden()
  const { notes: left } = await memory(page)
  expect(left.map(({ id }: { id: string }) => id)).not.toContain(note.id)
})

test("erasing a conversation says which notes have the same words and stay, and what counts again", async ({
  page,
}) => {
  await open(page, "demo")
  const { notes } = await memory(page)
  const { session } = await ask(
    page,
    "GET",
    `/api/notes/${notes.find(({ source }: { source: string }) => source).id}`,
  )
  const alike = ["Ships the web shop on Tuesday."]
  const older = ["Ships the web shop on Friday."]
  await page.route("**/api/erase?*", async (route) => {
    const answer = await route.fetch()
    await route.fulfill({
      response: answer,
      json: { ...(await answer.json()), alike, again: [], againWithNotes: older },
    })
  })
  await page.goto(`/#/session/${session.id}`)
  await details(page).getByRole("button", { name: "Erase" }).click()
  const warning = page.getByRole("dialog")
  await expect(warning).toContainText("Another note has some of the same words, and stays:")
  await expect(warning.getByRole("list", { name: "These stay" })).toHaveText(alike)
  await expect(warning).not.toContainText("counts again")
  await warning.getByRole("checkbox").check()
  await expect(warning).toContainText("This older note counts again:")
  await expect(warning.getByRole("list", { name: "These count again" })).toHaveText(older)
  await page.screenshot({ path: process.env.SHOT ?? "/dev/null", type: "png" })
})

test("a reload shows the chosen colours from the first picture on", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/settings")
  await page.getByText("Light", { exact: true }).click()
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light")
  // Without the window's own program nothing but the small script in the head can know.
  await page.route("**/assets/*.js", (route) => route.abort())
  await page.reload()
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light")
})

test("what was forgotten is always found in one place, and comes back", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  await row(page, PNPM).click()
  await details(page).getByRole("button", { name: "Forget" }).click()
  await expect(row(page, PNPM)).toBeHidden()
  await list(page).getByText("Forgotten", { exact: true }).click()
  await row(page, PNPM).click()
  await expect(details(page)).toContainText("You forgot this.")
  await details(page).getByRole("button", { name: "Bring back" }).click()
  await expect(details(page).getByRole("button", { name: "Forget" })).toBeVisible()
  await expect(list(page).getByText("You have not forgotten anything.")).toBeVisible()
})

test("a note of a forgotten project comes back with the project", async ({ page }) => {
  await open(page, "demo")
  const { notes } = await memory(page)
  const note = notes.find(({ project }: { project: string | null }) => project?.endsWith("/tidemark"))
  await page.goto(`/#/project/${encodeURIComponent(note.project)}`)
  await details(page).getByRole("button", { name: "Forget" }).click()
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(row(page, /^tidemark \d/)).toBeHidden()

  await page.goto(`/#/note/${note.id}`)
  await expect(details(page)).toContainText("You forgot the whole project tidemark, and this with it.")
  await details(page).getByRole("button", { name: "Bring back tidemark" }).click()
  await expect(details(page).getByRole("button", { name: "Edit" })).toBeVisible()
  await expect(row(page, /^tidemark \d/)).toBeVisible()
})

test("forgetting the last note leaves the way back", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  const { notes, projects } = await memory(page)
  const marks = [...notes, ...projects].map(({ id }) => ({ id, field: "hidden", on: true }))
  await ask(page, "POST", "/api/marks", { marks })
  await expect(row(page, PNPM)).toHaveCount(0)
  await list(page).getByText("Forgotten", { exact: true }).click()
  await expect(row(page, PNPM)).toBeVisible()
})

test("a memory with one project keeps the way back after that was forgotten", async ({ page }) => {
  await open(page, "demo")
  const { projects } = await memory(page)
  const marks = projects.map(({ id }: { id: string }) => ({ id, field: "hidden", on: true }))
  await ask(page, "POST", "/api/marks", { marks })
  const { notes } = await memory(page)
  await ask(page, "POST", "/api/marks", {
    marks: notes.map(({ id }: { id: string }) => ({ id, field: "hidden", on: true })),
  })
  await page.reload()
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(list(page)).toContainText("Nothing left here")
  await page.getByRole("tab", { name: "Notes" }).click()
  await list(page).getByText("Forgotten", { exact: true }).click()
  await row(page, /^tidemark \d/).click()
  await expect(details(page)).toContainText("You forgot this project, with everything in it.")
  await details(page).getByRole("button", { name: "Bring back" }).click()
  await details(page).getByRole("button", { name: "Close" }).click()
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(row(page, /^tidemark \d/)).toBeVisible()
})

test("what was forgotten before its project stays forgotten when that comes back", async ({ page }) => {
  await open(page, "demo")
  const { notes, projects } = await memory(page)
  const project = projects.find(({ name }: { name: string }) => name.endsWith("/tidemark"))
  // Where one that replaced another is forgotten, that one is there again.
  const note = notes.find((one: Note) => one.project === project.name && !one.replaces.length)
  const { sessions } = await ask(page, "GET", `/api/sessions?project=${encodeURIComponent(project.name)}`)
  const hide = (id: string) => ({ marks: [{ id, field: "hidden", on: true }] })
  for (const { id } of [note, sessions[0], project]) await ask(page, "POST", "/api/marks", hide(id))

  await page.getByRole("tab", { name: "Notes" }).click()
  await list(page).getByText("Forgotten", { exact: true }).click()
  const group = (name: string) =>
    list(page)
      .locator("section")
      .filter({ has: page.getByRole("heading", { name }) })
  const holds = `${project.notes - 1} notes, ${project.sessions - 1} conversations`
  await expect(group("Everything in").getByRole("button")).toHaveText(`tidemark${holds}`)
  await expect(group("Conversations").getByRole("listitem")).toHaveCount(1)
  await expect(group("Notes").getByRole("listitem")).toHaveCount(1)
  await group("Everything in").getByRole("button").click()
  await expect(details(page)).toContainText(holds)
  await details(page).getByRole("button", { name: "Bring back" }).click()
  await details(page).getByRole("button", { name: "Close" }).click()
  await expect(group("Everything in")).toHaveCount(0)
  await expect(group("Conversations").getByRole("listitem")).toHaveCount(1)
  await expect(group("Notes").getByRole("listitem")).toHaveCount(1)
})

test("a message that was forgotten by itself is in the same place, and leads to where it was said", async ({
  page,
}) => {
  await open(page, "demo")
  const { hits } = await ask(page, "GET", "/api/search?q=offline")
  const { id, session } = hits.find(({ kind }: { kind: string }) => kind === "message")
  await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
  await page.getByRole("tab", { name: "Notes" }).click()
  await list(page).getByText("Forgotten", { exact: true }).click()
  await expect(list(page).getByRole("heading", { name: "Messages" })).toBeVisible()
  await list(page).getByRole("button", { name: / · / }).last().click()
  await expect(page).toHaveURL(new RegExp(`/session/${session.id}/${id}`))
  await details(page).getByRole("button", { name: "Bring back" }).first().click()
  await expect(list(page).getByText("You have not forgotten anything.")).toBeVisible()
})

test("the other chats are never called a project", async ({ page }) => {
  await open(page, "odd")
  await page.goto(`/#/project/${encodeURIComponent("no project")}`)
  await details(page).getByRole("button", { name: "Erase" }).click()
  await expect(page.getByRole("dialog")).not.toContainText("project")
  await page.getByRole("dialog").getByRole("button", { name: "Cancel" }).click()
  await details(page).getByRole("button", { name: "Forget" }).click()
  const { sessions } = await ask(page, "GET", "/api/sessions?hidden=true&project=no%20project")
  await page.goto(`/#/session/${sessions[0].id}`)
  await expect(details(page)).toContainText("You forgot all other chats, and this with them.")
  await page.goto("/#/notes")
  await page.getByRole("tab", { name: "Notes" }).click()
  await list(page).getByText("Forgotten", { exact: true }).click()
  await expect(list(page).getByRole("button", { name: /^Other chats/ })).toBeVisible()
  await expect(list(page).getByRole("heading", { name: /project/i })).toHaveCount(0)
})

test("where there never was a conversation, nobody hears that one was forgotten", async ({ page }) => {
  await open(page, "empty", { started: true })
  const { id } = await ask(page, "POST", "/api/notes", { text: "Charts are blue.", about: [] })
  await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(list(page)).toContainText("No conversations yet")
  await page.getByRole("tab", { name: "Notes" }).click()
  await expect(list(page)).toContainText("No notes yet")
  await list(page).getByText("Forgotten", { exact: true }).click()
  await expect(row(page, /^Charts are blue/)).toBeVisible()
})

test("a project with notes alone is not in the list of conversations", async ({ page }) => {
  await open(page, "demo")
  await page.route("**/api/map", async (route) => {
    const response = await route.fetch()
    const map = await response.json()
    const projects = map.projects.map((one: { name: string }) =>
      one.name.endsWith("/kettle") ? { ...one, sessions: 0, messages: 0, last: 0 } : one,
    )
    await route.fulfill({ response, json: { ...map, projects } })
  })
  await page.reload()
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(row(page, /^tidemark \d/)).toBeVisible()
  await expect(row(page, /^kettle/)).toHaveCount(0)
})

test("an edited note is saved once, and a draft is still there after closing", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  await row(page, PNPM).click()
  await details(page).getByRole("button", { name: "Edit" }).click()
  const field = page.getByRole("textbox", { name: "The note" })
  await field.fill("")
  await expect(details(page).getByRole("button", { name: "Save" })).toBeDisabled()
  await field.fill("Uses pnpm 11 in every project.")
  await details(page).getByRole("button", { name: "Close" }).click()
  await expect(details(page)).toBeHidden()
  await row(page, PNPM).click()
  await expect(field).toHaveValue("Uses pnpm 11 in every project.")

  const saved = changes(page, "/api/notes")
  await field.evaluate((element) => {
    for (let i = 0; i < 2; i++) {
      element.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", ctrlKey: true, bubbles: true }))
    }
  })
  await expect(details(page).getByRole("heading", { name: "Uses pnpm 11 in every project." })).toBeVisible()
  expect(saved).toHaveLength(1)
  await page.getByRole("button", { name: "Undo" }).click()
  await expect(details(page).getByRole("heading", { name: PNPM })).toBeVisible()
})

test("notes that changed while the person read what goes are shown before anything is erased", async ({
  page,
}) => {
  await open(page, "demo")
  const { notes } = await memory(page)
  const { source } = notes.find(({ source }: { source: string }) => source)
  const { session } = await ask(
    page,
    "GET",
    `/api/notes/${notes.find((note: { source: string }) => note.source === source).id}`,
  )
  let late = false
  await page.route("**/api/erase?*", async (route) => {
    const answer = await route.fetch()
    const toll = await answer.json()
    await route.fulfill({ response: answer, json: late ? toll : { ...toll, taken: [], state: "before" } })
    late = true
  })
  await page.goto(`/#/session/${session.id}`)
  await details(page).getByRole("button", { name: "Erase" }).click()
  const warning = page.getByRole("dialog")
  await expect(warning.getByRole("checkbox")).toHaveCount(0)
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toContainText("What goes changed while you were asked, so nothing was erased.")
  await expect(warning.getByRole("checkbox")).toHaveCount(1)
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toBeHidden()
})

test("why nothing was erased stands above what goes now, also in a long list", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 480 })
  await open(page, "demo")
  const { notes } = await memory(page)
  const { id } = notes.find(({ source }: { source: string }) => source)
  let length = 1
  await page.route("**/api/erase?*", async (route) => {
    const answer = await route.fetch()
    const alike = Array.from({ length }, (_, nth) => `Note number ${nth + 1} says some of the same words`)
    await route.fulfill({ response: answer, json: { ...(await answer.json()), alike, state: "before" } })
    length = 30
  })
  await page.goto(`/#/note/${id}`)
  await details(page).getByRole("button", { name: "Erase for good" }).click()
  const warning = page.getByRole("dialog")
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toContainText("Note number 30")
  await expect(warning.getByText("What goes changed while you were asked")).toBeInViewport({ ratio: 1 })
})

test("a note that is erased somewhere else leaves the window, with the question about it", async ({
  page,
}) => {
  await open(page, "demo")
  const { notes } = await memory(page)
  const { id } = notes.find(({ source }: { source: string }) => source)
  await page.goto(`/#/note/${id}`)
  await details(page).getByRole("button", { name: "Erase for good" }).click()
  await expect(page.getByRole("dialog")).toContainText("Erases this note")
  await ask(page, "POST", "/api/erase", { id, notes: false })
  await expect(page.getByRole("dialog")).toBeHidden()
  await expect(details(page)).toContainText("This note no longer exists")
  await expect(details(page).getByRole("button", { name: "Erase for good" })).toHaveCount(0)
})
