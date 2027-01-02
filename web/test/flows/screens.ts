import { expect, type Page } from "@playwright/test"
import { CODES, WORDS } from "../../mock/world"
import { ask, memories, mustKnow, openMemory, openTopic, panel, search, titled } from "./open"

export async function join(page: Page, code: string) {
  await page.goto("/#/join")
  await page.getByRole("textbox", { name: "Code" }).fill(code)
  await page.getByRole("button", { name: "Continue" }).click()
  await expect(page.getByRole("alert")).toBeVisible()
}

type Screen = { ticket: string; started?: boolean; go?: (page: Page) => Promise<void> }

/** Every screen, and how a person gets there. */
export const SCREENS: Record<string, Screen> = {
  door: { ticket: "wrong" },
  "connect agents": { ticket: "fresh" },
  "no app that it knows": { ticket: "alone" },
  "other computers": {
    ticket: "fresh",
    go: (page) => page.getByRole("button", { name: "Continue" }).click(),
  },
  "nothing saved": { ticket: "empty", started: true },
  "no agent": { ticket: "fresh", started: true },
  map: { ticket: "demo" },
  "a large map": { ticket: "1000", started: true },
  section: { ticket: "demo", go: (page) => openTopic(page, "Projects") },
  topic: { ticket: "demo", go: (page) => openTopic(page, "Projects", "Tidemark") },
  "must know": { ticket: "demo", go: (page) => mustKnow(page, 13) },
  unsorted: { ticket: "demo", go: (page) => openTopic(page, "Unsorted") },
  rename: {
    ticket: "demo",
    go: async (page) => {
      await openTopic(page, "Projects", "Tidemark")
      await panel(page).getByRole("button", { name: "Rename" }).click()
      await page.keyboard.type("Kettle")
      await expect(panel(page)).toContainText("The two become one.")
    },
  },
  memory: { ticket: "demo", go: (page) => openMemory(page, "Uses pnpm in every project") },
  "a memory of the odd ones": {
    ticket: "odd",
    go: async (page) => {
      await openTopic(page, "Projects")
      await search(page, "just release")
      await page.keyboard.press("Enter")
      await expect(panel(page).locator("code").first()).toBeVisible()
    },
  },
  "memories that disagree": {
    ticket: "demo",
    go: async (page) => {
      await openMemory(page, "Offline charts reach 25 kilometres")
      await expect(panel(page)).toContainText("Which one is right?")
    },
  },
  edit: {
    ticket: "demo",
    go: async (page) => {
      await openMemory(page, "Uses pnpm in every project")
      await panel(page).getByRole("button", { name: "Edit" }).click()
      await panel(page).getByRole("combobox", { name: "Place" }).click()
    },
  },
  move: {
    ticket: "demo",
    go: async (page) => {
      await openMemory(page, "Uses pnpm in every project")
      await panel(page).getByRole("button", { name: "Move" }).click()
      await page.keyboard.type("garden")
    },
  },
  check: {
    ticket: "demo",
    go: async (page) => {
      await page.getByRole("button", { name: /to check$/ }).click()
      await expect(panel(page)).toContainText("1 of")
    },
  },
  "check many": {
    ticket: "brought",
    started: true,
    go: async (page) => {
      await page.getByRole("button", { name: /to check$/ }).click()
      await expect(panel(page).getByRole("button", { name: /are right$/ })).toBeVisible()
    },
  },
  "just forgotten": {
    ticket: "demo",
    go: async (page) => {
      await openMemory(page, "Uses pnpm in every project")
      await panel(page).getByRole("button", { name: "Forget" }).click()
      await expect(page.locator(".toast")).toBeVisible()
    },
  },
  results: {
    ticket: "demo",
    go: async (page) => {
      await search(page, "charts")
      await expect(page.getByRole("option").first()).toBeVisible()
    },
  },
  "nothing found": {
    ticket: "demo",
    go: async (page) => {
      await search(page, "dinosaur")
      await expect(page.locator(".results").getByText("Nothing saved about this.")).toBeVisible()
    },
  },
  list: {
    ticket: "demo",
    go: async (page) => {
      const button = page.getByRole("button", { name: "Show as a list" })
      if (await button.isVisible()) await button.click()
      await expect(page.getByRole("tree")).toBeVisible()
    },
  },
  "a plan": { ticket: "plan", go: openPlan },
  "a plan, as it is": {
    ticket: "plan",
    go: async (page) => {
      await openPlan(page)
      await page.getByRole("radio", { name: /Before/ }).check({ force: true })
      await page.getByRole("switch", { name: "Wind in knots" }).click()
    },
  },
  "a plan for one memory": { ticket: "small-plan", go: openPlan },
  "a plan of every kind": {
    ticket: "demo",
    go: async (page) => {
      await ask(page, "POST", "/api/tool", { name: "rearrange", arguments: await everyKind(page) })
      await openPlan(page)
      await page.locator(".fold").click()
    },
  },
  "a plan that was refused": {
    ticket: "plan",
    go: async (page) => {
      await openPlan(page)
      await page.keyboard.press("r")
      await expect(page.locator(".became")).toContainText("You refused this.")
    },
  },
  "a large plan": { ticket: "large-plan", go: openPlan },
  "a plan that is done": {
    ticket: "plan",
    go: async (page) => {
      await openPlan(page)
      await page.keyboard.press("y")
      await expect(page.getByRole("button", { name: "Undo" })).toBeVisible()
    },
  },
  "a plan that is outdated": {
    ticket: "small-plan",
    go: async (page) => {
      const { id } = await titled(page, "Wind in metres per second")
      await openPlan(page)
      await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
      await page.reload()
      await expect(page.locator(".became")).toContainText("cannot be done any more")
    },
  },
  checkpoints: { ticket: "demo", go: async (page) => void (await page.goto("/#/checkpoints")) },
  "a checkpoint": { ticket: "demo", go: openCheckpoint },
  "past chats": {
    ticket: "demo",
    go: async (page) => {
      await page.goto("/#/chats")
      await page.getByRole("searchbox").fill("offline")
      const found = page.getByRole("list", { name: "Found in past chats" })
      await found.getByRole("button").first().click()
    },
  },
  "forgotten memories": {
    ticket: "demo",
    go: async (page) => {
      const { id } = await titled(page, "Coffee without milk")
      await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: true }] })
      await page.goto("/#/forgotten")
      await expect(page.getByText("Coffee without milk", { exact: true })).toBeVisible()
    },
  },
  erase: {
    ticket: "demo",
    go: async (page) => {
      await page.goto("/#/chats")
      await page.getByRole("listitem").getByRole("button").first().click()
      await page.getByRole("button", { name: "Erase for good" }).click()
      await expect(page.getByRole("dialog")).toContainText("This cannot be undone.")
    },
  },
  help: { ticket: "demo", go: (page) => page.keyboard.press("?") },
  settings: { ticket: "trouble", go: (page) => page.getByRole("button", { name: "Settings" }).click() },
  ways: {
    ticket: "fresh",
    started: true,
    go: async (page) => {
      await page.goto("/#/add")
      await page.getByRole("button", { name: /A bucket/ }).click()
    },
  },
  "another folder": {
    ticket: "pair",
    go: async (page) => {
      await page.goto("/#/add")
      await page.getByRole("button", { name: /A folder/ }).click()
      await page.getByRole("button", { name: "Another folder" }).click()
    },
  },
  code: {
    ticket: "demo",
    go: async (page) => {
      await page.goto("/#/add")
      await page.getByRole("button", { name: "Get a code" }).click()
      await expect(page.locator(".code")).toBeVisible()
    },
  },
  numbers: {
    ticket: "demo",
    go: async (page) => {
      await page.goto("/#/add")
      await page.getByRole("button", { name: "Get a code" }).click()
      await expect(page.locator(".numbers")).toBeVisible({ timeout: 9000 })
    },
  },
  "paste a code": { ticket: "new", go: async (page) => void (await page.goto("/#/join")) },
  "a folder is asked for": { ticket: "new", go: (page) => join(page, CODES.folder) },
  "a key is asked for": { ticket: "new", go: (page) => join(page, CODES.bucket) },
  "lost computers": { ticket: "new", go: async (page) => void (await page.goto("/#/lost")) },
  "where they shared": {
    ticket: "new",
    go: async (page) => {
      await page.goto("/#/lost")
      await page.getByRole("textbox", { name: "Recovery words" }).fill(WORDS)
      await page.getByRole("button", { name: "Continue" }).click()
      await expect(page.getByRole("button", { name: /GitHub/ })).toBeVisible()
    },
  },
  "what the words open": { ticket: "new", go: lookForMemory },
  "new recovery words": {
    ticket: "new",
    go: async (page) => {
      await lookForMemory(page)
      await page.getByRole("checkbox", { name: "None of them" }).check()
      await page.getByRole("button", { name: "Bring it back" }).click()
      await expect(page.locator(".recovery-words")).toBeVisible()
    },
  },
  "another computer took over": {
    ticket: "member",
    go: async (page) => void (await page.goto("/#/settings/computers")),
  },
  "a stranger took over": {
    ticket: "stranger",
    go: async (page) => void (await page.goto("/#/settings/computers")),
  },
  "sharing stopped": {
    ticket: "stopped",
    go: async (page) => void (await page.goto("/#/settings/computers")),
  },
  "a folder from a backup": {
    ticket: "restored",
    go: async (page) => void (await page.goto("/#/settings/computers")),
  },
  "few ways": {
    ticket: "stopped",
    go: async (page) => {
      await page.goto("/#/add")
      await page.getByRole("button", { name: /A folder/ }).click()
    },
  },
  "two memories": { ticket: "stopped", go: (page) => lookForTwo(page) },
  "a memory with gaps": {
    ticket: "stopped",
    go: async (page) => {
      await lookForTwo(page)
      await page.getByRole("button", { name: /500 past chats/ }).click()
      await expect(page.getByText("What is only there does not come back.")).toBeVisible()
    },
  },
  "many troubles": {
    ticket: "troubles",
    go: async (page) => void (await page.goto("/#/settings/computers")),
  },
  "settings of a real memory": { ticket: "odd", go: async (page) => void (await page.goto("/#/settings")) },
  "removing a computer": {
    ticket: "trouble",
    go: async (page) => {
      await page.goto("/#/settings/computers")
      await page.getByRole("button", { name: "Remove MacBook Air" }).click()
      await page.getByRole("button", { name: "No, it is gone" }).click()
      await expect(page.getByRole("heading", { name: "MacBook Air is removed" })).toBeVisible()
    },
  },
  "recovery words": {
    ticket: "demo",
    go: async (page) => {
      await page.goto("/#/recovery")
      await page.getByRole("button", { name: "Show the words" }).click()
      await expect(page.locator(".recovery-words")).toBeVisible()
    },
  },
  failed: { ticket: "broken" },
  "a damaged file": { ticket: "broken", go: async (page) => void (await page.goto("/#/settings/kept")) },
  "not running": {
    ticket: "demo",
    go: async (page) => {
      const { id } = await titled(page, "Uses pnpm in every project")
      await page.route(/api\//, (route) => route.abort())
      await page.evaluate((id) => (location.hash = `#/note/${id}`), id)
      await expect(page.locator(".news")).toContainText("Vixi Memory is not running.")
    },
  },
  "adding failed": {
    ticket: "demo",
    go: async (page) => {
      const json = {
        error: "This computer cannot reach GitHub.",
        help: "Check the connection, then try again.",
      }
      await page.route("**/api/sharing/pairing", (route) => route.fulfill({ status: 500, json }))
      await page.goto("/#/add")
      await expect(page.getByRole("alert")).toBeVisible()
    },
  },
}

