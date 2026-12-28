import { expect, type Browser, type Page } from "@playwright/test"
import type { Sharing } from "../../src/api/types"
import { test } from "./test"
import { CODES, WORDS } from "../../mock/world"
import { ask, open } from "./open"
import { join } from "./screens"

test("a computer is added: pick a way, paste the code, compare the numbers", async ({ page, browser }) => {
  await open(page, "pair")
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("button", { name: "Add a computer" }).click()
  await page.getByRole("button", { name: /A folder/ }).click()

  const newComputer = await (await browser.newContext()).newPage()
  await open(newComputer, "new")
  await newComputer.getByRole("button", { name: "Skip setup" }).click()
  await newComputer.getByRole("button", { name: "Settings" }).click()
  await newComputer.getByRole("button", { name: "I have a code" }).click()

  await page.getByRole("button", { name: "iCloud Drive", exact: true }).click()
  const code = (await page.locator(".code").textContent())!
  await newComputer.getByRole("textbox", { name: "Code" }).fill("   ")
  await expect(newComputer.getByRole("button", { name: "Continue" })).toBeDisabled()
  await newComputer.getByRole("textbox", { name: "Code" }).fill(code.slice(0, 20))
  await newComputer.getByRole("button", { name: "Continue" }).click()
  await expect(newComputer.getByRole("alert")).toContainText("This is not a whole code.")
  await newComputer.getByRole("textbox", { name: "Code" }).fill(code)
  await newComputer.getByRole("button", { name: "Continue" }).click()

  for (const computer of [page, newComputer]) {
    await expect(computer.getByRole("heading", { name: "Same three numbers?" })).toBeVisible()
  }
  const numbers = await page.locator(".numbers span").allTextContents()
  expect(numbers).toHaveLength(3)
  expect(await newComputer.locator(".numbers span").allTextContents()).toEqual(numbers)

  await page.getByRole("button", { name: "They are the same" }).click()
  // It learns the name of the other one with its yes.
  await expect(page.getByText("Say yes on the other computer too.")).toBeVisible()
  await newComputer.getByRole("button", { name: "They are the same" }).click()
  await expect(newComputer.getByRole("heading", { name: "This computer is in" })).toBeVisible()
  await expect(newComputer.getByText("It now remembers the same as MacBook Pro.")).toBeVisible()
  await newComputer.getByRole("button", { name: "Open the map" }).click()
  await newComputer.getByRole("tab", { name: "Conversations" }).click()
  await expect(newComputer.getByRole("button", { name: /^tidemark \d/ })).toBeVisible()

  await expect(page.getByRole("heading", { name: "Mac mini is in" })).toBeVisible()
  await page.getByRole("button", { name: "Write down the recovery words" }).click()
  await page.getByRole("button", { name: "Show the words" }).click()
  await expect(page.locator(".recovery-words li")).toHaveCount(24)
  await page.getByRole("button", { name: "I wrote them down" }).click()
  await page.getByRole("button", { name: "Settings" }).click()
  await expect(page.getByText("Mac mini")).toBeVisible()
  await expect(page.getByRole("button", { name: "Show the words" })).toBeHidden()
})

test("a window that is closed while the numbers are compared shows them again", async ({ page, browser }) => {
  await open(page, "pair")
  await page.goto("/#/add")
  await page.getByRole("button", { name: /A folder/ }).click()
  await page.getByRole("button", { name: "iCloud Drive", exact: true }).click()
  const code = (await page.locator(".code").textContent())!
  await page.goto("/#/")
  await page.reload()
  await expect(page.locator(".code")).toHaveText(code)

  const newComputer = await (await browser.newContext()).newPage()
  await open(newComputer, "new")
  await newComputer.goto("/#/join")
  await newComputer.getByRole("textbox", { name: "Code" }).fill(code)
  await newComputer.getByRole("button", { name: "Continue" }).click()
  await expect(newComputer.locator(".numbers span")).toHaveCount(3)
  const numbers = await newComputer.locator(".numbers span").allTextContents()
  for (const computer of [page, newComputer]) {
    await computer.goto("/#/")
    await computer.reload()
    await expect(computer.locator(".numbers span")).toHaveText(numbers)
  }

  // Whoever leaves it on purpose stays where they are.
  await page.getByRole("button", { name: "They are the same" }).click()
  await page.getByRole("button", { name: "Close" }).click()
  await page.goto("/#/")
  await expect(page.getByRole("tab", { name: "Notes" })).toBeVisible()
  await expect(page.getByRole("heading", { name: "Almost there" })).toBeHidden()
})

test("different numbers stop everything, and a new code is one click away", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("button", { name: "Add a computer" }).click()
  await expect(page.getByRole("heading", { name: "Paste this on the new computer" })).toBeVisible()
  await expect(page.getByRole("heading", { name: "Same three numbers?" })).toBeVisible({ timeout: 9000 })
  await page.getByRole("button", { name: "They differ" }).click()
  await expect(
    page.getByText(
      "You said no, so nothing was shared. If the numbers differ, somebody may have changed the code on its way. Make a new code to try again.",
    ),
  ).toBeVisible()
  await page.getByRole("button", { name: "Get a new code" }).click()
  await expect(page.locator(".code")).toBeVisible()
})

test("the code says how to go on, and that it waits, and leads back", async ({ page }) => {
  await open(page, "pair")
  await page.goto("/#/add")
  await page.getByRole("button", { name: /GitHub/ }).click()
  await expect(page.locator(".code")).toBeVisible()
  await expect(
    page.getByText(/set up there already, you find that in its Settings, under Computers/),
  ).toBeVisible()
  await expect(
    page.getByText(/^Waiting for the other computer until \d\d:\d\d\. Keep this open\.$/),
  ).toBeVisible()

  await page.getByRole("button", { name: "Back" }).click()
  await expect(page.getByText("the two meet over GitHub")).toBeVisible()
  await expect(page.getByText("That did not work")).toHaveCount(0)
  // What was given up is no news later either.
  await page.goto("/#/settings/computers")
  await page.goto("/#/add")
  await page.getByRole("button", { name: "Get a code" }).click()
  await expect(page.locator(".code")).toBeVisible()
})

