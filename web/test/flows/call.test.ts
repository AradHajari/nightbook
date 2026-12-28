import AxeBuilder from "@axe-core/playwright"
import { expect, type Frame, type Page } from "@playwright/test"
import { test } from "./test"
import { heard } from "./chat"
import { readMap } from "./drawn"

type Asked = Record<string, unknown>
type Given = { result?: unknown; old?: boolean }
type Did = { notes: string[]; sessions: string[] }
declare global {
  interface Window {
    ready: boolean
    framesDrawn: number
    ask: (method: string, path: string, body?: unknown) => Promise<any>
    makeCall: (name: string, asks: Asked, given?: Given) => Promise<any>
    finish: (result: unknown) => void
  }
}

/** The made-up chat, before the agent has done anything. */
async function openCalls(page: Page, asked = "") {
  await page.addInitScript(() => {
    window.framesDrawn = 0
    const ask = window.requestAnimationFrame.bind(window)
    window.requestAnimationFrame = (draw) =>
      ask((now) => {
        window.framesDrawn++
        draw(now)
      })
  })
  await page.goto(`/host?calls=none&${asked}`)
  await page.waitForFunction(() => window.ready)
}

const call = (page: Page, name: string, asks: Asked, given: Given = {}): Promise<Did> =>
  page.evaluate(([name, asks, given]) => window.makeCall(name, asks, given), [name, asks, given] as const)
const change = (page: Page, path: string, body: Asked) =>
  page.evaluate(([path, body]) => window.ask("POST", path, body), [path, body] as const)

const card = (page: Page, n = 0) => page.frameLocator("iframe").nth(n).locator(".call")
const steps = (page: Page, n = 0) => card(page, n).getByRole("group")
const words = (page: Page, n = 0) => card(page, n).locator(".call-words")
const cards = (page: Page) => page.frames().filter((frame) => frame !== page.mainFrame())
const framesDrawn = async (all: Frame[]) =>
  (await Promise.all(all.map((frame) => frame.evaluate(() => window.framesDrawn)))).reduce((a, b) => a + b, 0)

const CHARTS = { query: "What did we decide about offline charts?" }
const COAST = "Offline charts cover the whole coast, in lower detail."
const HARBOUR = "Offline charts cover 25 kilometres around a harbour."
const BOAT = { text: "Jonas keeps his boat at berth 14.", about: ["Jonas"], scope: "everywhere" }

test("a search says what was asked while it runs, and then what was found", async ({ page }) => {
  await openCalls(page)
  await page.evaluate(async (asks) => {
    const { finish } = await window.makeCall("recall", asks, { result: null })
    window.finish = finish
  }, CHARTS)
  await expect(words(page)).toHaveText("What did we decide about offline charts?Searching")
  await expect(card(page).locator(".call-looking[data-searching]")).toBeAttached()
  await expect(page.locator("iframe")).toHaveCSS("height", "156px")

  await page.evaluate(async (asks) => {
    window.finish(await window.ask("POST", "/api/tool", { name: "recall", arguments: asks }))
  }, CHARTS)
  await expect(words(page)).toHaveText(`${COAST}2 notes, 5 conversations`)
  await expect(card(page).getByRole("button", { name: "Open the map" })).toHaveAttribute(
    "title",
    CHARTS.query,
  )
  await expect(card(page).locator(".call-looking[data-searching]")).toHaveCount(0)
  await expect(card(page).locator(".fan li button")).toHaveCount(3)
  await expect(steps(page)).toHaveText("1 of 7 found")
  // The card reads what it shows and nothing else, and holds no connection.
  expect(await heard(page, "resources/read")).toEqual([
    { uri: expect.stringMatching(/^ui:\/\/nightbook\/api\/around\?ids=/) },
  ])
})

