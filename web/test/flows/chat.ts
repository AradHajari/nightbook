import { expect, type FrameLocator, type Page } from "@playwright/test"

type Message = { method: string; params: Record<string, unknown> }
declare global {
  interface Window {
    heard: Message[]
    asleep: boolean
    change: (next: { mode?: string; theme?: string }) => void
  }
}

/** Opens the made-up chat with the window in it. mock/host.html says what it can be asked for. */
export async function openChat(page: Page, asked = ""): Promise<FrameLocator> {
  await page.goto(`/host?${asked}`)
  return page.frameLocator("iframe")
}

export const heard = (page: Page, method: string) =>
  page.evaluate(
    (wanted) => window.heard.filter((message) => message.method === wanted).map(({ params }) => params),
    method,
  )

export const found = (window: FrameLocator) => window.getByRole("option")

/** Opens a memory through the search, as the map cannot be pressed by name. */
export async function openMemory(window: FrameLocator, title: string) {
  await window.getByRole("combobox", { name: "Search your memories" }).fill(title)
  await found(window).filter({ hasText: title }).first().click()
  await expect(window.locator(".panel")).toBeVisible()
}