test("nobody has to wait for a computer that does not answer", async ({ page }) => {
  await open(page, "pair")
  const json = { role: "owner", stage: "finishing", other: null }
  await page.route("**/api/sharing/pairing", (route) => route.fulfill({ json }))
  await page.goto("/#/add")
  await expect(page.getByText("Say yes on the other computer too.")).toBeVisible()
  await page.getByRole("button", { name: "Close" }).click()
  await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible()
})

for (const ticket of ["fresh", "pair", "demo", "member"]) {
  test(`a code can always be pasted from the settings: ${ticket}`, async ({ page }) => {
    await open(page, ticket, { started: true })
    await page.goto("/#/settings/computers")
    await page.locator("#computers").getByRole("button", { name: "I have a code" }).click()
    await expect(page.getByRole("heading", { name: "Paste the code" })).toBeVisible()
    await page.getByRole("button", { name: "Close" }).click()
    await expect(page.getByRole("heading", { name: "Settings" })).toBeVisible()
  })
}

test("the first steps stay until a code has worked", async ({ page }) => {
  await open(page, "new")
  const first = page.getByRole("heading", { name: "No conversations yet" })
  await page.getByRole("button", { name: "I lost my other computers" }).click()
  await page.getByRole("button", { name: "Close" }).click()
  await page.getByRole("button", { name: "I have a code from another computer" }).click()
  await page.getByRole("button", { name: "Close" }).click()
  await expect(first).toBeVisible()

  // Also at the last of them, and from the way that leads into the settings.
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "Add a computer" }).click()
  await page.keyboard.press("Escape")
  await expect(page.getByRole("heading", { name: "Your other computers" })).toBeVisible()

  await page.getByRole("button", { name: "I have a code" }).click()
  await page.getByRole("textbox", { name: "Code" }).fill(CODES.plain)
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "They are the same" }).click()
  await page.getByRole("button", { name: "Open the map" }).click()
  await expect(page.getByRole("tab", { name: "Notes" })).toBeVisible()
})

test("Tailscale is one click, and nobody has to know the other computers", async ({ page }) => {
  await open(page, "pair")
  await page.goto("/#/add")
  await page.getByRole("button", { name: /Tailscale/ }).click()
  await expect(page.getByRole("heading", { name: "Paste this on the new computer" })).toBeVisible()
  await expect(page.getByText("mara-air")).toBeHidden()
})

test("without a sign-in there is one thing to do, and still a way", async ({ page }) => {
  await open(page, "fresh", { started: true })
  await page.goto("/#/add")
  await expect(page.getByText("Install gh from cli.github.com.")).toBeVisible()
  await expect(page.getByText("Get it from tailscale.com.")).toBeVisible()
  await expect(page.getByRole("button", { name: /GitHub|Tailscale/ })).toBeHidden()

  await page.getByRole("button", { name: /A folder/ }).click()
  await page.getByRole("textbox", { name: "Folder" }).fill("Shared")
  await page.getByRole("button", { name: "Use it" }).click()
  await expect(page.getByRole("alert")).toContainText("Shared")
  await page.getByRole("button", { name: /Another git repository/ }).click()
  await expect(page.getByRole("alert")).toBeHidden()
  await page.getByRole("textbox", { name: "Address" }).fill("https://git.example/mara/memory")
  await page.keyboard.press("Enter")
  await expect(page.locator(".code")).toBeVisible()
  await page.goto("/#/settings")
  await expect(page.getByText("https://git.example/mara/memory")).toBeVisible()
})

test("the ways are looked at again after signing in somewhere else", async ({ page }) => {
  await open(page, "fresh", { started: true })
  await page.goto("/#/add")
  await expect(page.getByText("Install gh")).toBeVisible()
  await page.route("**/api/sharing", async (route) => {
    const answer = await (await route.fetch()).json()
    Object.assign(answer.offers[0], { ready: true, detail: "Signed in as maralind" })
    await route.fulfill({ json: answer })
  })
  await page.evaluate(() => dispatchEvent(new Event("focus")))
  await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible()
})

test("any folder will do, also when some were found", async ({ page }) => {
  await open(page, "pair")
  await page.goto("/#/add")
  await page.getByRole("button", { name: /A folder/ }).click()
  await page.getByRole("button", { name: "Another folder" }).click()
  await expect(page.getByRole("textbox", { name: "Folder" })).toBeFocused()
  await page.keyboard.type("/Volumes/Shared")
  await page.keyboard.press("Enter")
  await expect(page.locator(".code")).toBeVisible()
})

test("a code asks for the folder that has not arrived, and is sent again with it", async ({ page }) => {
  await open(page, "new")
  await join(page, CODES.folder)
  await expect(page.getByRole("alert")).toContainText("has not reached this computer")
  await expect(page.getByLabel("Folder")).toBeFocused()
  await expect(page.getByRole("button", { name: "Continue" })).toBeDisabled()
  await page.keyboard.press("Enter")
  await expect(page.getByRole("alert")).toContainText("has not reached this computer")
  await page.getByLabel("Folder").fill("/Volumes/Mara")
  await page.keyboard.press("Enter")
  await expect(page.getByRole("heading", { name: "Same three numbers?" })).toBeVisible()
})

test("a code asks for the key of a bucket, and another code asks for nothing", async ({ page }) => {
  await open(page, "new")
  await join(page, CODES.bucket)
  await expect(page.getByLabel("Key", { exact: true })).toBeFocused()
  await page.getByRole("textbox", { name: "Code" }).fill(CODES.plain)
  await expect(page.getByLabel("Key", { exact: true })).toBeHidden()

  await join(page, CODES.bucket)
  await expect(page.getByRole("button", { name: "Continue" })).toBeDisabled()
  await page.getByLabel("Key", { exact: true }).fill("key")
  await page.getByLabel("Secret").fill("secret")
  await page.keyboard.press("Enter")
  await expect(page.getByRole("heading", { name: "Looking for your other computer" })).toBeVisible()
  await page.getByRole("button", { name: "Use another code" }).click()
  await expect(page.getByRole("textbox", { name: "Code" })).toHaveValue("")
  await expect(page.getByRole("alert")).toHaveCount(0)
})