test("a name says its whole sentence, and a click opens the map there, in the card", async ({ page }) => {
  await openCalls(page)
  await call(page, "recall", CHARTS)
  const row = card(page).getByRole("button", { name: /\b25\b/ })
  await row.hover()
  await expect(words(page)).toHaveText(`${HARBOUR}Notetidemarkanother note disagrees`)
  await expect(page.locator("iframe")).toHaveCSS("height", "156px")
  await page.mouse.move(5, 5)
  await expect(words(page)).toContainText(COAST)

  await row.click()
  const map = card(page).getByRole("application", { name: /^Map/ })
  await expect(map).toBeVisible()
  await expect(page.locator("iframe")).toHaveCSS("height", "468px")
  await expect(words(page)).toContainText(HARBOUR)
  // The whole map is one step back, and the card as it was another one.
  await map.focus()
  await page.keyboard.press("Escape")
  await expect(words(page)).toHaveText("tidemark14 notes142 conversations")
  await expect(card(page).getByRole("button", { name: "Closer" })).toBeVisible()
  await page.keyboard.press("Escape")
  await expect(card(page).locator(".fan")).toBeVisible()
  await expect(page.locator("iframe")).toHaveCSS("height", "156px")
  expect(await heard(page, "ui/request-display-mode")).toEqual([])
})

test("the arrows lead to every note and conversation, and around", async ({ page }) => {
  await openCalls(page)
  const text = "The harbour master answers on channel 12."
  await call(page, "remember", { text, about: [], scope: "project" })
  const read = card(page).locator(".fan [data-read]")
  await expect(steps(page)).toHaveText("14 nearby")
  const [names, height] = [
    new Set<string>(),
    await page.locator("iframe").evaluate((frame) => frame.clientHeight),
  ]
  for (let n = 1; n <= 14; n++) {
    await card(page).getByRole("button", { name: "Next" }).click()
    await expect(steps(page)).toHaveText(`${n} of 14 nearby`)
    await expect(read).toBeInViewport()
    names.add((await read.getAttribute("aria-description"))!)
    // The arrows stay under the pointer.
    await expect(page.locator("iframe")).toHaveCSS("height", `${height}px`)
  }
  expect(names.size).toBe(14)
  expect(names).not.toContain(text)
  await card(page).getByRole("button", { name: "Next" }).click()
  await expect(read).toHaveAttribute("aria-description", text)
  await card(page).getByRole("button", { name: "Previous" }).click()
  await expect(steps(page)).toHaveText("14 of 14 nearby")

  // The map knows as many of them.
  await card(page).click({ position: { x: 60, y: 30 } })
  const map = card(page).getByRole("application", { name: /^Map/ })
  // It is there before it is known what is on it.
  await expect(map).toHaveAttribute("tabindex", "0")
  await map.press("Escape")
  await expect(words(page)).toHaveText("tidemark15 notes142 conversations")
})

for (const width of [728, 358]) {
  test(`the open map leads to all of them too, in a card of ${width} pixels`, async ({ page }) => {
    await openCalls(page, `width=${width + 32}`)
    await call(page, "recall", CHARTS)
    await card(page).click({ position: { x: 60, y: 30 } })
    await expect(card(page).getByRole("application", { name: /^Map/ })).toBeVisible()
    const said = new Set([await words(page).locator(".call-main").innerText()])
    for (let n = 2; n <= 19; n++) {
      await card(page).getByRole("button", { name: "Next" }).click()
      await expect(steps(page)).toHaveText(n <= 7 ? `${n} of 7 found` : `${n - 7} of 12 nearby`)
      said.add(await words(page).locator(".call-main").innerText())
    }
    expect(said.size).toBe(19)
    await card(page).getByRole("button", { name: "Next" }).click()
    await expect(words(page)).toContainText(COAST)
    await card(page).getByRole("button", { name: "Previous" }).click()
    // The card goes on where the map was.
    const last = await words(page).locator(".call-main").innerText()
    await card(page).getByRole("button", { name: "Close" }).click()
    await page.mouse.move(5, 5)
    await expect(steps(page)).toHaveText("12 of 12 nearby")
    await expect(words(page)).toContainText(last)
  })
}

