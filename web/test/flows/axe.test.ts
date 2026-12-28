import AxeBuilder from "@axe-core/playwright"
import { expect, type Page } from "@playwright/test"
import { test } from "./test"
import { open } from "./open"
import { SCREENS } from "./screens"

/** Buttons that cannot be pressed now are read too, but axe leaves them out. For it they are like the others. */
const showDisabled = (page: Page, show: boolean) =>
  page.evaluate((show) => {
    if (show) {
      for (const button of document.querySelectorAll<HTMLButtonElement>(
        "button:disabled, [inert] > button",
      )) {
        const { color, backgroundColor } = getComputedStyle(button)
        button.dataset.was = button.disabled ? "disabled" : "inert"
        Object.assign(button.style, { color, backgroundColor, transition: "none" })
        if (button.disabled) button.disabled = false
        else button.parentElement!.inert = false
      }
    } else {
      for (const button of document.querySelectorAll<HTMLButtonElement>("[data-was]")) {
        if (button.dataset.was === "disabled") button.disabled = true
        else button.parentElement!.inert = true
        button.removeAttribute("style")
        delete button.dataset.was
      }
    }
  }, show)

for (const width of [1440, 400]) {
  for (const [name, screen] of Object.entries(SCREENS)) {
    test(`${name}, ${width} pixels, night and paper`, async ({ page }) => {
      await page.emulateMedia({ reducedMotion: "reduce" })
      await page.setViewportSize({ width, height: 900 })
      await open(page, screen.ticket, screen)
      await screen.go?.(page)
      await expect(page.locator("main").first()).toBeAttached()
      for (const colorScheme of ["dark", "light"] as const) {
        await page.emulateMedia({ colorScheme })
        await expect(page.locator("html")).toHaveAttribute("data-theme", colorScheme)
        await showDisabled(page, true)
        const { violations } = await new AxeBuilder({ page }).analyze()
        await showDisabled(page, false)
        expect(
          violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(" | ")}`),
        ).toEqual([])
      }
    })
  }
}