test("the memory comes back with the words, and this computer adds the others", async ({ page }) => {
  await open(page, "new")
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "I lost my other computers" }).click()

  const words = page.getByRole("textbox", { name: "Recovery words" })
  await words.fill(WORDS.split(" ").slice(0, 23).join(" "))
  await expect(page.getByText("23 of 24 words")).toBeVisible()
  await expect(page.getByRole("button", { name: "Continue" })).toBeDisabled()
  await words.fill(WORDS.replace("harbour", "harbor"))
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("alert")).toContainText("“harbor” is not one of the recovery words.")
  await page.keyboard.press("Escape")
  await expect(words).toHaveValue(/harbor/)
  await words.fill(WORDS.replace("harbour velvet", "velvet harbour"))
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("button", { name: /Tailscale/ })).toBeHidden()
  await page.getByRole("button", { name: /GitHub/ }).click()
  await expect(page.getByRole("alert")).toContainText("These words open nothing.")

  // As they stand on paper.
  const numbered = WORDS.split(" ").map((word, i) => `${i + 1}. ${word}`)
  await words.fill(numbered.join("\n"))
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: /A folder/ }).click()
  await page.getByRole("button", { name: "Dropbox", exact: true }).click()
  await expect(page.getByRole("alert")).toContainText("These words open nothing there.")
  await expect(page.getByRole("alert")).toContainText(
    "New words work only where your computers have shared since.",
  )
  await page.getByRole("button", { name: /GitHub/ }).click()

  // It only looked, and says what is there.
  await expect(page.getByRole("heading", { name: /^500 conversations, \d+ notes$/ })).toBeVisible()
  // Nobody is removed by somebody who only goes on.
  await expect(page.getByRole("checkbox", { checked: true })).toHaveCount(0)
  const take = page.getByRole("button", { name: /^Bring it back/ })
  await expect(take).toBeDisabled()
  const none = page.getByRole("checkbox", { name: "None of them" })
  await none.check()
  await expect(take).toHaveText("Bring it back, and remove MacBook Pro and MacBook Air")
  await page.getByRole("checkbox", { name: /MacBook Air/ }).check()
  await expect(none).not.toBeChecked()
  await expect(take).toHaveText("Bring it back, and remove MacBook Pro")
  await page.getByRole("checkbox", { name: /MacBook Air/ }).uncheck()
  await expect(take).toBeDisabled()
  await page.getByRole("checkbox", { name: /MacBook Air/ }).check()
  await take.click()
  await expect(page.locator(".recovery-words li")).toHaveCount(24)
  await expect(page.locator(".recovery-words")).not.toContainText("harbour")

  // Whoever closes the window now is asked again, because nothing is shared before.
  await page.goto("/#/")
  await page.reload()
  await page.getByRole("button", { name: "Later" }).click()
  await page.getByRole("button", { name: "Your computers need a look" }).click()
  await expect(page.getByText("Nothing is shared until they are.")).toBeVisible()
  await page.getByRole("button", { name: "Close settings" }).click()
  await page.reload()
  await page.getByRole("button", { name: "Show the words" }).click()
  await page.getByRole("button", { name: "I wrote them down" }).click()

  await page.getByRole("tab", { name: "Conversations" }).click()
  await expect(page.getByRole("button", { name: /^tidemark \d/ })).toBeVisible()
  await page.getByRole("button", { name: "Settings" }).click()
  await expect(page.getByRole("button", { name: "Remove MacBook Air" })).toBeVisible()
  await expect(page.getByRole("button", { name: "Remove MacBook Pro" })).toBeHidden()
  await expect(page.getByRole("button", { name: "Show the recovery words" })).toBeVisible()
  await expect(page.getByRole("button", { name: "Add a computer" })).toBeVisible()
  await expect(page.getByRole("button", { name: "I lost my other computers" })).toBeHidden()
})

test("another computer takes the place of a lost one", async ({ page }) => {
  await open(page, "member")
  await page.goto("/#/settings/computers")
  await page.getByRole("button", { name: "That was me" }).click()
  await expect(page.getByText("took over with your recovery words")).toBeHidden()
  await page.getByRole("button", { name: "I lost Mac mini" }).click()
  await page.getByRole("textbox", { name: "Recovery words" }).fill(WORDS)
  // It knows where they share, so there is nothing to choose.
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("checkbox")).toHaveCount(3)
  await page.getByRole("checkbox", { name: /MacBook Pro/ }).check()
  await page.getByRole("button", { name: "Take over, and remove Mac mini", exact: true }).click()
  await page.getByRole("button", { name: "I wrote them down" }).click()
  await expect(page.getByRole("heading", { name: "This computer took over" })).toBeVisible()
  await expect(page.getByText("Open Nightbook on MacBook Pro too and choose “That was me”.")).toBeVisible()
  await page.goto("/#/settings/computers")
  await expect(page.locator("#computers")).toContainText("Waits for your yes there")
  await expect(page.getByRole("button", { name: "Remove MacBook Pro" })).toBeVisible()
  await expect(page.locator("#computers")).not.toContainText("Mac mini")
})