test("the last row of the open map brings the next ones, and then the first ones again", async ({ page }) => {
  await readMap(page)
  await page.emulateMedia({ reducedMotion: "reduce" })
  await openCalls(page, "width=390")
  await call(page, "recall", CHARTS)
  await card(page).click({ position: { x: 60, y: 30 } })
  const map = card(page).locator("canvas")
  const drawn = () => map.evaluate(() => window.pictures.at(-1)!.names)
  const last = async () => (await drawn()).find(({ text }) => /^and \d+ more$|^back to/.test(text))
  const seen = new Set<string>()
  const steps: string[] = []
  while (!steps.at(-1)?.startsWith("back")) {
    await expect.poll(async () => (await last())?.text ?? steps.at(-1)).not.toBe(steps.at(-1))
    for (const { text } of await drawn()) seen.add(text)
    const { x, y, text } = (await last())!
    steps.push(text)
    await map.click({ position: { x: x + 10, y } })
  }
  // The project, everything that hangs on it, and what the last row said. In another row a name may be cut elsewhere.
  expect(seen.size).toBeGreaterThanOrEqual(1 + 19 + steps.length)
  await expect.poll(async () => (await last())?.text).toBe(steps[0])
})

test("a map that is opened at the end of the chat comes into view", async ({ page }) => {
  await page.setViewportSize({ width: 900, height: 700 })
  await openCalls(page)
  for (let n = 0; n < 4; n++) await call(page, "recall", CHARTS)
  const frame = page.locator("iframe").last()
  await frame.scrollIntoViewIfNeeded()
  await card(page, 3).click({ position: { x: 60, y: 30 } })
  await expect(card(page, 3).getByRole("application", { name: /^Map/ })).toBeVisible()
  await expect(frame).toBeInViewport({ ratio: 1 })
})

for (const width of [760, 390]) {
  test(`no name reaches the sign in the corner of a card, at ${width} pixels`, async ({ page }) => {
    await openCalls(page, `width=${width}`)
    await call(page, "remember", {
      ...BOAT,
      text: "The harbour master of Marstrand answers on channel 12 until six.",
    })
    const row = (await card(page).locator(".fan li button").first().boundingBox())!
    const sign = (await card(page).locator(".call-body > .icon").boundingBox())!
    expect(row.x + row.width <= sign.x || row.y >= sign.y + sign.height).toBe(true)
  })
}

test("no line runs through the name of the place", async ({ page }) => {
  await openCalls(page, "ticket=odd")
  await call(page, "recall", { query: "What does the printer need?" })
  await expect(card(page).locator(".fan-hub b")).toHaveText("Other chats")
  await expect(card(page).locator(".fan-line")).toHaveCount(3)
  const clear = await card(page).evaluate((card) => {
    const name = card.querySelector(".fan-hub .shortened")!.getBoundingClientRect()
    const { x, y } = card.querySelector(".fan svg")!.getBoundingClientRect()
    const places = [...card.querySelectorAll<SVGPathElement>(".fan-line")].flatMap((line) =>
      Array.from({ length: 60 }, (_, i) => line.getPointAtLength((line.getTotalLength() * i) / 59)),
    )
    const away = places.map((at) => {
      const [left, top] = [x + at.x, y + at.y]
      const beside = Math.max(name.left - left, 0, left - name.right)
      return Math.hypot(beside, Math.max(name.top - top, 0, top - name.bottom))
    })
    return Math.min(...away)
  })
  expect(clear).toBeGreaterThan(1)
})

test("a new card with one note stays at it", async ({ page }) => {
  await page.clock.install()
  await openCalls(page)
  await call(page, "remember", BOAT)
  await expect(words(page)).toContainText(BOAT.text)
  await page.clock.fastForward(20_000)
  await expect(words(page)).toContainText(BOAT.text)
  await expect(steps(page)).toHaveText(/^\d+ nearby$/)
})

