import { expect, type Page } from "@playwright/test"
import { CODES, WORDS } from "../../mock/world"
import { search } from "./open"

const PROJECT = `/#/project/${encodeURIComponent("github.com/maralind/tidemark")}`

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
  "first run": { ticket: "fresh" },
  "connect agents": { ticket: "fresh", go: (page) => page.getByRole("button", { name: "Continue" }).click() },
  "other computers": {
    ticket: "fresh",
    go: async (page) => {
      await page.getByRole("button", { name: "Continue" }).click()
      await page.getByRole("button", { name: "Continue" }).click()
    },
  },
  review: { ticket: "demo" },
  notes: { ticket: "demo", go: (page) => page.getByRole("tab", { name: "Notes" }).click() },
  sessions: { ticket: "demo", go: (page) => page.getByRole("tab", { name: "Conversations" }).click() },
  forgotten: {
    ticket: "demo",
    go: async (page) => {
      await page.getByRole("button", { name: /^Forget: Map tiles/ }).click()
      await page.getByRole("tab", { name: "Notes" }).click()
      await page.locator(".forgotten summary").click()
      await expect(page.locator(".forgotten .row-open").first()).toBeInViewport()
    },
  },
  note: { ticket: "demo", go: (page) => page.getByRole("button", { name: /^Map tiles come from/ }).click() },
  "notes that disagree": {
    ticket: "demo",
    go: (page) => page.getByRole("button", { name: /^Offline charts cover 25/ }).click(),
  },
  "approved by itself": {
    ticket: "demo",
    go: async (page) => {
      await search(page, "last harbour")
      await page.getByRole("button", { name: /opens on the last harbour/ }).click()
      await expect(page.getByText("Approved by itself.")).toBeVisible()
    },
  },
  edit: {
    ticket: "demo",
    go: async (page) => {
      await page.getByRole("button", { name: /^Map tiles come from/ }).click()
      await page.getByRole("button", { name: "Edit" }).click()
    },
  },
  erase: {
    ticket: "demo",
    go: async (page) => {
      await page.getByRole("button", { name: /^Map tiles come from/ }).click()
      await page.getByRole("button", { name: "Erase" }).click()
    },
  },
  project: { ticket: "demo", go: async (page) => void (await page.goto(PROJECT)) },
  subject: { ticket: "demo", go: async (page) => void (await page.goto("/#/subject/You")) },
  conversation: {
    ticket: "demo",
    go: async (page) => {
      await page.getByRole("button", { name: /^Map tiles come from/ }).click()
      await page.getByRole("button", { name: /Open the conversation/ }).click()
      await expect(page.locator(".messages")).toBeVisible()
    },
  },
  results: {
    ticket: "demo",
    go: async (page) => {
      await search(page, "charts")
      await expect(page.locator(".list mark").first()).toBeVisible()
    },
  },
  "nothing relevant": {
    ticket: "demo",
    go: async (page) => {
      await search(page, "dinosaur")
      await page.keyboard.press("Enter")
      await expect(page.getByRole("heading", { name: "Nothing relevant" })).toBeVisible()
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
      await page.getByRole("button", { name: /^500 conversations/ }).click()
      await expect(page.getByText("What is only there does not come back.")).toBeVisible()
    },
  },
  "many troubles": {
    ticket: "troubles",
    go: async (page) => void (await page.goto("/#/settings/computers")),
  },
  "a real memory": { ticket: "odd", go: (page) => page.getByRole("tab", { name: "Notes" }).click() },
  "settings of a real memory": { ticket: "odd", go: async (page) => void (await page.goto("/#/settings")) },
  "a note with code": {
    ticket: "odd",
    go: (page) => page.getByRole("button", { name: /^Runs just release, and checks/ }).click(),
  },
  "a long note": {
    ticket: "odd",
    go: async (page) => {
      await search(page, "The release goes")
      await page.getByRole("button", { name: /^The release goes/ }).click()
    },
  },
  "other chats": { ticket: "odd", go: async (page) => void (await page.goto("/#/project/no%20project")) },
  "a conversation without words": {
    ticket: "odd",
    go: async (page) => {
      await page.getByRole("tab", { name: "Conversations" }).click()
      await page.getByRole("button", { name: /^tidemark \d/ }).click()
      await page.getByRole("button", { name: /^A conversation without words/ }).click()
      await expect(page.locator(".messages")).toBeVisible()
    },
  },
  "a conversation of a program": {
    ticket: "odd",
    go: async (page) => {
      await page.getByRole("tab", { name: "Conversations" }).click()
      await page.getByRole("button", { name: /^tidemark \d/ }).click()
      await page.getByRole("button", { name: /^Check the deployment pipeline/ }).click()
      await expect(page.locator(".messages")).toBeVisible()
    },
  },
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
      await page.route(/api\//, (route) => route.abort())
      await page.getByRole("button", { name: /^Map tiles come from/ }).click()
      await expect(page.locator(".offline")).toBeVisible()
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