const TAKEOVERS = [
  {
    ticket: "member",
    name: "Mac mini",
    text: "Mac mini took over with your recovery words. Was that you?",
  },
  {
    ticket: "stranger",
    name: "Mac",
    text: "A computer that is new to this one took over with your recovery words. It calls itself “Mac”. Was that you?",
  },
]
for (const { ticket, name, text } of TAKEOVERS) {
  test(`a new owner is a question, and nothing changes before the answer: ${ticket}`, async ({ page }) => {
    await open(page, ticket)
    await page.getByRole("button", { name: "Your computers need a look" }).click()
    const question = page.getByRole("group", { name: text })
    await expect(question).toContainText("Until you answer, nothing new goes from here to the others.")
    await expect(question.getByRole("button")).toHaveText(["That was me", "That was not me"])
    await expect(page.getByText("You add computers on")).toBeHidden()
    await question.getByRole("button", { name: "That was me" }).click()
    await expect(question).toBeHidden()
    await expect(page.getByText(`You add computers on ${name}.`)).toBeVisible()
  })

  test(`a new owner is refused, and the reason stays: ${ticket}`, async ({ page }) => {
    await open(page, ticket)
    await page.goto("/#/settings/computers")
    await page.getByRole("button", { name: "That was not me" }).click()
    await expect(page.getByRole("group", { name: text })).toBeHidden()
    await expect(page.getByText("You did not accept the new owner. Sharing stopped.")).toBeVisible()

    // It can begin anew in another place, with words that nobody else has.
    await page.getByRole("button", { name: "Start anew" }).click()
    await page.getByRole("button", { name: /A folder/ }).click()
    await page.getByRole("button", { name: "iCloud Drive", exact: true }).click()
    await expect(page.locator(".code")).toBeVisible()
    await page.goto("/#/settings/computers")
    await expect(page.locator("#computers .line")).toHaveText(["MacBook AirThis computer"])
  })
}

test("a computer that stopped sharing is added again with a code", async ({ page }) => {
  await open(page, "member")
  await page.goto("/#/settings/computers")
  await page.getByRole("button", { name: "That was not me" }).click()
  await page.getByRole("button", { name: "I have a code" }).click()
  await page.getByRole("textbox", { name: "Code" }).fill(CODES.plain)
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "They are the same" }).click()
  await expect(page.getByRole("heading", { name: "This computer is in" })).toBeVisible()
  await page.goto("/#/settings/computers")
  await expect(page.getByText("You add computers on MacBook Pro.")).toBeVisible()
  await expect(page.getByText("Sharing stopped.")).toBeHidden()
})

test("what a removed computer left is added or deleted after one question", async ({ page }) => {
  await open(page, "trouble")
  await page.goto("/#/settings/computers")
  const left = page.getByRole("group", { name: /^ThinkPad was removed/ })
  await expect(left).toContainText("14 notes, 3 conversations and 1 thing that it erased.")
  await expect(left).toContainText("somebody else may have written them")
  await left.getByRole("button", { name: "Delete them" }).click()
  await expect(left).toBeHidden()
  await expect(page.getByText("What ThinkPad left is deleted")).toBeVisible()
})

test("a way that only the other computers have is added from the settings", async ({ page }) => {
  await open(page, "trouble")
  await page.getByRole("button", { name: "Settings" }).click()
  await page.getByRole("button", { name: "Add nightbook at storage.example" }).click()
  await expect(page.getByLabel("Address")).toBeHidden()
  await page.getByLabel("Key", { exact: true }).fill("key")
  await page.getByLabel("Secret").fill("secret")
  await page.keyboard.press("Enter")
  await expect(page.getByRole("button", { name: "Stop using nightbook at storage.example" })).toBeVisible()
  await expect(page.getByRole("button", { name: "Add nightbook at storage.example" })).toBeHidden()
})

test("while a code waits, only the quick answer is asked for", async ({ page }) => {
  await open(page, "demo")
  const asked: string[] = []
  page.on("request", (request) => asked.push(new URL(request.url()).pathname))
  await page.goto("/#/add")
  await page.getByRole("button", { name: "Get a code" }).click()
  await expect(page.locator(".numbers")).toBeVisible({ timeout: 9000 })
  expect(asked).toContain("/api/sharing/pairing")
  expect(asked).not.toContain("/api/sharing")
})

test("an agent says how many conversations it has, and what else there is to know", async ({ page }) => {
  await open(page, "demo")
  await page.getByRole("button", { name: "Settings" }).click()
  const line = page.getByRole("listitem").filter({ hasText: "Antigravity" })
  await expect(line).toContainText(/\d+ conversations/)
  await expect(line).toContainText("In T3 Code, add Nightbook under Settings, Tools.")
})

test("a way that does not work says why", async ({ page }) => {
  await open(page, "fresh", { started: true })
  await page.goto("/#/add")
  await page.getByRole("button", { name: /A bucket/ }).click()
  await page.getByLabel("Address").fill("http://bucket.example")
  await page.getByLabel("Bucket", { exact: true }).fill("nightbook")
  await page.getByLabel("Key", { exact: true }).fill("key")
  const use = page.getByRole("button", { name: "Use it" })
  await expect(use).toBeDisabled()
  await page.getByLabel("Secret").fill("secret")
  await use.click()
  await expect(page.getByRole("alert")).toContainText("The way to this storage server is not encrypted.")
  await expect(page.getByRole("alert")).toContainText("Use an address that begins with https://.")
  await expect(page.getByLabel("Bucket", { exact: true })).toHaveValue("nightbook")
})

test("computers and ways are removed after a question", async ({ page }) => {
  await open(page, "trouble")
  await page.getByRole("button", { name: "Your computers need a look" }).click()
  await expect(page.getByText("iCloud Drive is full.")).toBeVisible()
  await page.getByRole("button", { name: "Stop using iCloud Drive" }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByRole("button", { name: "Stop" }).click()
  await expect(dialog).toContainText("What is there stays, encrypted.")
  await expect(dialog).toContainText("CloudDocs/Nightbook/")
  await dialog.getByRole("button", { name: "Done" }).click()
  await expect(page.getByText("iCloud Drive is full.")).toBeHidden()

  await page.getByRole("button", { name: "Remove MacBook Air" }).click()
  await dialog.getByRole("button", { name: "No, it is gone" }).click()
  await expect(dialog.getByRole("listitem")).toHaveText(["GitHub"])
  await dialog.getByRole("button", { name: "Done" }).click()
  await expect(page.getByRole("button", { name: "Remove MacBook Air" })).toBeHidden()
  await page.getByRole("button", { name: "Stop using GitHub" }).click()
  await expect(dialog).toContainText("It is the only way")
})

test("a computer that could not be added says why, and stays where it was", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/settings/computers")
  const said = { error: "This computer cannot reach GitHub.", help: "Check the connection, then try again." }
  await page.route("**/api/sharing/invite", (route) => route.fulfill({ status: 400, json: said }))
  const add = page.getByRole("button", { name: "Add a computer" })
  await add.click()
  await expect(page.locator("#computers").getByRole("alert")).toContainText(`${said.error}${said.help}`)
  await page.unroute("**/api/sharing/invite")
  await add.click()
  await expect(page.locator(".code")).toBeVisible()
})