/** Each thing that a plan can do, and a few more moves than are named one by one. */
async function everyKind(page: Page) {
  const all = await memories(page)
  const id = (title: string) => all.find((note) => note.title === title)!.id
  const waiting = all.filter(({ confirmed, conflictsWith }) => !confirmed && !conflictsWith.length)
  const moves = ["Vegetarian", "Coffee without milk"].map(id).concat(waiting.slice(0, 3).map(({ id }) => id))
  return {
    why: "Habits have a place of their own",
    topics: [{ from: "Projects/Greenhouse", to: "Projects/Glasshouse" }],
    changes: [
      ...moves.map((id) => ({ from: [id], to: [{ place: "Me/Habits" }] })),
      {
        from: [id("Works fully offline"), id("Works with no signal at all")],
        to: [{ title: "Works without a connection", text: "Tidemark works without a connection." }],
      },
      {
        from: [id("Uses pnpm in every project")],
        to: [
          {
            title: "pnpm, not npm",
            text: "Uses pnpm in every project, and never npm.",
            place: "How I work/Tools",
          },
          { title: "Lockfiles are read", text: "A lockfile is read before it goes in.", place: "Work" },
        ],
      },
      { from: [id("Noor reviews the design")], to: [{ about: ["Tidemark", "Anchor alarm"] }] },
      { from: [id("Config is TOML")], to: [{ title: "TOML for all that is set by hand" }] },
      { from: [id("Version 3 ships before 1 May")], to: [] },
      {
        from: [],
        to: [{ title: "No calls on Fridays", text: "There are no calls on Fridays.", place: "Work" }],
      },
    ],
  }
}

export async function openPlan(page: Page) {
  await page.getByRole("button", { name: "1 plan" }).click()
  await expect(page.locator(".change").first()).toBeVisible()
}

export async function openCheckpoint(page: Page) {
  await page.goto("/#/checkpoints")
  await page.getByRole("button", { name: /Watch app goes into Tidemark/ }).click()
  await expect(page.locator(".change").first()).toBeVisible()
}

async function giveWords(page: Page) {
  await page.goto("/#/lost")
  await page.getByRole("textbox", { name: "Recovery words" }).fill(WORDS)
  await page.getByRole("button", { name: "Continue" }).click()
}

async function lookForTwo(page: Page) {
  await giveWords(page)
  await page.getByRole("button", { name: /A folder/ }).click()
  await page.getByRole("button", { name: "OneDrive", exact: true }).click()
  await expect(page.getByRole("heading", { name: "Which memory is it?" })).toBeVisible()
}

async function lookForMemory(page: Page) {
  await giveWords(page)
  await page.getByRole("button", { name: /GitHub/ }).click()
  await expect(page.getByRole("button", { name: "Bring it back" })).toBeVisible()
}
