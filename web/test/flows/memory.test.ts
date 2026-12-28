import { expect } from "@playwright/test"
import { test } from "./test"
import { ask, details, open, search, settled } from "./open"

test("the first steps are three, and stars arrive while reading goes on", async ({ page }) => {
  await open(page, "fresh")
  await expect(page.getByRole("heading", { name: "500 conversations" })).toBeVisible()
  await expect(page.getByText("Nightbook is a memory that all your coding agents share.")).toBeVisible()
  await expect(
    page.getByText("It found these in Claude Code, Codex and OpenCode, and they stay on this computer."),
  ).toBeVisible()
  await page.getByRole("button", { name: "Continue" }).click()

  const agent = page.getByRole("switch", { name: "Connect Claude Code" })
  await agent.click()
  await expect(agent).toBeChecked()
  await page.getByRole("button", { name: "Continue" }).click()

  await expect(page.getByRole("heading", { name: "Your other computers" })).toBeVisible()
  await page.getByRole("button", { name: "Open Nightbook" }).click()
  await expect(page.getByText(/Reading \d+ of 500 conversations/)).toBeVisible()
  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(page.getByRole("button", { name: /^tidemark \d/ })).toBeVisible()

  await page.reload()
  await expect(page.getByRole("tab", { name: "Conversations" })).toBeVisible()
  await expect(page.getByRole("heading", { name: "500 conversations" })).toBeHidden()
})

test("the conversations of an agent that is not connected can be left out", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Settings" }).click()
  const line = page
    .getByRole("listitem")
    .filter({ has: page.getByRole("switch", { name: "Connect OpenCode" }) })
  await expect(line.getByRole("button")).toHaveCount(0)
  await line.getByRole("switch").click()
  await line.getByRole("button", { name: "Leave them out" }).click()
  await expect(line).toContainText("New ones are not read. Read them")
  await line.getByRole("button", { name: "Read them" }).click()
  await expect(line).toContainText("New ones are read too. Leave them out")
})

test("the first steps can be skipped", async ({ page }) => {
  await open(page, "fresh")
  await page.getByRole("button", { name: "Skip setup" }).click()
  await expect(page.getByRole("tab", { name: "Notes" })).toBeVisible()
})

test("notes are approved and forgotten with one key, and both can be undone", async ({ page }) => {
  await open(page, "demo")
  const list = page.getByRole("tabpanel")
  const tiles = list.getByRole("button", { name: /^Map tiles come from/ })
  const phone = list.getByRole("button", { name: /^Reads diffs on a phone/ })

  await tiles.focus()
  await page.keyboard.press("a")
  await expect(tiles).toBeHidden()
  await expect(page.getByRole("status").getByText("Approved")).toBeVisible()
  await expect(page.getByRole("tab", { name: "Review 5" })).toBeVisible()
  await page.keyboard.press("ControlOrMeta+z")
  await expect(tiles).toBeVisible()

  await phone.focus()
  await page.keyboard.press("f")
  await expect(phone).toBeHidden()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect(phone).toBeVisible()

  await page.getByRole("button", { name: "Approve all" }).click()
  await expect(page.getByText("4 notes approved")).toBeVisible()
  await expect(phone).toBeHidden()
})

for (const ticket of ["demo", "brought"]) {
  test(`the number at Review counts notes, as the program does: ${ticket}`, async ({ page }) => {
    await open(page, ticket)
    const { counts } = await ask(page, "GET", "/api/state")
    await expect(page.locator(".badge")).toHaveText(String(counts.review))
  })
}

test("in a memory without anything there is one thing to do", async ({ page }) => {
  await open(page, "empty", { started: true })
  await page.getByRole("tab", { name: "Notes" }).click()
  await expect(page.getByText("Forgotten")).toHaveCount(0)
  await expect(page.getByRole("button", { name: "Closer" })).toHaveCount(0)
  await page.getByRole("button", { name: "Connect your agents" }).click()
  await expect(page.getByRole("switch", { name: "Connect Claude Code" })).toBeVisible()
})

