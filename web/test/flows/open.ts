import { expect, type FrameLocator, type Page } from "@playwright/test"

/** Opens the window as `nightbook open` does. Every ticket gets a memory of its own. */
export async function open(page: Page, ticket: string, options: { started?: boolean } = {}) {
  await page.goto(`/#ticket=${ticket}`)
  if (ticket !== "wrong") await page.waitForFunction(() => sessionStorage.getItem("nightbook.token"))
  if (options.started) {
    await ask(page, "POST", "/api/settings", { window: { started: true } })
    await page.reload()
  }
  if (ticket === "demo" || ticket === "odd")
    await expect(page.getByText("These disagree").first()).toBeVisible()
  // An empty map is as still as a full one.
  if (ticket === "huge") await expect(page.getByRole("tabpanel")).toHaveText(/^(?!Loading)./)
}

/** Asks the made-up program for something, past the window. */
export const ask = (page: Page, method: string, path: string, body: object | null = null) =>
  page.evaluate(
    async ([method, path, body]) => {
      const headers = { Authorization: `Bearer ${sessionStorage.getItem("nightbook.token")}` }
      return (await fetch(path, { method, headers, body })).json()
    },
    [method, path, body && JSON.stringify(body)] as const,
  )

export const details = (page: Page) => page.getByRole("region", { name: /Note|Project|Subject|Conversation/ })

export async function search(page: Page, words: string) {
  await page.keyboard.press("/")
  await expect(page.getByRole("textbox", { name: "Search" })).toBeFocused()
  await page.keyboard.type(words)
}

/** Waits until the map has stopped moving, by asking for two pictures that are the same. */
export async function settled(page: Page | FrameLocator) {
  let before = ""
  await expect
    .poll(async () => {
      const now = await page
        .locator(".sky canvas")
        .evaluate((canvas: HTMLCanvasElement) => canvas.toDataURL())
      const same = now === before
      before = now
      return same
    })
    .toBe(true)
}
