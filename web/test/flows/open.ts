import { expect, type Page } from "@playwright/test"
import type { Note } from "../../src/api/types"
import { readMap } from "./drawn"

/** Tickets that begin with the first steps. */
const FIRST = ["fresh", "new", "empty", "alone"]

/** Opens the window as `vixi-memory open` does. Every ticket gets a memory of its own. */
export async function open(page: Page, ticket: string, options: { started?: boolean } = {}) {
  await readMap(page)
  await page.goto(`/#ticket=${ticket}`)
  if (ticket === "wrong") return
  await page.waitForFunction(() => sessionStorage.getItem("vixi-memory.token"))
  if (options.started) {
    await ask(page, "POST", "/api/settings", { window: { started: true } })
    await page.reload()
  }
  if (options.started || !FIRST.includes(ticket))
    await expect(page.locator(".map, .tree, .stage .actions").first()).toBeVisible()
}

/** Asks the made-up program for something, past the window. */
export const ask = (page: Page, method: string, path: string, body: object | null = null) =>
  page.evaluate(
    async ([method, path, body]) => {
      const headers = { Authorization: `Bearer ${sessionStorage.getItem("vixi-memory.token")}` }
      return (await fetch(path, { method, headers, body })).json()
    },
    [method, path, body && JSON.stringify(body)] as const,
  )

export const memories = async (page: Page): Promise<Note[]> => (await ask(page, "GET", "/api/map")).notes

/** The memory with this title, as the program has it. */
export async function titled(page: Page, title: string) {
  const found = (await memories(page)).find((note) => note.title === title)
  expect(found, title).toBeDefined()
  return found!
}

export const panel = (page: Page) => page.locator(".panel")
export const field = (page: Page) => page.getByRole("combobox", { name: "Search your memories" })

export async function search(page: Page, words: string) {
  await page.keyboard.press("/")
  await expect(field(page)).toBeFocused()
  await page.keyboard.type(words)
}

/** Opens a memory by its title, through its address. */
export async function openMemory(page: Page, title: string) {
  const { id } = await titled(page, title)
  await page.evaluate((id) => (location.hash = `#/note/${encodeURIComponent(id)}`), id)
  await expect(panel(page).getByRole("heading").first()).toBeVisible()
}

/** Puts the first ones, so many of them, where every answer has them from. */
export async function mustKnow(page: Page, n: number) {
  const notes = (await memories(page)).slice(0, n).map(({ id }) => ({ id, place: ["Me", "Must know"] }))
  await ask(page, "POST", "/api/places", { notes })
  // The window hears of it a moment later, and until then there is no such topic.
  await expect(async () => {
    await openTopic(page, "Me", "Must know")
    await expect(panel(page).getByRole("heading", { name: "Must know" })).toBeVisible({ timeout: 300 })
  }).toPass()
}

export const openTopic = (page: Page, ...place: string[]) =>
  page.evaluate((place) => {
    location.hash = `#/topic/${place.map(encodeURIComponent).join("/")}`
  }, place)