test("the person chooses between two notes that disagree", async ({ page }) => {
  await open(page, "demo")
  const row = page.getByRole("listitem").filter({ hasText: "Offline charts cover 25 kilometres" })
  await row.getByRole("button", { name: /^Keep this, forget the other/ }).click()
  await expect(page.getByText("These disagree")).toBeHidden()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect(page.getByText("These disagree")).toBeVisible()
})

test("a note says who said it, where, and what it replaced", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  await page.getByRole("button", { name: /^Uses pnpm in every project/ }).click()
  const note = details(page)
  await expect(note.getByRole("heading", { name: "Uses pnpm in every project." })).toBeVisible()
  await expect(note.getByText(/Claude Code saved this .* It holds everywhere\./)).toBeVisible()
  await expect(note.locator("mark")).toHaveText("I moved everything to pnpm")
  await expect(note.getByText("Uses npm, with one lock file per project.")).toBeVisible()

  await note.getByRole("button", { name: /Open the conversation/ }).click()
  const said = page.locator(".messages [data-chosen]")
  await expect(said).toContainText("I moved everything to pnpm")
  await expect(said).toBeInViewport()
  await page.getByRole("button", { name: "Back", exact: true }).click()
  await expect(note.getByRole("heading", { name: "Uses pnpm in every project." })).toBeVisible()
})

test("editing saves a new note that replaces the old one", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  await page.getByRole("button", { name: /^Uses pnpm in every project/ }).click()
  await expect(details(page).getByRole("button", { name: "Edit" })).toBeVisible()
  await page.keyboard.press("e")
  const field = page.getByRole("textbox", { name: "The note" })
  await expect(field).toBeFocused()
  await field.fill("Uses pnpm in every project, version 11.")

  await page.route("**/api/notes", (route) =>
    route.fulfill({ status: 500, json: { error: "The disk is full.", help: "Make some room." } }),
  )
  await page.keyboard.press("ControlOrMeta+Enter")
  await expect(page.getByRole("alert")).toContainText("The disk is full.")
  await expect(field).toHaveValue("Uses pnpm in every project, version 11.")

  await page.unroute("**/api/notes")
  await page.keyboard.press("ControlOrMeta+Enter")
  await expect(details(page).getByRole("heading", { name: /version 11/ })).toBeVisible()
  await expect(details(page).getByText(/You wrote this today/)).toBeVisible()
  await expect(details(page).locator(".history")).toContainText("Uses pnpm in every project.")
})

test("forgetting can be undone, erasing is asked for first", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  const row = page.getByRole("button", { name: /^Uses pnpm in every project/ })
  await row.click()
  await details(page).getByRole("button", { name: "Forget" }).click()
  await expect(row).toBeHidden()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect(row).toBeVisible()

  await row.click()
  await details(page).getByRole("button", { name: "Erase" }).click()
  const warning = page.getByRole("dialog", { name: "Erase this note for good?" })
  await expect(warning).toContainText("This cannot be undone.")
  await expect(warning.getByRole("button", { name: "Cancel" })).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(warning).toBeHidden()
  await details(page).getByRole("button", { name: "Erase" }).click()
  await warning.getByRole("button", { name: "Erase for good" }).click()
  await expect(row).toBeHidden()
  await expect(details(page)).toBeHidden()
})

test("a long conversation opens at the message and loads both ways", async ({ page, ahead }) => {
  const messages = Array.from({ length: 200 }, (_, i) => ({
    id: `m${i}`,
    session: "long",
    who: i % 2 ? "agent" : "person",
    said: Date.now() + ahead - (200 - i) * 60_000,
    text: `Message number ${i}. ${"It goes on for a while. ".repeat(6)}`,
    hidden: false,
  }))
  const session = {
    id: "long",
    agent: "claude",
    native: "long",
    project: "scratch",
    title: "A long one",
    started: messages[0].said,
    last: messages[199].said,
    messages: 200,
    computer: "computer-pro",
    hidden: false,
  }
  await page.route("**/api/sessions/long*", (route) => {
    const ask = new URL(route.request().url()).searchParams
    const limit = Number(ask.get("limit"))
    const at = messages.findIndex((message) => message.id === ask.get("around"))
    const from = Math.max(0, at - Math.floor((limit - 1) / 2))
    const part = messages.slice(from, from + limit)
    return route.fulfill({ json: { session, messages: part, before: from > 0, after: from + limit < 200 } })
  })
  await open(page, "demo")
  await page.goto("/#/session/long/m100")
  await expect(page.getByText("Message number 100.")).toBeInViewport()
  await expect(page.locator(".messages > li")).toHaveCount(100)

  const panel = details(page)
  await panel.evaluate((element) => element.scrollTo(0, 0))
  await expect(page.getByText("Message number 10.")).toBeAttached()
  // What was read stays where it was while older messages arrive above it.
  await expect(page.getByText("Message number 51.")).toBeInViewport()
  await expect(page.locator(".messages > li")).toHaveCount(100)
  await panel.evaluate((element) => element.scrollTo(0, element.scrollHeight))
  await expect(page.getByText("Message number 150.")).toBeAttached()

  // The title is still there, and leads back to the beginning.
  await panel.getByRole("button", { name: "A long one" }).click()
  await expect(page.getByText("Message number 0.")).toBeInViewport()
  await expect(panel.getByRole("button", { name: "Forget conversation" })).toBeInViewport()
})