test("the recovery words are there also after sharing stopped", async ({ page }) => {
  await open(page, "demo")
  const off = async (sharing: object) => {
    await page.route("**/api/state", async (route) => {
      const response = await route.fetch()
      const state = await response.json()
      await route.fulfill({
        response,
        json: { ...state, sharing: { ...state.sharing, on: false, ...sharing } },
      })
    })
    await page.goto("/#/")
    await page.reload()
    await page.goto("/#/settings/computers")
  }
  await off({ recoverySaved: true })
  await expect(page.getByRole("button", { name: "I lost my other computers" })).toBeVisible()
  await expect(page.getByRole("button", { name: "Show the recovery words" })).toBeVisible()
  await page.unroute("**/api/state")
  await off({ recoverySaved: false })
  await expect(page.getByRole("button", { name: "Show the words" })).toBeVisible()
  await expect(page.getByRole("button", { name: "Show the recovery words" })).toBeHidden()
})

test("who refused a new owner is asked where they shared, not whom to take over from", async ({ page }) => {
  await open(page, "member")
  await page.goto("/#/settings/computers")
  await page.getByRole("button", { name: "That was not me" }).click()
  // Nobody lost a computer.
  await expect(page.getByRole("button", { name: "I lost my other computers" })).toBeHidden()
  await page.getByRole("button", { name: "I have my recovery words" }).click()
  await page.getByRole("textbox", { name: "Recovery words" }).fill(WORDS)
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("heading", { name: "Where did they share?" })).toBeVisible()
  await expect(page.getByRole("button", { name: /A folder/ })).toBeVisible()
})

for (const [stopped, words] of [
  ["twoOwners", true],
  ["copied", true],
  ["removed", false],
  ["leftOut", false],
  ["declined", false],
  ["restored", true],
] as const) {
  test(`recovery words are shown only where they still open the memory: ${stopped}`, async ({ page }) => {
    await open(page, "stopped")
    await page.route("**/api/state", async (route) => {
      const response = await route.fetch()
      const state = await response.json()
      const sharing = { ...state.sharing, stopped, hasWords: words, recoverySaved: true }
      await route.fulfill({ response, json: { ...state, sharing } })
    })
    await page.reload()
    await page.goto("/#/settings/computers")
    // Three ways back, and nobody hears of a computer that is lost or of one to add.
    for (const name of ["I have a code", "I have my recovery words", "Start anew"]) {
      await expect(page.getByRole("button", { name })).toBeVisible()
    }
    for (const name of ["Add a computer", "I lost my other computers", "Bring the memory back"]) {
      await expect(page.getByRole("button", { name })).toBeHidden()
    }
    await expect(page.getByRole("button", { name: "Show the recovery words" })).toHaveCount(words ? 1 : 0)
  })
}

test("an owner whose newest words are only on paper is led to bring the memory back with them", async ({
  page,
}) => {
  await open(page, "demo")
  await page.route("**/api/state", async (route) => {
    const response = await route.fetch()
    const state = await response.json()
    const sharing = { ...state.sharing, hasWords: false, recoverySaved: true }
    await route.fulfill({ response, json: { ...state, sharing } })
  })
  await page.reload()
  await page.goto("/#/settings/computers")
  await expect(page.getByRole("button", { name: "Show the recovery words" })).toBeHidden()
  await page.getByRole("button", { name: "Bring the memory back" }).click()
  await expect(page.getByRole("textbox", { name: "Recovery words" })).toBeVisible()
})

test("a way that fails says so also while there are two lists", async ({ page }) => {
  await open(page, "stopped")
  await page.route("**/api/state", async (route) => {
    const response = await route.fetch()
    const state = await response.json()
    const error = { text: "GitHub does not answer.", help: "Check your connection.", needs: null }
    const way = { id: "way", kind: "git", label: "GitHub", ok: null, by: null, busy: false, only: [], error }
    await route.fulfill({ response, json: { ...state, sharing: { ...state.sharing, routes: [way] } } })
  })
  await page.reload()
  await page.goto("/#/settings/computers")
  await expect(page.getByText("Two computers made different lists")).toBeVisible()
  for (const text of ["GitHub does not answer.", "Check your connection."]) {
    await expect(page.getByText(text)).toBeVisible()
  }
  await expect(page.getByRole("button", { name: "Stop using GitHub" })).toBeVisible()
})

test("after sharing stopped, what is erased goes from this computer, and says no more than that", async ({
  page,
}) => {
  await open(page, "stopped")
  await page.goto(`/#/project/${encodeURIComponent("github.com/maralind/tidemark")}`)
  await page.getByRole("button", { name: "Erase" }).click()
  await expect(page.getByRole("dialog")).toContainText("on this computer.")
  await expect(page.getByRole("dialog")).not.toContainText("all your computers")
})

test("the line about sharing names a computer that nothing came from for days", async ({ page }) => {
  await open(page, "demo")
  const seen = async (...ago: number[]) => {
    await page.unroute("**/api/state")
    await page.route("**/api/state", async (route) => {
      const response = await route.fetch()
      const state = await response.json()
      const [you, one] = state.sharing.computers
      const others = ago.map((days, i) => ({
        ...one,
        id: `one-${i}`,
        name: i ? `Mac mini ${i}` : "Mara’s MacBook Pro",
        seen: you.seen - days * 86_400_000,
      }))
      const sharing = { ...state.sharing, computers: [you, ...others] }
      await route.fulfill({ response, json: { ...state, sharing } })
    })
    await page.reload()
  }
  const line = page.getByRole("button", { name: /computers, shared/ })
  await seen(1)
  await expect(line).toHaveText(/^2 computers, shared [^,]*$/)
  await seen(9, 0)
  await expect(line).toHaveText(/^3 computers, shared .*Nothing from Mara’s MacBook Pro since 8 Jun$/)
  expect(await line.locator("small").evaluate((one) => one.scrollWidth - one.clientWidth)).toBe(0)
  await seen(9, 5, 0)
  await expect(line).toHaveText(/^4 computers, shared .*Nothing from 2 of them for days$/)
})

