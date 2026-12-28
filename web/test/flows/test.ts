import { test as base, type BrowserContext } from "@playwright/test"

/** Moves the clock of every page to where that of the made-up program is. */
const set = (context: BrowserContext, ahead: number) =>
  context.addInitScript((ahead) => {
    const now = Date.now
    window.Date = class extends Date {
      constructor(...given: unknown[]) {
        super(...((given.length ? given : [now() + ahead]) as [number]))
      }
      static now = () => now() + ahead
    } as DateConstructor
  }, ahead)

export const test = base.extend<object, { ahead: number }>({
  ahead: [
    async ({}, use, { project }) => {
      await use(Number(await (await fetch(`${project.use.baseURL}/clock`)).text()) || 0)
    },
    { scope: "worker" },
  ],
  /** Pages of its own that a test asks for have the same clock. */
  browser: [
    async ({ browser, ahead }, use) => {
      const newContext = browser.newContext.bind(browser)
      browser.newContext = async (options) => {
        const context = await newContext(options)
        await set(context, ahead)
        return context
      }
      await use(browser)
    },
    { scope: "worker" },
  ],
  page: async ({ page, ahead }, use) => {
    const install = page.clock.install.bind(page.clock)
    page.clock.install = (options) => install({ time: Date.now() + ahead, ...options })
    await use(page)
    // The window may still ask when a test is over.
    await page.unrouteAll({ behavior: "ignoreErrors" })
  },
})