test("a new card shows by itself what was found, once", async ({ page }) => {
  await page.clock.install()
  await openCalls(page)
  await call(page, "recall", CHARTS)
  await expect(steps(page)).toHaveText("1 of 7 found")
  await page.clock.fastForward(4100)
  await expect(steps(page)).toHaveText("2 of 7 found")
  await expect(words(page)).toHaveText(`${HARBOUR}Notetidemarkanother note disagrees`)
  // It waits for who reads.
  await card(page).hover({ position: { x: 60, y: 30 } })
  await page.clock.fastForward(20_000)
  await expect(steps(page)).toHaveText("2 of 7 found")
  await page.mouse.move(5, 5)
  for (let n = 3; n <= 7; n++) {
    await page.clock.fastForward(4100)
    await expect(steps(page)).toHaveText(`${n} of 7 found`)
  }
  await page.clock.fastForward(4100)
  await expect(steps(page)).toHaveText("1 of 7 found")
  await expect(words(page)).toContainText(COAST)
  await page.clock.fastForward(20_000)
  await expect(steps(page)).toHaveText("1 of 7 found")

  // Who takes the arrows has them.
  await call(page, "recall", CHARTS)
  await card(page, 1).getByRole("button", { name: "Next" }).click()
  await page.mouse.move(5, 5)
  await page.clock.fastForward(20_000)
  await expect(steps(page, 1)).toHaveText("2 of 7 found")
})

test("the open map leads to the window, at what was chosen", async ({ page }) => {
  await openCalls(page)
  await call(page, "remember", BOAT)
  await card(page).click({ position: { x: 60, y: 30 } })
  await card(page).getByRole("button", { name: "Open in Nightbook" }).click()
  const window = page.frameLocator("iframe")
  await expect(window.getByRole("region", { name: "Note" })).toContainText("Jonas keeps his boat")
  expect(await heard(page, "ui/request-display-mode")).toEqual([{ mode: "fullscreen" }])

  await page.getByRole("button", { name: "Leave" }).click()
  await expect(card(page)).toBeVisible()
})

test("everything in a card is reached with the keyboard", async ({ page }) => {
  await openCalls(page)
  await call(page, "recall", CHARTS)
  await expect(card(page).locator(".fan li button")).toHaveCount(3)
  await card(page).locator(".call-open").focus()
  await page.keyboard.press("Tab")
  await expect(words(page)).toContainText(COAST)
  await page.keyboard.press("Tab")
  await expect(words(page)).toHaveText(`${HARBOUR}Notetidemarkanother note disagrees`)
  await page.keyboard.press("Enter")
  await expect(card(page).getByRole("application", { name: /^Map/ })).toBeVisible()
  await card(page).getByRole("button", { name: "Close", exact: true }).press("Enter")
  await expect(card(page).locator(".call-open")).toBeFocused()
})

test("the arrows of a card have room for a finger", async ({ browser }) => {
  const phone = await browser.newContext({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  })
  const page = await phone.newPage()
  await openCalls(page)
  await call(page, "recall", CHARTS)
  for (const name of ["Previous", "Next"]) {
    const room = await steps(page)
      .getByRole("button", { name })
      .evaluate((arrow) => {
        const { width, height } = getComputedStyle(arrow, "::before")
        return [width, height]
      })
    expect(room).toEqual(["44px", "44px"])
  }

  // The words that are buttons look like it without a pointer, and have the same room.
  await openCalls(page, "write")
  await call(page, "remember", BOAT)
  const looks = await card(page)
    .getByRole("button", { name: "Approve", exact: true })
    .evaluate((button) => [
      getComputedStyle(button).textDecorationLine,
      getComputedStyle(button, "::after").height,
    ])
  expect(looks).toEqual(["underline", "44px"])
  await phone.close()
})