test("a computer that was added is no answer to who adds the next one", async ({ page }) => {
  await open(page, "demo")
  const json = { role: "owner", stage: "done", numbers: null, other: "Mac mini", stays: [], error: null }
  await page.route("**/api/sharing/pairing", (route) => route.fulfill({ json }))
  await page.goto("/#/add")
  await expect(page.getByRole("button", { name: "Get a code" })).toBeVisible()
  await expect(page.getByRole("heading", { name: "Mac mini is in" })).toBeHidden()
  await page.goto("/#/join")
  await expect(page.getByRole("textbox", { name: "Code" })).toBeVisible()
  await expect(page.getByRole("heading", { name: "This computer is in" })).toBeHidden()
})

test("a code that does not work leaves the box where it was, also after another one worked", async ({
  page,
}) => {
  await open(page, "new")
  const json = { role: "new", stage: "done", numbers: null, other: "Mac mini", stays: [], error: null }
  await page.route("**/api/sharing/pairing", (route) => route.fulfill({ json }))
  await page.goto("/#/join")
  const box = page.getByRole("textbox", { name: "Code" })
  await box.fill("not a code")
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("alert")).toContainText("This is not a whole code.")
  await expect(box).toHaveValue("not a code")
  await expect(page.getByRole("heading", { name: "This computer is in" })).toBeHidden()
})

test("without a new code nobody hears again who came in before", async ({ page }) => {
  await open(page, "demo")
  const json = { role: "owner", stage: "done", numbers: null, other: "Mac mini", stays: [], error: null }
  await page.route("**/api/sharing/pairing", (route) => route.fulfill({ json }))
  const error = "Write down the new recovery words first. Sharing goes on after that."
  await page.route("**/api/sharing/invite", (route) => route.fulfill({ status: 400, json: { error } }))
  await page.goto("/#/add")
  await page.getByRole("button", { name: "Get a code" }).click()
  await expect(page.getByRole("alert")).toContainText(error)
  await expect(page.getByRole("button", { name: "Get a code" })).toBeVisible()
  await expect(page.getByRole("heading", { name: "Mac mini is in" })).toBeHidden()
})

test("another code can be pasted at once, also while the program still stops the old one", async ({
  page,
}) => {
  await open(page, "new")
  const json = { role: "new", stage: "waiting", numbers: null, other: null, stays: [], error: null }
  await page.route("**/api/sharing/pairing", (route) => route.fulfill({ json }))
  await page.goto("/#/join")
  await page.getByRole("button", { name: "Use another code" }).click()
  await expect(page.getByRole("textbox", { name: "Code" })).toHaveValue("")
})

test("without git the address of a repository is not asked for", async ({ page }) => {
  await open(page, "pair")
  await page.route("**/api/sharing", async (route) => {
    const response = await route.fetch()
    const now = await response.json()
    const git = { ready: false, detail: "Git is not installed.", help: "Get it from git-scm.com." }
    const offers = now.offers.map((offer: { kind: string }) =>
      offer.kind === "git" ? { ...offer, ...git } : offer,
    )
    await route.fulfill({ response, json: { ...now, offers } })
  })
  await page.goto("/#/add")
  await expect(page.getByText("Git is not installed. Get it from git-scm.com.")).toBeVisible()
  await expect(page.getByRole("button", { name: /Another git repository/ })).toBeHidden()
})

test("with Tailscale alone, the question before removing says who has to be on", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/settings/computers")
  await page.getByRole("button", { name: "Remove MacBook Air" }).click()
  const dialog = page.getByRole("dialog")
  await expect(dialog).toContainText("Do you still have it?")
  await expect(dialog).not.toContainText("turn it on first")
  await dialog.getByRole("button", { name: "Cancel" }).click()

  await ask(page, "POST", "/api/sharing/routes", { kind: "tailscale" })
  await ask(page, "DELETE", "/api/sharing/routes/route-git")
  await expect(page.getByRole("button", { name: "Stop using GitHub" })).toBeHidden()
  const said = { error: "No other computer answered.", help: "Turn on MacBook Air, then try again." }
  await page.route("**/api/sharing/computers/**", (route) => route.fulfill({ status: 400, json: said }))
  await page.getByRole("button", { name: "Remove MacBook Air" }).click()
  await expect(dialog).toContainText("If you do, turn it on first.")
  await dialog.getByRole("button", { name: "Yes, remove it" }).click()
  await expect(dialog.getByRole("alert")).toContainText(`${said.error}${said.help}`)
  await expect(dialog.getByRole("button", { name: "Yes, remove it" })).toBeEnabled()
})

test("a place that is used already is not added twice", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/way")
  await page.getByRole("button", { name: /GitHub/ }).click()
  await expect(page.getByRole("alert")).toContainText("This is the same place as GitHub.")
  await expect(page.getByRole("alert")).toContainText("Choose another place.")
})

test("the search models show how far they are", async ({ page }) => {
  await open(page, "fresh", { started: true })
  // Nobody has to ask for them.
  await page.goto("/#/settings/search")
  await expect(page.getByRole("switch", { name: "Search by meaning" })).toBeChecked()
  await expect(page.getByText(/\d+ (KB|MB) of 325 MB/)).toBeVisible()
  await expect(page.getByText("Runs on this computer")).toBeVisible({ timeout: 10_000 })
})

test("whoever shared before and joins another memory hears where the old files are", async ({ page }) => {
  await open(page, "demo")
  await page.goto("/#/join")
  await page.getByRole("textbox", { name: "Code" }).fill(CODES.plain)
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: "They are the same" }).click()
  await expect(page.getByRole("heading", { name: "This computer is in" })).toBeVisible()
  await expect(page.getByText("What this computer shared before is still there, encrypted.")).toBeVisible()
  await expect(
    page.getByText("github.com/maralind/nightbook-vault, branches nightbook/7f3a9c21"),
  ).toBeVisible()
})