test("words are found while typing, and Enter searches for the meaning", async ({ page }) => {
  await open(page, "demo")
  await search(page, "anch")
  const results = page.getByRole("list", { name: "Results" })
  await expect(results.getByRole("button", { name: /The anchor alarm must work/ })).toBeVisible()
  await expect(results.locator("mark").first()).toHaveText("anch")

  await page.getByRole("textbox", { name: "Search" }).fill("which package manager do I use")
  await expect(page.getByText("Nothing has these words.")).toBeVisible()
  await page.keyboard.press("Enter")
  await expect(page.getByText("Reading every conversation")).toBeVisible()
  await expect(results.getByRole("button", { name: /Uses pnpm in every project/ })).toBeVisible()

  await page.keyboard.press("ArrowDown")
  await page.keyboard.press("Enter")
  await expect(details(page)).toBeVisible()

  await page.getByRole("textbox", { name: "Search" }).fill("favourite dinosaur")
  await page.keyboard.press("Enter")
  await expect(page.getByRole("heading", { name: "Nothing relevant" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.getByRole("tab", { name: /Review/ })).toBeVisible()
})

test("after Enter the notes that have the words stay at the top", async ({ page }) => {
  await open(page, "demo")
  await search(page, "anchor")
  const first = page.locator("#list .row-open").first()
  await expect(first).toContainText("The anchor alarm must work")
  await page.keyboard.press("Enter")
  await expect(page.getByText("Reading every conversation")).toBeVisible()
  await expect(first).toContainText("The anchor alarm must work")
  await expect(page.getByText("Reading every conversation")).toBeHidden()
  await expect(first).toContainText("The anchor alarm must work")
  await expect(page.getByRole("button", { name: /^The anchor alarm must work/ })).toHaveCount(1)
})

test("a result changes at once when its note does", async ({ page }) => {
  await open(page, "demo")
  await search(page, "pnpm")
  await page.keyboard.press("Enter")
  await expect(page.getByText("Reading every conversation")).toBeHidden()
  const results = page.getByRole("list", { name: "Results" })
  await results.getByRole("button", { name: /^Uses pnpm in every project/ }).click()
  await page.keyboard.press("e")
  await page.getByRole("textbox", { name: "The note" }).fill("Uses pnpm 11 everywhere.")
  await page.keyboard.press("ControlOrMeta+Enter")
  await expect(results.getByRole("button", { name: /^Uses pnpm 11 everywhere/ })).toBeVisible()
  await expect(results.getByRole("button", { name: /^Uses pnpm in every project/ })).toHaveCount(0)

  await details(page).getByRole("button", { name: "Forget" }).click()
  await expect(results.getByRole("button", { name: /^Uses pnpm 11 everywhere/ })).toHaveCount(0)
})

test("a slow program holds nothing up, and leaves no old row", async ({ page }) => {
  await open(page, "demo")
  const results = page.getByRole("list", { name: "Results" })
  await search(page, "charts")
  await expect(results.locator("mark").first()).toBeVisible()
  const looking = page.getByText("Looking through your conversations")
  await expect(looking).toBeHidden()

  let answer = () => {}
  const waits = new Promise<void>((done) => (answer = done))
  await page.route("**/api/search*", async (route) => (await waits, await route.continue()))
  await page.getByRole("textbox", { name: "Search" }).fill("anchor")
  await expect(results.getByRole("button", { name: /^The anchor alarm must work/ })).toBeVisible()
  await expect(looking).toBeVisible()
  for (const text of await results.locator(".row-open").allInnerTexts()) expect(text).toMatch(/anchor/i)

  answer()
  await expect(looking).toBeHidden()
  await expect(page.getByText(/^\d+ results$/)).toBeAttached()
})

test("a question that nothing answers well shows what comes close, and says so", async ({ page }) => {
  await open(page, "demo")
  await search(page, "which package manager do I use")
  await page.keyboard.press("Enter")
  await expect(page.getByText("Not sure about these:")).toBeVisible()
})

test("the first result opens without waiting for it", async ({ page }) => {
  await open(page, "demo")
  await search(page, "anchor")
  await page.keyboard.press("ArrowDown")
  await page.keyboard.press("Enter")
  await expect(details(page)).toBeVisible()
  await expect(details(page)).toContainText(/anchor/i)
})

test("the keyboard stays in the results when better ones take their place", async ({ page }) => {
  await open(page, "demo")
  await search(page, "charts")
  const first = page.locator("#list .row-open").first()
  await expect(first).toBeVisible()
  await page.keyboard.press("Enter")
  await page.keyboard.press("ArrowDown")
  await expect(first).toBeFocused()
  await expect(page.getByText("Reading every conversation")).toBeHidden()
  await expect(page.locator("#list .row-open:focus")).toBeAttached()
})

test("the map is reached and walked with the keyboard", async ({ page }) => {
  await open(page, "demo")
  await settled(page)
  await page.keyboard.press("m")
  const map = page.getByRole("application", { name: "Map of your projects and notes" })
  await expect(map).toBeFocused()
  const said = page.locator(".sky [role=status]")
  await expect(said).not.toBeEmpty()
  await page.keyboard.press("ArrowRight")
  await expect(said).toHaveText(/^(Note|Project|.* notes?\.$)/)

  // Around an open star the arrows go from name to name. Each Escape is one step back.
  await page.goto("/#/subject/You")
  await expect(details(page).getByRole("heading", { name: "You" })).toBeVisible()
  await settled(page)
  await page.keyboard.press("m")
  await page.keyboard.press("ArrowRight")
  await expect(said).toHaveText(/^Note/)
  await page.keyboard.press("Enter")
  await expect(page.getByRole("region", { name: "Note" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.getByRole("region", { name: "Subject" })).toBeVisible()
  await expect(map).toBeFocused()
  await page.keyboard.press("Escape")
  await expect(details(page)).toBeHidden()

  await page.keyboard.press("?")
  await expect(page.getByRole("dialog", { name: "On the map" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(page.getByRole("dialog")).toBeHidden()
})

test("places are the same after a restart", async ({ page }) => {
  await open(page, "demo")
  await settled(page)
  const places = async (): Promise<string> =>
    (await ask(page, "GET", "/api/state")).settings.window?.places ?? ""
  await expect.poll(async () => (await places()).length).toBeGreaterThan(100)
  const before = await places()
  await page.reload()
  await settled(page)
  expect(await places()).toBe(before)
})

test("the other chats are a place of their own", async ({ page }) => {
  await open(page, "odd")
  await page.getByRole("tab", { name: "Notes" }).click()
  await page.getByRole("button", { name: /^Scratch files are thrown away/ }).click()
  await expect(details(page).getByText(/Claude Code saved this .*, in Other chats/)).toBeVisible()
  await details(page).getByRole("button", { name: "Other chats" }).click()
  await expect(details(page).getByRole("heading", { name: "Other chats" })).toBeVisible()
  await expect(details(page).getByRole("button", { name: /^Scratch files/ })).toBeVisible()
  await expect(details(page).getByRole("button", { name: /^What does the printer/ })).toBeVisible()
  await page.goto("/#/subject/You")
  await expect(details(page).getByRole("heading", { name: "You" })).toBeVisible()
  await expect(details(page).getByRole("button", { name: /^Scratch files/ })).toHaveCount(0)
})

test("who said it: a program is not the person, and no words are a title too", async ({ page }) => {
  await open(page, "odd")
  await search(page, "deployment pipeline")
  await page.keyboard.press("Enter")
  const row = page.locator(".list .row", { hasText: "Automated check" })
  await expect(row).toContainText("A program")
  await expect(row).not.toContainText("You")
  await page.getByRole("textbox", { name: "Search" }).fill("")
  await page.getByRole("tab", { name: "Conversations" }).click()
  await page.getByRole("button", { name: /^tidemark \d/ }).click()
  await page.getByRole("button", { name: /^A conversation without words/ }).click()
  await expect(details(page).getByRole("heading", { name: "A conversation without words" })).toBeVisible()
})

test("a removed computer keeps its name, and one that nobody can name is left out", async ({ page }) => {
  await open(page, "odd")
  await page.getByRole("tab", { name: "Notes" }).click()
  const saved = details(page).getByText(/Claude Code saved this/)
  await search(page, "Java 8")
  await page.getByRole("button", { name: /^The old chart viewer needs/ }).click()
  await expect(saved).toHaveText(/ on ThinkPad, for tidemark/)
  await page.getByRole("textbox", { name: "Search" }).fill("log to the desktop")
  await page.getByRole("button", { name: /^The old chart viewer writes/ }).click()
  await expect(saved).toHaveText(/saved this \w+ \d+ \w+( \d+)?, for tidemark/)
})

test("found words are marked also in a note with signs of Markdown", async ({ page }) => {
  await open(page, "odd")
  await search(page, "hotfixes")
  await page.keyboard.press("Enter")
  await expect(page.locator(".list mark").first()).toHaveText("hotfixes")
  await expect(page.locator(".list .row").first()).toContainText("Skip just release on hotfixes; Tell Jonas")
})

test("a note has room for so many letters, and says so near the end", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("tab", { name: "Notes" }).click()
  await page.getByRole("button", { name: /^Uses pnpm in every project/ }).click()
  await details(page).getByRole("button", { name: "Edit" }).click()
  const field = page.getByRole("textbox", { name: "The note" })
  const left = details(page).locator("form [role=status]")
  const save = details(page).getByRole("button", { name: "Save" })
  await field.fill("a".repeat(899))
  await expect(left).toBeEmpty()
  await field.fill("a".repeat(960))
  await expect(left).toHaveText("40 letters left")
  await field.fill("a".repeat(1003))
  await expect(left).toHaveText("3 letters too many")
  await expect(save).toBeDisabled()
  await field.fill("🌙".repeat(1000))
  await expect(left).toHaveText("0 letters left")
  await save.click()
  await expect(details(page).getByText(/You wrote this today/)).toBeVisible()
})

test("an agent that is not here any more keeps its conversations in the list", async ({ page }) => {
  await open(page, "odd")
  await page.goto("/#/settings")
  const line = page.locator(".line", { hasText: "Not on this computer" })
  await expect(line).toHaveText(/^Pi1 conversationNot on this computer$/)
  await expect(line.getByRole("switch")).toHaveCount(0)
})

test("a small window that is hidden for an hour can be shown again", async ({ page }) => {
  await open(page, "odd")
  await page.goto("/#/settings/showing")
  const line = page.locator(".line", { hasText: "Show a small window" })
  await expect(line).toContainText(/Hidden until \d\d:\d\d\. Show again/)
  await line.getByRole("button", { name: "Show again" }).click()
  await expect(line).toContainText("What an agent saves or finds")
  await expect(line.getByRole("switch")).toBeChecked()
})

test("the signs of Markdown are only seen by who edits a note", async ({ page }) => {
  await open(page, "odd")
  const note = page.getByRole("button", { name: /^Runs just release, and checks the build before tagging/ })
  await note.click()
  const heading = details(page).getByRole("heading", { level: 2 })
  await expect(heading).toHaveText("Runs just release, and checks the build before tagging.")
  await expect(heading.locator("code")).toHaveText("just release")
  await details(page).getByRole("button", { name: "Edit" }).click()
  await expect(page.getByRole("textbox", { name: "The note" })).toHaveValue(/`just release`.*\*\*tagging\*\*/)
})