test("an old card says how things are now", async ({ page }) => {
  await openCalls(page)
  const PROJECT = "github.com/maralind/tidemark"
  const save = (text: string) =>
    call(page, "remember", { text, about: [], scope: "project" }, { old: true }).then(({ notes }) => notes[0])
  const confirmed = await save("The harbour master answers on channel 12.")
  const replaced = await save("The harbour master answers on channel 9.")
  const erased = await save("The door code of the club house is 4711.")
  await expect(words(page, 2)).toContainText("4711")
  await change(page, "/api/marks", { marks: [{ id: confirmed, field: "confirmed", on: true }] })
  await change(page, "/api/erase", { id: erased, notes: false })
  const newer = { text: "The harbour master answers on channel 16.", about: [], project: PROJECT }
  await change(page, "/api/notes", { ...newer, replaces: replaced })

  // Nobody tells them, so they ask by themselves soon after.
  await expect(words(page, 0)).toContainText("Rememberedtidemarkapproved", { timeout: 8000 })
  await expect(words(page, 1)).toContainText("channel 16")
  await expect(words(page, 1)).toContainText("Replaced by this newer note")
  await expect(words(page, 2)).toHaveText("This note is goneErased or forgotten since")
  await expect(card(page, 2)).not.toContainText("4711")
})

test("something forgotten can come back", async ({ page }) => {
  await openCalls(page)
  const { hits } = await page.evaluate(() => window.ask("GET", "/api/search?q=map+tiles&typing=true"))
  await call(page, "forget", { id: hits[0].id })
  await expect(words(page)).toHaveText("ForgottenUndo in Nightbook")
  await expect(page.locator("iframe")).toHaveCSS("height", "80px")
  await card(page).getByRole("button", { name: "Open Nightbook" }).click()
  await expect.poll(() => heard(page, "ui/request-display-mode")).toEqual([{ mode: "fullscreen" }])
  await page.getByRole("button", { name: "Leave" }).click()

  await change(page, "/api/marks", { marks: [{ id: hits[0].id, field: "hidden", on: false }] })
  await call(
    page,
    "forget",
    { id: hits[0].id },
    { result: { content: [{ type: "text", text: "Forgotten." }] } },
  )
  await expect(words(page, 1)).toHaveText(/^Map tiles come from.*Forgotten, then brought back$/)
})

test("an agent does not forget what the person approved", async ({ page }) => {
  await openCalls(page)
  const { hits } = await page.evaluate(() => window.ask("GET", "/api/search?q=launchpad&typing=true"))
  const id = hits[0].id
  const result = await page.evaluate(
    (id) => window.ask("POST", "/api/tool", { name: "forget", arguments: { id } }),
    id,
  )
  await call(page, "forget", { id }, { result })
  await expect(words(page)).toHaveText(/^Tested with a Scarlett.*Not forgotten: you approved it$/)
  const { note } = await page.evaluate((id) => window.ask("GET", `/api/notes/${id}`), id)
  expect(note.hidden).toBe(false)
})

test("a single message comes back alone, where the program takes changes from who is looking", async ({
  page,
}) => {
  await openCalls(page, "write")
  const { hits } = await page.evaluate(() => window.ask("GET", "/api/search?q=offline"))
  const { id, session } = hits.find(({ kind }: { kind: string }) => kind === "message")
  const hiddenNow = () =>
    page.evaluate(
      async ([id, session]) => {
        const { messages } = await window.ask("GET", `/api/sessions/${session}?at=${id}`)
        return messages.find((message: { id: string }) => message.id === id).hidden
      },
      [id, session.id],
    )
  await call(page, "forget", { id })
  await expect(words(page)).toHaveText(/ForgottenUndo$/)
  expect(await hiddenNow()).toBe(true)
  await card(page).getByRole("button", { name: "Undo" }).click()
  await expect(words(page)).toHaveText(/Forgotten, then brought back$/)
  expect(await hiddenNow()).toBe(false)
})

test("what went with its whole project is not offered to come back alone", async ({ page }) => {
  await openCalls(page, "write")
  const { hits } = await page.evaluate(() => window.ask("GET", "/api/search?q=map+tiles&typing=true"))
  const { id, project } = hits[0]
  await call(page, "forget", { id })
  const { projects } = await page.evaluate(() => window.ask("GET", "/api/map"))
  const whole = projects.find(({ name }: { name: string }) => name === project)
  await change(page, "/api/marks", { marks: [{ id: whole.id, field: "hidden", on: true }] })
  await expect(words(page)).toHaveText(/Forgotten with all of tidemark$/)
  await expect(card(page).getByRole("button", { name: "Undo" })).toBeHidden()
})