/** Brings two computers to the three numbers. Answers with the new one. */
async function meet(page: Page, browser: Browser) {
  const newComputer = await (await browser.newContext()).newPage()
  await open(page, "pair")
  await page.goto("/#/add")
  await page.getByRole("button", { name: /GitHub/ }).click()
  const code = (await page.locator(".code").textContent())!.trim()
  await open(newComputer, "new")
  await newComputer.goto("/#/join")
  await newComputer.getByRole("textbox", { name: "Code" }).fill(code)
  await newComputer.getByRole("button", { name: "Continue" }).click()
  for (const computer of [page, newComputer]) {
    await expect(computer.getByRole("heading", { name: "Same three numbers?" })).toBeVisible()
  }
  return newComputer
}

const NOTHING = "Nothing was shared. Make a new code to try again."

test("whoever said yes can still stop while the other computer says nothing", async ({ page, browser }) => {
  const newComputer = await meet(page, browser)
  await page.getByRole("button", { name: "They are the same" }).click()
  await expect(page.getByRole("heading", { name: "Almost there" })).toBeVisible()
  await page.getByRole("button", { name: "Stop" }).click()
  await expect(page.getByText(`Stopped here. ${NOTHING}`)).toBeVisible()
  await expect(newComputer.getByText(`The other computer stopped. ${NOTHING}`)).toBeVisible()
  await page.getByRole("button", { name: "Get a new code" }).click()
  await expect(page.locator(".code")).toBeVisible()
})

test("a new computer that stops after its yes says where it may be listed", async ({ page, browser }) => {
  const newComputer = await meet(page, browser)
  await newComputer.getByRole("button", { name: "They are the same" }).click()
  await newComputer.getByRole("button", { name: "Stop" }).click()
  const listed = "If the other computer lists this one already, remove it there."
  await expect(newComputer.getByText(`Stopped here. ${listed}`)).toBeVisible()
  await expect(page.getByText(`The other computer stopped. ${NOTHING}`)).toBeVisible()
})

const TOO_LATE = {
  owner: {
    said: { error: "Too late, the other computer is added.", help: "Remove it in the list of computers." },
    title: "Mac mini is in",
    next: "Remove Mac mini",
  },
  new: {
    said: { error: "Too late, this computer is added.", help: "Remove it on the owner's computer." },
    title: "This computer is in",
    next: "I lost MacBook Pro",
  },
}
for (const [role, { said, title, next }] of Object.entries(TOO_LATE)) {
  test(`a stop that comes too late says so, also when the computer is in: ${role}`, async ({
    page,
    browser,
  }) => {
    const newComputer = await meet(page, browser)
    const [here, there] = role === "owner" ? [page, newComputer] : [newComputer, page]
    await here.getByRole("button", { name: "They are the same" }).click()
    await expect(here.getByRole("heading", { name: "Almost there" })).toBeVisible()
    await here.route("**/api/sharing/answer", (route) => route.fulfill({ status: 400, json: said }))
    await here.getByRole("button", { name: "Stop" }).click()
    await expect(here.getByRole("alert")).toContainText(said.error)
    await there.getByRole("button", { name: "They are the same" }).click()
    await expect(here.getByRole("heading", { name: title })).toBeVisible()
    await expect(here.getByRole("alert")).toContainText(`${said.error}${said.help}`)
    await here.getByRole("button", { name: "Show the computers" }).click()
    await expect(here.getByRole("button", { name: next })).toBeVisible()
  })
}

test("of two memories the words open, one is picked, and a wrong click leads back", async ({ page }) => {
  await open(page, "stopped")
  await page.goto("/#/lost")
  await page.getByRole("textbox", { name: "Recovery words" }).fill(WORDS)
  await page.getByRole("button", { name: "Continue" }).click()
  await page.getByRole("button", { name: /A folder/ }).click()
  await page.getByRole("button", { name: "Google Drive", exact: true }).click()
  await page.getByRole("button", { name: "1 conversation Mac mini", exact: true }).click()
  await expect(page.getByRole("heading", { name: "1 conversation", exact: true })).toBeVisible()
  await page.getByRole("button", { name: "Back", exact: true }).click()
  await page.getByRole("button", { name: /^500 conversations, 58 notes/ }).click()
  await expect(page.getByText("3 files in Google Drive cannot be read yet.")).toBeVisible()
  await page.getByRole("checkbox", { name: /MacBook Air/ }).check()
  await page.getByRole("button", { name: "Bring it back, and remove MacBook Pro" }).click()
  await page.getByRole("button", { name: "I wrote them down" }).click()
  await expect(page.getByRole("heading", { name: "Your memory is back" })).toBeVisible()
  await expect(page.getByText("What this computer shared before is still there, encrypted.")).toBeVisible()
})

test("after sharing stopped nobody hears that it goes on with the words", async ({ page }) => {
  await open(page, "stopped")
  await expect(page.getByText("The old ones no longer work. Take a pen.")).toBeVisible()
  await page.getByRole("button", { name: "Later" }).click()
  await page.getByRole("button", { name: "Your computers need a look" }).click()
  const computers = page.locator("#computers")
  await expect(computers).toContainText("Two computers made different lists of who shares this memory.")
  await expect(computers).toContainText("Your new recovery words are not written down yet.")
  await expect(computers).not.toContainText("Nothing is shared until they are.")
  await expect(computers.getByRole("button", { name: "Show the words" })).toBeVisible()
  await expect(page.getByText("There is none on Linux.")).toBeVisible()
  await expect(page.getByRole("switch", { name: "Show a small window" })).toHaveCount(0)
  await computers.getByRole("button", { name: "I have my recovery words" }).click()
  await expect(page.getByRole("heading", { name: "Bring your memory back" })).toBeVisible()
})

test("one thing that was left is an it, and all troubles stand together", async ({ page }) => {
  await open(page, "troubles")
  await page.goto("/#/settings/computers")
  const left = page.getByRole("group", {
    name: /^Mac Studio was removed.*: 1 note\. Add it, or delete it\?$/,
  })
  await expect(left.getByRole("button")).toHaveText(["Add it", "Delete it"])
  await expect(page.getByRole("group", { name: /^ThinkPad.*: 1 file\./ })).toContainText(
    "may have written it",
  )
  await expect(page.locator(".attention", { hasText: "12 files in OneDrive" }).locator("p")).toHaveCount(9)
})

