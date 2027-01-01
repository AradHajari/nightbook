import { expect, type Page } from "@playwright/test"
import { SCREENS } from "./screens"
import { test } from "./test"
import { settled } from "./drawn"
import { open } from "./open"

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
      if (await page.locator(".map canvas").count()) await settled(page)
      expect(await scrolled(page)).toEqual([])
    })
  }
}
