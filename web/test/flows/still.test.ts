import { expect, type Page } from "@playwright/test"
import { SCREENS } from "./screens"
import { test } from "./test"
import { open, settled } from "./open"

/** What was scrolled although nobody can scroll it back. */
const scrolled = (page: Page) =>
  page.evaluate(() => {
    const mayScroll = (element: Element) => /auto|scroll/.test(getComputedStyle(element).overflow)
    const moved = [...document.querySelectorAll("*")].filter(
      (element) => (element.scrollTop || element.scrollLeft) && !mayScroll(element),
    )
    const names = moved.map(({ tagName, className, scrollTop }) => `${tagName}.${className}: ${scrollTop}`)
    return scrollX || scrollY ? [...names, `window: ${scrollX}, ${scrollY}`] : names
  })

for (const [name, screen] of Object.entries(SCREENS)) {
  for (const size of [
    { width: 1440, height: 900 },
    { width: 390, height: 844 },
  ]) {
    test(`${name}: the page itself is not scrolled, at ${size.width} pixels`, async ({ page }) => {
      await page.setViewportSize(size)
      await open(page, screen.ticket, screen)
      await screen.go?.(page)
      if (await page.locator(".sky canvas").count()) await settled(page)
      expect(await scrolled(page)).toEqual([])
      const top = page.locator(".top")
      if (await top.isVisible()) {
        const banner = await page.locator(".offline").count()
        const { y } = (await top.boundingBox())!
        expect(y).toBeGreaterThanOrEqual(0)
        if (!banner) expect(y).toBe(0)
        await expect(top).toBeInViewport({ ratio: 1 })
      }
    })
  }
}