test("who stops using the only way in common with another computer hears it before", async ({ page }) => {
  await open(page, "troubles")
  await page.goto("/#/settings/computers")
  const dialog = page.getByRole("dialog")
  await page.getByRole("button", { name: /^Stop using Syncthing/ }).click()
  await expect(dialog).toContainText("This computer and Mac mini have no other way in common.")
  await dialog.getByRole("button", { name: "Cancel" }).click()
  await page.getByRole("button", { name: "Stop using GitHub" }).click()
  await expect(dialog).toContainText("Your other ways go on. Nothing is deleted.")
})

test("of two computers without a way in common, none is there to pass anything on", async ({ page }) => {
  await open(page, "troubles")
  await changed(page, (sharing) => ({ ...sharing, computers: sharing.computers.slice(0, 2) }))
  await page.goto("/#/settings/computers")
  await page.getByRole("button", { name: /^Stop using Syncthing/ }).click()
  const dialog = page.getByRole("dialog")
  await expect(dialog).toContainText("After this they hear nothing new from each other.")
  await expect(dialog).not.toContainText("shares with both")
})

test("a new owner promises no sharing where there is no way to share", async ({ page }) => {
  await open(page, "member")
  await changed(page, (sharing) => ({ ...sharing, on: false, routes: [] }))
  await page.goto("/#/settings/computers")
  const question = page.getByRole("group", { name: /Was that you\?$/ })
  await expect(question).toContainText("you add and remove computers there from now on.")
  await expect(question).not.toContainText("sharing goes on")
})

/** The window hears this of sharing in the place of what the program says. */
async function changed(page: Page, change: (sharing: Sharing) => Partial<Sharing>) {
  for (const path of ["state", "sharing"])
    await page.route(`**/api/${path}`, async (route) => {
      const response = await route.fetch()
      const json = await response.json()
      await route.fulfill({ response, json: { ...json, sharing: change(json.sharing) } })
    })
  await page.reload()
}

test("a computer whose folder is old says so, and each way back works at once", async ({ page }) => {
  await open(page, "restored")
  await page.goto("/#/settings/computers")
  const computers = page.locator("#computers")
  await expect(computers).toContainText(
    "Sharing stopped here, because the folder with its keys does not fit the memory on this computer. Most likely one of them came from an old backup. Everything you had is still here.",
  )
  // The owner's computer gets no code from anybody. What it needs comes first.
  const ways = computers.locator(".actions").last().getByRole("button")
  await expect(ways).toHaveText(["I have my recovery words", "Start anew", "I have a code"])
  // Perhaps nobody ever wrote the words down, so they are still there.
  await computers.getByRole("button", { name: "Show the words" }).click()
  await page.getByRole("button", { name: "Show the words" }).click()
  await expect(page.locator(".recovery-words").getByRole("listitem")).toHaveCount(24)

  await page.goto("/#/settings/computers")
  await computers.getByRole("button", { name: "I have my recovery words" }).click()
  await page.getByRole("textbox", { name: "Recovery words" }).fill(WORDS)
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("heading", { name: "Where did they share?" })).toBeVisible()

  await page.goto("/#/settings/computers")
  await computers.getByRole("button", { name: "I have a code" }).click()
  await expect(page.getByRole("heading", { name: "Paste the code" })).toBeVisible()

  await page.goto("/#/settings/computers")
  await computers.getByRole("button", { name: "Start anew" }).click()
  await page.getByRole("button", { name: /GitHub/ }).click()
  await expect(page.locator(".code")).toBeVisible()
  await expect(
    page.getByText("Delete it only when none of your computers shares there any more:"),
  ).toBeVisible()
  await expect(page.getByText(/^github.com\/maralind\/nightbook-vault/)).toBeVisible()
})

test("a computer that is not the owner's does not begin anew over an old folder", async ({ page }) => {
  await open(page, "restored-member")
  await page.goto("/#/settings/computers")
  await expect(page.locator("#computers").getByRole("button")).toHaveText([
    "I have a code",
    "I have my recovery words",
  ])
})

test("whoever leaves something that cannot be read is asked, and can go on without it", async ({ page }) => {
  const ASKED = "does not answer. What is new there may be missing here."
  await open(page, "troubles")
  await page.goto("/#/settings/computers")
  await page.getByRole("button", { name: /^Stop using nightbook at storage/ }).click()
  const dialog = page.getByRole("dialog")
  await dialog.getByRole("button", { name: "Stop", exact: true }).click()
  await expect(dialog.getByRole("alert")).toContainText(`nightbook at storage.example ${ASKED}`)
  await dialog.getByRole("button", { name: "Try again" }).click()
  await expect(dialog.getByRole("alert")).toContainText(ASKED)
  await dialog.getByRole("button", { name: "Go on anyway" }).click()
  await expect(page.getByRole("button", { name: /^Stop using nightbook at storage/ })).toBeHidden()

  await page.goto("/#/join")
  await page.getByRole("textbox", { name: "Code" }).fill(CODES.unread)
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("alert")).toContainText(`iCloud Drive ${ASKED}`)
  await page.getByRole("button", { name: "Go on anyway" }).click()
  await expect(page.getByRole("heading", { name: "Same three numbers?" })).toBeVisible()
})

test("the owner sees next to the numbers whose place a computer takes, and a no changes nothing", async ({
  page,
}) => {
  await open(page, "troubles")
  await page.goto("/#/add")
  await page.getByRole("button", { name: "Get a code" }).click()
  await expect(page.getByText("This takes the place of Mac mini in your list.")).toBeVisible({
    timeout: 9000,
  })
  await expect(page.getByRole("button", { name: "Yes, both are right" })).toBeVisible()
  await page.getByRole("button", { name: "No", exact: true }).click()
  await expect(page.getByText("You said no, so nothing was shared.")).toBeVisible()
  await page.goto("/#/settings/computers")
  await expect(page.getByRole("button", { name: "Remove Mac mini" })).toBeVisible()
})
