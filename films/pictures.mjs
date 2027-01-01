// Takes the two pictures of the README from the window as it is built, with the made-up memory of Mara behind it:
// node pictures.mjs

import { spawn } from "node:child_process"
import { mkdirSync } from "node:fs"
import { createRequire } from "node:module"
import { join } from "node:path"

const web = join(import.meta.dirname, "../web")
const pictures = join(import.meta.dirname, "../docs/pictures")
const { chromium } = createRequire(join(web, "package.json"))("@playwright/test")

/** What to cook tonight, in the words that the made-up program needs: it only finds what has two of them. */
const QUESTION = "Mara is vegetarian, allergic"
const port = process.env.PORT ?? "4207"
const address = `http://127.0.0.1:${port}`
const env = { ...process.env, PORT: port, VIXI_MEMORY_CLOCK: "2026-06-17T15:00" }
const demo = spawn(
  process.execPath,
  ["node_modules/vite/bin/vite.js", "preview", "--host", "127.0.0.1", "--strictPort"],
  { cwd: web, env, stdio: ["ignore", "ignore", "inherit"] },
)
const browser = await chromium.launch()

/** Waits until the last thing has come in. */
async function rest(frame) {
  await frame.evaluate(() => document.fonts.ready)
  await frame.waitForTimeout(2500)
}

try {
  for (let i = 0; !(await fetch(address).catch(() => null)); i++) {
    if (i > 100) throw new Error("The window was not served")
    await new Promise((done) => setTimeout(done, 100))
  }
  mkdirSync(pictures, { recursive: true })
  const page = await browser.newPage({
    viewport: { width: 1440, height: 900 },
    deviceScaleFactor: 2,
    colorScheme: "dark",
    locale: "en-US",
  })
  await page.goto(`${address}/#ticket=demo`)
  await rest(page)
  await page.screenshot({ path: join(pictures, "map.png") })

  await page.goto(`${address}/host?calls=none`)
  await page.waitForFunction(() => window.ready)
  await page.evaluate((query) => window.makeCall("recall", { query }), QUESTION)
  await rest(page)
  // Only the card, without the line that the chat puts above it.
  await page.addStyleTag({ content: ".tool { visibility: hidden }" })
  const { x, y, width, height } = await page.frameLocator("iframe").locator(".call-body").boundingBox()
  const room = 20
  const clip = { x: x - room, y: y - room, width: width + 2 * room, height: height + 2 * room }
  await page.screenshot({ path: join(pictures, "card.png"), clip })
} finally {
  await browser.close()
  demo.kill()
}
