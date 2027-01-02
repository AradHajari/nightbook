import { expect, type Page } from "@playwright/test"
import { ask, memories, open, openMemory, panel, titled } from "./open"
import { test } from "./test"

const chats = (page: Page) => page.evaluate(() => (location.hash = "#/chats"))

test("forgotten memories are in the settings, come back, or are erased for good", async ({ page }) => {
  await open(page, "demo")
  const ids: string[] = []
  for (const title of ["Coffee without milk", "Reads sea stories"]) {
    const { id } = await titled(page, title)
    ids.push(id)
    await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
  }
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("button", { name: /^Forgotten memories/ }).click()
  const row = (title: string) => page.getByRole("listitem").filter({ hasText: title })
  await row("Coffee without milk").getByRole("button", { name: "Bring back" }).click()
  await expect(row("Coffee without milk")).toHaveCount(0)

  await row("Reads sea stories").getByRole("button", { name: "Erase for good" }).click()
  const warning = page.getByRole("dialog")
  await expect(warning).toContainText("Erases this memory, on")
  await expect(warning).toContainText("This cannot be undone.")
  await expect(warning.getByRole("button", { name: "Cancel" })).toBeFocused()
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toBeHidden()
  await expect(row("Reads sea stories")).toHaveCount(0)
  expect((await memories(page)).map(({ id }) => id)).toContain(ids[0])

  await page.keyboard.press("Escape")
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.locator(".map")).toBeVisible()
})

test("past chats are only here: how many, where from, and a search of their own", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("button", { name: /^Past chats/ }).click()
  await expect(page.locator(".numbers-read")).toContainText(/^\d+ chats/)
  await expect(page.locator(".numbers-read")).toContainText("Claude Code")
  await page.getByRole("searchbox", { name: "Search past chats" }).fill("offline")
  const found = page.getByRole("list", { name: "Found in past chats" })
  await expect(found.locator("mark").first()).toHaveText(/offline/i)
  await found.getByRole("button").first().click()
  await found.getByRole("button", { name: "Forget this" }).click()
  await expect(page.getByRole("button", { name: "Undo" })).toBeVisible()
  await page.getByRole("searchbox").fill("")
  const forgotten = page.locator("section", { has: page.getByRole("heading", { name: "Forgotten" }) })
  await forgotten.getByRole("button").first().click()
  await forgotten.getByRole("button", { name: "Bring back" }).click()
  await expect(forgotten).toHaveCount(0)
})

test("all of a folder is erased, and before that each memory is named that goes", async ({ page }) => {
  await open(page, "demo")
  const { projects } = await ask(page, "GET", "/api/chats")
  const folder = projects.find(({ name }: { name: string }) => name.endsWith("/tidemark"))
  const all = await memories(page)
  const [old, forgotten] = all.filter((note) => note.project === folder.name)
  const { sessions: talks } = await ask(page, "GET", "/api/sessions")
  const chat = talks.find((one: { project: string }) => one.project === folder.name)
  const hide = [forgotten, chat].map(({ id }) => ({ id, field: "hidden", on: true }))
  await ask(page, "POST", "/api/marks", { marks: hide })
  const text = "The tide tables are from the harbour office."
  await ask(page, "PUT", `/api/notes/${old.id}`, { text })

  await chats(page)
  const line = page.getByRole("listitem").filter({ hasText: /^tidemark\d/ })
  await expect(line).toContainText(`${folder.sessions - 1} chats and ${folder.notes - 1} memories, last`)
  await line.getByRole("button").first().click()
  await line.getByRole("button", { name: "Erase for good" }).click()
  const warning = page.getByRole("dialog")
  await expect(warning.locator("blockquote")).toHaveText("All chats in tidemark")
  const going = warning.getByRole("list", { name: "These go" }).getByRole("listitem")
  for (const one of [text, `${old.text} (replaced since)`, `${forgotten.text} (forgotten)`])
    await expect(going.getByText(one, { exact: true })).toBeVisible()
  const both = `${folder.sessions} chats (1 forgotten) and ${await going.count()} memories`
  await expect(warning).toContainText(`Erases ${both}, on`)
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toBeHidden()
  await expect(line).toHaveCount(0)
  expect(await memories(page)).toHaveLength(all.length - folder.notes)
  for (const { id } of [old, forgotten])
    expect((await ask(page, "GET", `/api/notes/${id}`)).error).toBeTruthy()
})

test("the button that forgets a folder says what goes with it, and all of it comes back", async ({
  page,
}) => {
  await open(page, "demo")
  const before = await memories(page)
  await chats(page)
  const line = page.getByRole("listitem").filter({ hasText: /^tidemark\d/ })
  await line.getByRole("button").first().click()
  await line.getByRole("button", { name: "Forget these chats and 14 memories" }).click()
  await expect(line).toHaveCount(0)
  expect(await memories(page)).toHaveLength(before.length - 14)
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await memories(page)).length).toBe(before.length)
})

test("what changed while the person read what goes is shown before anything is erased", async ({ page }) => {
  await open(page, "demo")
  const { hits } = await ask(page, "GET", "/api/search?q=offline&chats=true")
  let isLate = false
  await page.route("**/api/erase?*", async (route) => {
    const answer = await route.fetch()
    const toll = await answer.json()
    await route.fulfill({ response: answer, json: isLate ? toll : { ...toll, state: "before" } })
    isLate = true
  })
  await chats(page)
  await page.getByRole("searchbox").fill("offline")
  const found = page.getByRole("list", { name: "Found in past chats" })
  await expect(found.getByRole("listitem")).toHaveCount(hits.length)
  await found.getByRole("button").first().click()
  await found.getByRole("button", { name: "Erase the chat" }).click()
  const warning = page.getByRole("dialog")
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toContainText("What goes changed while you were asked, so nothing was erased.")
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(warning).toBeHidden()
})

test("a reload shows the chosen colours from the first picture on", async ({ page }) => {
  await open(page, "demo")
  await page.evaluate(() => (location.hash = "#/settings"))
  await page.getByText("Light", { exact: true }).click()
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light")
  // Without the window's own program nothing but the small script in the head can know.
  await page.route("**/assets/*.js", (route) => route.abort())
  await page.reload()
  await expect(page.locator("html")).toHaveAttribute("data-theme", "light")
})

test("the keys are explained, and go back to where one was", async ({ page }) => {
  await open(page, "demo")
  await openMemory(page, "Coffee without milk")
  const help = page.getByRole("dialog", { name: "How to read the map" })
  await page.getByRole("button", { name: "How to read the map" }).click()
  await help.getByRole("button", { name: "Close" }).click()
  await page.keyboard.press("?")
  await expect(help).toContainText("With the keyboard")
  await page.keyboard.press("f")
  await page.keyboard.press("Escape")
  await expect(help).toBeHidden()
  await expect(panel(page).getByRole("heading", { name: "Coffee without milk" })).toBeVisible()
})