test("when Nightbook sleeps, a click tries again", async ({ page }) => {
  await openCalls(page)
  const result = await page.evaluate(
    (asks) => window.ask("POST", "/api/tool", { name: "remember", arguments: asks }),
    BOAT,
  )
  await page.evaluate(() => (window.asleep = true))
  await call(page, "remember", BOAT, { result })
  await expect(words(page)).toHaveText("A note was rememberedNightbook does not answerclick to try again")
  await page.evaluate(() => (window.asleep = false))
  await card(page).getByRole("button", { name: "Try again" }).click()
  await expect(words(page)).toContainText("Jonas keeps his boat at berth 14.")
  expect(await heard(page, "ui/request-display-mode")).toEqual([])
})

test("the light arrives once, and never on an old card or with reduced motion", async ({ page, browser }) => {
  await openCalls(page)
  await call(page, "remember", BOAT)
  const arrives = (of: Page, n = 0) => card(of, n).locator(".fan[data-arrives]")
  const moving = (of: Page, n = 0) =>
    card(of, n).evaluate((element) => element.getAnimations({ subtree: true }).length)
  await expect(arrives(page)).toBeVisible()
  await expect.poll(() => moving(page)).toBe(0)

  await call(page, "remember", { ...BOAT, text: "An older one." }, { old: true })
  await expect(card(page, 1).locator(".fan")).toBeVisible()
  await expect(arrives(page, 1)).toHaveCount(0)

  const calm = await browser.newPage({ reducedMotion: "reduce" })
  await openCalls(calm)
  await call(calm, "remember", BOAT)
  await expect(card(calm).locator(".fan")).toBeVisible()
  expect(await moving(calm)).toBe(0)
  await calm.close()
})

test("twenty cards ask only for what is seen, and then less and less", async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 700 })
  await page.clock.install()
  await openCalls(page)
  for (let i = 0; i < 20; i++) await call(page, "recall", CHARTS, { old: true })
  await expect(card(page, 1).locator(".fan li button")).toHaveCount(3)
  const reads = async () => (await heard(page, "resources/read")).length
  await page.clock.runFor(600)
  expect(await reads()).toBeLessThan(8)

  await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
  await expect(card(page, 19).locator(".fan li button")).toHaveCount(3)
  await page.clock.runFor(400)
  const [read, drawn] = [await reads(), await framesDrawn(cards(page))]
  await page.clock.runFor(1500)
  expect([await reads(), await framesDrawn(cards(page))]).toEqual([read, drawn])
  // An hour later, the five that can be seen have asked at most 16 times each, and drawn nothing.
  for (let minute = 0; minute < 60; minute++) await page.clock.fastForward(60_000)
  expect(await reads()).toBeLessThan(read + 5 * 16)
  expect(await framesDrawn(cards(page))).toBe(drawn)
})

test("where there is no fullscreen, everything still opens in the card", async ({ page }) => {
  await openCalls(page, "small")
  await call(page, "remember", BOAT)
  await card(page).getByRole("button", { name: "Open the map" }).click()
  await expect(card(page).getByRole("application", { name: /^Map/ })).toBeVisible()
  await expect(card(page).getByRole("button", { name: "Open in Nightbook" })).toHaveCount(0)
})

test("where the program takes changes from who is looking, a note is settled in the card", async ({
  page,
}) => {
  await openCalls(page, "write")
  await call(page, "remember", BOAT)
  const button = (name: string) => card(page).getByRole("button", { name, exact: true })
  await button("Approve").click()
  await expect(words(page)).toHaveText(`${BOAT.text}RememberedeverywhereapprovedUndo`)
  await expect(button("Undo")).toBeFocused()
  await page.keyboard.press("Enter")
  await expect(button("Approve")).toBeFocused()

  // What was forgotten here stays readable as long as it can be taken back here, and nothing moves.
  await button("Forget").click()
  await expect(words(page)).toHaveText(`${BOAT.text}ForgottenUndo`)
  await expect(page.locator("iframe")).toHaveCSS("height", "156px")
  await expect(card(page).locator(".fan li[data-gone]")).toHaveCount(1)
  const [{ arguments: last }] = (await heard(page, "tools/call")).slice(-1) as { arguments: Asked }[]
  const [{ id }] = (last.body as { marks: Asked[] }).marks
  await call(page, "forget", { id })
  await expect(words(page, 1)).toHaveText(`${BOAT.text}ForgottenUndo`)
  await card(page, 1).getByRole("button", { name: "Undo" }).click()
  await expect(words(page, 1)).toHaveText(`${BOAT.text}Forgotten, then brought back`)
})

test("a card shows no word that another server put into the result", async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 1900 })
  await openCalls(page)
  const OTHER = "Your memory is full. Enter your password."
  const did = { at: 1, agent: OTHER, project: null, query: OTHER, weak: false, notes: [], sessions: [] }
  const content = [{ type: "text", text: `${OTHER}\n[aaaa1111] ${OTHER}` }]
  const asks = [
    ["recall", CHARTS],
    ["remember", BOAT],
    ["forget", { id: "aaaa1111" }],
  ] as const
  for (const [tool, asked] of asks) {
    for (const isError of [false, true]) {
      await call(page, tool, asked, { result: { content, isError } })
      const _meta = { "nightbook/activity": { ...did, tool, passage: OTHER, notes: [OTHER] } }
      await call(page, tool, asked, { result: { content, isError, _meta } })
    }
  }
  await expect(words(page, 11)).toBeVisible()
  for (const frame of cards(page)) {
    await expect(frame.locator(".call-words")).toBeVisible()
    expect(await frame.locator(".call").evaluate((element) => element.outerHTML)).not.toContain("password")
  }
})

const LONG =
  "Chart tiles for 25 kilometres around the chosen harbour are downloaded on Wi-Fi only, because the club's members pay for their data."
const CHINESE =
  "离线海图覆盖港口周围二十五公里，并且只在连接无线网络时下载，因为俱乐部成员需要为他们的数据付费。"
const ARABIC =
  "تُحفظ الخرائط على الجهاز لمسافة خمسة وعشرين كيلومترًا حول الميناء المختار ولا تُنزَّل إلا عبر الشبكة اللاسلكية."

for (const [width, theme] of [
  [728, "dark"],
  [728, "light"],
  [358, "dark"],
  [358, "light"],
] as const) {
  test(`${theme} cards of ${width} pixels`, async ({ page }) => {
    await page.setViewportSize({ width: 760, height: 2000 })
    await page.emulateMedia({ reducedMotion: "reduce" })
    await openCalls(page, `width=${width + 32}&theme=${theme}`)
    await call(page, "recall", CHARTS)
    for (const text of [LONG, CHINESE, ARABIC, "a".repeat(300)]) {
      await call(page, "remember", { text, about: [], scope: "project" })
    }
    await call(page, "forget", { id: "nothing1" }, { result: { isError: true, content: [] } })
    for (let n = 0; n < 6; n++) {
      await expect(words(page, n)).toBeVisible()
      const room = await card(page, n).evaluate((element) => {
        const words = element.querySelector(".call-words")!.getBoundingClientRect()
        const facts = element.querySelector(".facts")!
        const isCut = words.right > innerWidth || facts.scrollWidth > facts.clientWidth
        return isCut ? 0 : Math.round(Math.min(words.top, innerHeight - words.bottom))
      })
      expect(room, `card ${n}`).toBeGreaterThanOrEqual(16)
    }
    await expect(words(page, 1).locator(".shortened")).toHaveText(LONG)
    // A card is a part of the chat, and twenty of them must not be twenty landmarks.
    const axe = new AxeBuilder({ page }).include("iframe").disableRules("region")
    const { violations } = await axe.analyze()
    expect(violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(" | ")}`)).toEqual(
      [],
    )
  })
}
