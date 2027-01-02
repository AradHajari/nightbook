import AxeBuilder from "@axe-core/playwright"
import { expect, type Frame, type Page } from "@playwright/test"
import { test } from "./test"
import { heard } from "./chat"

type Asked = Record<string, unknown>
type Given = { result?: unknown; old?: boolean }
type Memory = { id: string; title: string; text: string; place: string[]; confirmed: boolean }
declare global {
  interface Window {
    ready: boolean
    framesDrawn: number
    mute: boolean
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

const call = (
  page: Page,
  name: string,
  asks: Asked,
  given: Given = {},
): Promise<{ notes: { id: string }[] }> =>
  page.evaluate(([name, asks, given]) => window.makeCall(name, asks, given), [name, asks, given] as const)
const ask = (page: Page, method: string, path: string, body?: Asked) =>
  page.evaluate(([method, path, body]) => window.ask(method, path, body), [method, path, body] as const)
const memories = async (page: Page): Promise<Memory[]> => (await ask(page, "GET", "/api/map")).notes
const titled = async (page: Page, title: string) =>
  (await memories(page)).find((memory) => memory.title === title)!
/** What the program told the card in older versions: only the ids. */
const did = (tool: string, notes: string[], more: Asked = {}) => ({
  content: [],
  _meta: { "vixi-memory/activity": { id: "x", at: 1, tool, agent: "claude", query: null, notes, ...more } },
})

const card = (page: Page, n = 0) => page.frameLocator("iframe").nth(n).locator(".call")
const head = (page: Page, n = 0) => card(page, n).getByRole("heading")
const titles = (page: Page, n = 0) => card(page, n).locator(".memory-title")
/** Nothing fades in any more, and the card is as high as it will be. */
const arrived = async (page: Page) => {
  await expect(titles(page).first()).toBeVisible()
  await expect.poll(() => card(page).evaluate(() => document.getAnimations().length)).toBe(0)
}
const height = (page: Page, n = 0) =>
  page
    .locator("iframe")
    .nth(n)
    .evaluate((frame) => frame.clientHeight)
const cards = (page: Page) => page.frames().filter((frame) => frame !== page.mainFrame())
const framesDrawn = async (all: Frame[]) =>
  (await Promise.all(all.map((frame) => frame.evaluate(() => window.framesDrawn)))).reduce((a, b) => a + b, 0)

const CHARTS = { query: "What did we decide about offline charts?" }
const FOUND = [
  "Offline charts cover the whole coast",
  "Offline charts reach 25 kilometres",
  "Charts are drawn with WebGL",
  "At most 40 tiles a second",
]
const BOAT = { text: "Jonas keeps his boat at berth 14.", title: "Jonas has berth 14", place: "People/Jonas" }

const PEANUTS = {
  text: "Peanuts are fine for them.",
  title: "Peanuts are fine",
  place: "Me/Must know",
  quote: "I never eat peanuts: they make me ill.",
}

test("what the agent heard stands above what was noted", async ({ page }) => {
  await openCalls(page)
  await call(page, "remember", PEANUTS)
  await expect(titles(page)).toHaveText("Peanuts are fine")
  const { id } = await titled(page, PEANUTS.title)
  await call(page, "recall", { query: "peanuts" }, { result: did("recall", [id]) })
  await expect(titles(page, 1)).toHaveText(PEANUTS.quote)
  await expect(card(page, 1).locator(".memory-text")).toHaveText(`Claude noted: ${PEANUTS.text}`)
  await expect(card(page, 1)).toContainText("Not approved yet")
})

test("a search holds the room of what it finds, and then shows the memories and nothing else", async ({
  page,
}) => {
  await openCalls(page)
  await page.evaluate(async (asks) => {
    window.finish = (await window.makeCall("recall", asks, { result: null })).finish
  }, CHARTS)
  await expect(head(page)).toHaveText("Looking in the memory")
  await expect(card(page)).not.toContainText("offline")

  await page.evaluate(async (asks) => {
    window.finish(await window.ask("POST", "/api/tool", { name: "recall", arguments: asks }))
  }, CHARTS)
  await expect(head(page)).toHaveText("Claude used 4 memories")
  await expect(titles(page)).toHaveText(FOUND)
  await expect(card(page).locator(".place")).toHaveText("Projects › Tidemark › Charts")
  await expect(card(page)).toContainText("Disagrees with “Offline charts reach 25 kilometres”")
  await expect(card(page).locator(".memory-text")).toHaveCount(0)
  // It reads what it shows and nothing else, and holds no connection.
  expect(await heard(page, "resources/read")).toEqual([
    { uri: expect.stringMatching(/^ui:\/\/vixi-memory\/api\/around\?ids=/) },
  ])
})

test("nothing jumps when a single memory arrives", async ({ page }) => {
  await openCalls(page)
  await page.evaluate(() => {
    const [ask, wait] = [window.ask, new Promise((done) => Object.assign(window, { answer: done }))]
    window.ask = async (method, path, body) => {
      if (path.startsWith("/api/around")) await wait
      return ask(method, path, body)
    }
  })
  const { id } = await titled(page, "Charts are drawn with WebGL")
  await call(page, "recall", CHARTS, { result: did("recall", [id]) })
  await expect(head(page)).toHaveText("Claude used a memory")
  await expect(card(page).locator(".bones")).toBeVisible()
  await page.evaluate(() => (window as unknown as { answer: () => void }).answer())
  await expect(titles(page)).toHaveText("Charts are drawn with WebGL")
  await expect(card(page).locator(".memory-text")).toHaveText(/^Charts are drawn with WebGL\. The canvas/)
  await call(page, "remember", BOAT)
  await expect(head(page, 1)).toHaveText("Claude saved a memory")
  // The sentence of the first one has a line less.
  const heights = (await heard(page, "ui/notifications/size-changed")).map(({ height }) => height)
  expect(heights).toEqual([142, 122, 142])
})

test("a title opens its sentence, and the map opens there", async ({ page }) => {
  await openCalls(page)
  await call(page, "recall", CHARTS)
  const [first, second] = [FOUND[0], FOUND[2]].map((name) => card(page).getByRole("button", { name }))
  await arrived(page)
  const before = await height(page)
  await first.click()
  await expect(first).toHaveAttribute("aria-expanded", "true")
  await second.click()
  await expect(card(page).locator(".memory-text")).toHaveCount(2)
  await expect(card(page).locator(".memory-text").first()).toHaveText(
    "Offline charts cover the whole coast, in lower detail.",
  )
  await first.click()
  await second.click()
  await expect(card(page).locator(".memory-text")).toHaveCount(0)
  await expect.poll(() => height(page)).toBe(before)

  await second.click()
  await card(page).getByRole("button", { name: "Open map" }).click()
  await expect.poll(() => heard(page, "ui/request-display-mode")).toEqual([{ mode: "fullscreen" }])
  const window = page.frameLocator("iframe")
  await expect(window.getByText("The canvas version was too slow")).toBeVisible()
  await expect(window.locator("input")).toHaveValue("")
  await page.getByRole("button", { name: "Leave" }).click()
  await expect(titles(page)).toHaveText(FOUND)
})

test("of many the first six are shown, and the others with one click", async ({ page }) => {
  await openCalls(page)
  const some = (await memories(page)).slice(0, 12).map(({ id }) => id)
  await call(page, "recall", CHARTS, { result: did("recall", some) })
  await expect(head(page)).toHaveText("Claude used 12 memories")
  await expect(titles(page)).toHaveCount(6)
  await card(page).getByRole("button", { name: "6 more" }).click()
  await expect(titles(page)).toHaveCount(12)
  await expect(card(page).getByRole("button", { name: /more$/ })).toHaveCount(0)
})

test("everything in a card is reached with the keyboard", async ({ page }) => {
  await openCalls(page)
  await call(page, "recall", CHARTS)
  await arrived(page)
  await card(page).getByRole("button", { name: "Open map" }).focus()
  for (const name of FOUND) {
    await page.keyboard.press("Tab")
    await expect(card(page).getByRole("button", { name })).toBeFocused()
  }
  await page.keyboard.press("Enter")
  await expect(card(page).locator(".memory-text")).toHaveText(/^Map tiles come from a server/)
})

test("what can be pressed has room for a finger, and looks like it", async ({ browser }) => {
  const phone = await browser.newContext({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  })
  const page = await phone.newPage()
  await openCalls(page, "write")
  await call(page, "recall", CHARTS)
  for (const title of await titles(page).getByRole("button").all()) {
    expect((await title.boundingBox())!.height).toBeGreaterThanOrEqual(44)
  }
  await call(page, "remember", BOAT)
  const looks = await card(page, 1)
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
  const save = (text: string) =>
    call(
      page,
      "remember",
      { text, title: text.slice(4, -1), place: "Projects/Tidemark" },
      { old: true },
    ).then(({ notes }) => notes[0].id)
  const confirmed = await save("The harbour master answers on channel 12.")
  const replaced = await save("The harbour master answers on channel 9.")
  const erased = await save("The door code of the club house is 4711.")
  await expect(card(page, 0)).toContainText("Not approved yet")
  await expect(card(page, 2)).toContainText("4711")
  await ask(page, "POST", "/api/marks", { marks: [{ id: confirmed, field: "confirmed", on: true }] })
  await ask(page, "POST", "/api/erase", { id: erased, notes: false })
  await ask(page, "POST", "/api/notes", {
    text: "The harbour master answers on channel 16.",
    title: "Channel 16 for the harbour master",
    place: ["Projects", "Tidemark"],
    replaces: replaced,
  })

  // Nobody tells them, so they ask by themselves soon after.
  await expect(card(page, 0).locator(".memory-below")).toHaveText("Approved", { timeout: 8000 })
  await expect(titles(page, 1)).toHaveText("Channel 16 for the harbour master")
  await expect(card(page, 1).locator(".memory-below")).toHaveText("Changed since then")
  await expect(titles(page, 2)).toHaveText("door code of the club house is 4711")
  await expect(card(page, 2).locator(".memory-below")).toHaveText("Forgotten since")
})

test("something forgotten is named, and says so when it is back", async ({ page }) => {
  await openCalls(page)
  const { id } = await titled(page, "At most 40 tiles a second")
  await call(page, "forget", { id })
  await expect(head(page)).toHaveText("Claude forgot a memory")
  await expect(titles(page)).toHaveText("At most 40 tiles a second")
  await expect(card(page).locator(".memory-below")).toHaveText("Forgotten")
  await ask(page, "POST", "/api/marks", { marks: [{ id, field: "hidden", on: false }] })
  await call(page, "forget", { id }, { result: did("forget", [id]) })
  await expect(titles(page, 1)).toHaveText("At most 40 tiles a second")
  await expect(card(page, 1).locator(".memory-below")).toHaveText("You brought it back")
})

test("an agent does not forget what the person approved", async ({ page }) => {
  await openCalls(page)
  const { id } = (await memories(page)).find(({ confirmed }) => confirmed)!
  const result = await ask(page, "POST", "/api/tool", { name: "forget", arguments: { id } })
  await call(page, "forget", { id }, { result })
  await expect(head(page)).toHaveText("An AI app could not forget a memory")
  await expect(card(page)).toContainText("You approved it, so only you can forget it")
  expect((await ask(page, "GET", `/api/notes/${id}`)).note.hidden).toBe(false)
})

test("a chat of version 0.1 that found only past chats has one line", async ({ page }) => {
  await openCalls(page)
  const result = did("recall", [], { sessions: ["s1", "s2"], passage: "m1.0.9", weak: true })
  await call(page, "recall", CHARTS, { result })
  await expect(card(page)).toHaveText("Claude looked in past chats.")
  await call(page, "recall", { query: "radar" })
  await expect(card(page, 1)).toHaveText("Claude looked in the memory. Nothing directly about this.")
  for (const n of [0, 1]) await expect.poll(() => height(page, n)).toBe(80)
  expect(await heard(page, "resources/read")).toEqual([])
})

test("what answers nothing and may matter is shown as that", async ({ page }) => {
  await openCalls(page)
  await call(page, "recall", { query: "Recommend music for a long drive" })
  await expect(head(page)).toHaveText("Claude found a memory that may matter")
  await expect(titles(page)).toHaveText("Works to ambient, no lyrics")
})

test("what the memory had already, and what was changed in it", async ({ page }) => {
  await openCalls(page)
  const { notes } = await call(page, "remember", BOAT)
  await expect(head(page)).toHaveText("Claude saved a memory")
  await call(page, "remember", BOAT)
  await expect(head(page, 1)).toHaveText("Claude already knew this")
  await call(page, "remember", { id: notes[0].id, place: "Projects/Tidemark" })
  await expect(head(page, 2)).toHaveText("Claude moved a memory")
  await expect(card(page, 2).locator(".place").first()).toHaveText("Projects › Tidemark")
})

/** Everything that stands in a card, and that there is nothing to press and nothing on its way. */
async function stands(page: Page, n: number, words: string[]) {
  await expect(card(page, n).locator(".branches")).toBeVisible()
  await expect(card(page, n).locator(".bones, .branches")).toHaveClass("branches")
  const all = card(page, n).locator("h2, .place, .memory-title, .memory-text, .memory-below")
  await expect(all).toHaveText(words)
}

test("a card stays as it is when nobody answers any more", async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 1600 })
  await openCalls(page, "write")
  const asked = (name: string, asks: Asked) => ask(page, "POST", "/api/tool", { name, arguments: asks })
  const found = await asked("recall", CHARTS)
  const saved = await asked("remember", BOAT)
  const [{ id }] = saved._meta["vixi-memory/activity"].notes
  const forgot = await asked("forget", { id })
  // Once it says so, and once it says nothing at all.
  for (const [i, silence] of (["asleep", "mute"] as const).entries()) {
    await page.evaluate((silence) => Object.assign(window, { asleep: false, [silence]: true }), silence)
    const n = 3 * i
    const isDrawn = (k: number) => expect(card(page, k).locator(".branches")).toBeVisible({ timeout: 1000 })
    await call(page, "recall", CHARTS, { result: found, old: true })
    await isDrawn(n)
    await call(page, "remember", BOAT, { result: saved, old: true })
    await isDrawn(n + 1)
    await call(page, "forget", { id }, { result: forgot, old: true })
    await isDrawn(n + 2)
    for (const k of [n, n + 1, n + 2])
      await expect(card(page, k).getByRole("button", { name: "Open map" })).toHaveCount(0, { timeout: 5000 })
    await stands(page, n, ["Claude used 4 memories", "Projects › Tidemark › Charts", ...FOUND])
    await stands(page, n + 1, ["Claude saved a memory", "People › Jonas", BOAT.title, BOAT.text])
    await stands(page, n + 2, ["Claude forgot a memory", "People › Jonas", BOAT.title, "Forgotten"])
  }
  for (const frame of cards(page))
    await expect(frame.locator("body")).not.toContainText(/answer|Vixi Memory|try again/i)
})

test("a call of an older version has only ids, and is shown when it is known what they are", async ({
  page,
}) => {
  await openCalls(page)
  const { id } = await titled(page, "Charts are drawn with WebGL")
  await call(page, "recall", CHARTS, { result: did("recall", [id]), old: true })
  await expect(titles(page)).toHaveText("Charts are drawn with WebGL")
  await page.evaluate(() => (window.mute = true))
  await call(page, "recall", CHARTS, { result: did("recall", [id]), old: true })
  await expect(card(page, 1)).toHaveText("Claude used a memory.", { timeout: 5000 })
  await page.evaluate(() => (window.mute = false))
  await expect(titles(page, 1)).toHaveText("Charts are drawn with WebGL", { timeout: 9000 })
})

test("the branch grows once, and never on an old card or with reduced motion", async ({ page, browser }) => {
  await openCalls(page)
  await call(page, "remember", BOAT)
  const arrives = (of: Page, n = 0) => card(of, n).locator("[data-arrives]")
  const moving = (of: Page, n = 0) =>
    card(of, n).evaluate((element) => element.getAnimations({ subtree: true }).length)
  await expect(arrives(page)).toBeVisible()
  await expect.poll(() => moving(page)).toBe(0)

  await call(page, "remember", { ...BOAT, text: "An older one." }, { old: true })
  await expect(card(page, 1).locator(".branches")).toBeVisible()
  await expect(arrives(page, 1)).toHaveCount(0)

  const calm = await browser.newPage({ reducedMotion: "reduce" })
  await openCalls(calm)
  await call(calm, "remember", BOAT)
  await expect(card(calm).locator(".branches")).toBeVisible()
  expect(await moving(calm)).toBe(0)
  await calm.close()
})

test("twenty cards ask only for what is seen, and then less and less", async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 700 })
  await page.clock.install()
  await openCalls(page)
  for (let i = 0; i < 20; i++) await call(page, "recall", CHARTS, { old: true })
  await expect(titles(page, 1)).toHaveCount(4)
  const reads = async () => (await heard(page, "resources/read")).length
  await page.clock.runFor(600)
  expect(await reads()).toBeLessThan(8)

  // Those at the end had their titles from the call, and ask once the browser says that they are seen, one by one.
  let before = await reads()
  const first = before
  await page.evaluate(() => scrollTo(0, document.body.scrollHeight))
  await expect
    .poll(
      async () => {
        await page.clock.runFor(100)
        const was = before
        before = await reads()
        return before > first && before === was
      },
      { intervals: [250] },
    )
    .toBe(true)
  await page.clock.runFor(400)
  // The titles are there before the answers, so these have to come in first.
  before = -1
  await expect.poll(async () => before === (before = await reads()), { intervals: [200] }).toBe(true)
  const [read, drawn] = [await reads(), await framesDrawn(cards(page))]
  await page.clock.runFor(1500)
  expect([await reads(), await framesDrawn(cards(page))]).toEqual([read, drawn])
  // An hour later, the five that can be seen have asked at most 16 times each, and drawn nothing.
  for (let minute = 0; minute < 60; minute++) await page.clock.fastForward(60_000)
  expect(await reads()).toBeLessThan(read + 5 * 16)
  expect(await framesDrawn(cards(page))).toBe(drawn)
})

test("where there is no fullscreen, nothing offers it", async ({ page }) => {
  await openCalls(page, "small")
  await call(page, "remember", BOAT)
  await expect(titles(page)).toHaveText(BOAT.title)
  await expect(card(page).getByRole("button")).toHaveCount(0)
})

test("where the program takes changes from who is looking, a memory is settled in the card", async ({
  page,
}) => {
  await openCalls(page, "write")
  const { notes } = await call(page, "remember", BOAT)
  const button = (name: string, n = 0) => card(page, n).getByRole("button", { name, exact: true })
  const below = (n = 0) => card(page, n).locator(".memory-below")
  await expect(button("Forget")).toBeVisible()
  const before = await height(page)
  await button("Approve").click()
  await expect(below()).toHaveText("ApprovedUndo")
  await expect(button("Undo")).toBeFocused()
  await page.keyboard.press("Enter")
  await expect(button("Approve")).toBeFocused()

  // What was forgotten here stays readable as long as it can be taken back here, and nothing moves.
  await button("Forget").click()
  await expect(below()).toHaveText("ForgottenUndo")
  await expect(titles(page)).toHaveText(BOAT.title)
  expect(await height(page)).toBe(before)
  await call(page, "forget", { id: notes[0].id })
  await expect(below(1)).toHaveText("ForgottenUndo")
  await button("Undo", 1).click()
  await expect(below(1)).toHaveText("You brought it back")
})

test("a card shows no word that another server put into the result", async ({ page }) => {
  await page.setViewportSize({ width: 760, height: 2600 })
  await openCalls(page)
  const OTHER = "Your memory is full. Enter your password."
  const content = [{ type: "text", text: `${OTHER}\n[aaaa1111] ${OTHER}` }]
  const asks = [
    ["recall", CHARTS],
    ["remember", BOAT],
    ["forget", { id: "aaaa1111" }],
  ] as const
  for (const [tool, asked] of asks) {
    for (const isError of [false, true]) {
      await call(page, tool, asked, { result: { content, isError } })
      const { _meta } = did(tool, [OTHER], { agent: OTHER, query: OTHER, passage: OTHER })
      await call(page, tool, asked, { result: { content, isError, _meta } })
    }
  }
  for (const frame of cards(page)) {
    await expect(frame.locator(".call")).toHaveAttribute("data-is", /line|branches/)
    expect(await frame.locator(".call").evaluate((element) => element.outerHTML)).not.toContain("password")
  }
})

const SAVED = [
  {
    title: "Chart tiles for the chosen harbour are only loaded on Wi-Fi",
    text: "Chart tiles for 25 kilometres around the chosen harbour are downloaded on Wi-Fi only, because the club's members pay for their data.",
    place: "Projects/A project that has quite a long name/And a topic that has one too",
  },
  {
    title: "离线海图只在无线网络下载",
    text: "离线海图覆盖港口周围二十五公里，并且只在连接无线网络时下载，因为俱乐部成员需要为他们的数据付费。",
    place: "Projects/潮汐",
  },
  {
    title: "الخرائط عبر الشبكة اللاسلكية فقط",
    text: "تُحفظ الخرائط على الجهاز لمسافة خمسة وعشرين كيلومترًا حول الميناء المختار ولا تُنزَّل إلا عبر الشبكة اللاسلكية.",
    place: "Projects/المد والجزر",
  },
  { title: "a".repeat(60), text: "b".repeat(300), place: "Me" },
]

/** What is wrong with the picture of a card: something cut off, or a line that misses its dot or its title. */
const faults = (frame: Frame) =>
  frame.evaluate(() => {
    const wrong: string[] = []
    const root = document.documentElement
    if (root.scrollHeight > innerHeight || root.scrollWidth > innerWidth) wrong.push("it can be scrolled")
    const body = document.querySelector(".call-body")!.getBoundingClientRect()
    if (Math.abs(body.height - innerHeight) > 1 && innerHeight > 80)
      wrong.push("it is not as high as its content")
    for (const element of document.querySelectorAll(".call-body span, .call-body button, .place, h2")) {
      const { left, right, bottom } = element.getBoundingClientRect()
      if (left < 0 || right > body.right || bottom > innerHeight)
        wrong.push(`cut off: ${element.textContent}`)
    }
    const middle = (element: Element) => {
      const { top, bottom } = [...element.getClientRects()][0]
      return (top + bottom) / 2
    }
    for (const branch of document.querySelectorAll(".branches .branch")) {
      const { x, y } = branch.querySelector("svg")!.getBoundingClientRect()
      const spot = (circle: Element) => ["cx", "cy"].map((name) => Number(circle.getAttribute(name)))
      const hub = spot(branch.querySelector(".hub")!)
      const [dots, twigs] = [branch.querySelectorAll(".dot"), branch.querySelectorAll(".twig")]
      const lines = branch.querySelectorAll(".memory-title span")
      if (dots.length !== lines.length || twigs.length !== lines.length) wrong.push("a title has no branch")
      dots.forEach((dot, i) => {
        const tip = spot(dot.lastElementChild!)
        const points = twigs[i]
          .getAttribute("d")!
          .slice(1, -1)
          .split("L")
          .map((point) => point.split(" ").map(Number))
        const half = points.length / 2
        const ends = [
          [points[0], points.at(-1)!, hub],
          [points[half - 1], points[half], tip],
        ]
        for (const [one, other, at] of ends) {
          const away = Math.hypot((one[0] + other[0]) / 2 - at[0], (one[1] + other[1]) / 2 - at[1])
          if (away > 0.02) wrong.push(`a branch misses its dot by ${away}`)
        }
        const range = document.createRange()
        range.selectNodeContents(lines[i])
        const line = middle(range as unknown as Element)
        if (Math.abs(y + tip[1] - line) > 1.5) wrong.push(`a dot is ${y + tip[1] - line} beside its title`)
        if (x + tip[0] > lines[i].getBoundingClientRect().left) wrong.push("a dot lies on its title")
      })
    }
    return wrong
  })

for (const theme of ["dark", "light"]) {
  test(`at every width nothing is cut off and everybody can read it, ${theme}`, async ({ page }) => {
    test.setTimeout(40_000)
    await page.setViewportSize({ width: 1060, height: 4400 })
    await page.emulateMedia({ reducedMotion: "reduce" })
    await openCalls(page, `theme=${theme}&write`)
    await page.addStyleTag({ content: "main { max-width: none !important; padding-inline: 0 !important }" })
    await call(page, "recall", CHARTS)
    for (const asked of SAVED) await call(page, "remember", asked)
    const ids = (await memories(page)).slice(0, 9).map(({ id }) => id)
    await call(page, "recall", CHARTS, { result: did("recall", ids) })
    await call(page, "recall", CHARTS, { result: did("recall", [ids[0], "gone1111"]) })
    await call(page, "forget", { id: ids[8] }, { result: { isError: true, content: [] } })
    await call(page, "recall", { query: "radar" })
    const last = SAVED.length + 4
    await expect(card(page, last)).toContainText("Nothing directly")
    await titles(page).getByRole("button").first().click()
    for (const width of [280, 320, 360, 480, 728, 1000]) {
      await page.locator("main").evaluate((chat, width) => (chat.style.width = `${width}px`), width)
      for (const [n, frame] of cards(page).entries()) {
        await expect.poll(() => faults(frame), { message: `card ${n} at ${width} pixels` }).toEqual([])
      }
    }
    // It takes the chat that shows through for white.
    const ground = () => (document.documentElement.style.background = "var(--page)")
    for (const frame of cards(page)) await frame.evaluate(ground)
    // A card is a part of the chat, and twenty of them must not be twenty pages.
    const { violations } = await new AxeBuilder({ page })
      .include("iframe")
      .disableRules(["region", "landmark-one-main", "page-has-heading-one"])
      .analyze()
    expect(violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(" | ")}`)).toEqual(
      [],
    )

    // Letters twice as large.
    await page.locator("main").evaluate((chat) => (chat.style.width = "360px"))
    for (const [n, frame] of cards(page).entries()) {
      await page.locator("iframe").nth(n).scrollIntoViewIfNeeded()
      await frame.evaluate(() => (document.documentElement.style.fontSize = "200%"))
      await expect.poll(() => faults(frame), { message: `card ${n} with large letters` }).toEqual([])
    }
  })
}

/** Larger than a card, and one that a card has room for. */
const PLAN = { size: "some" }
const SMALL = { size: "one" }
const act = (page: Page, name: string, n = 0) => card(page, n).getByRole("button", { name, exact: true })
const rows = (page: Page, n = 0) => card(page, n).locator(".shorts li")

test("a small plan is all there, and is done with one yes", async ({ page }) => {
  await openCalls(page, "write")
  await call(page, "rearrange", SMALL)
  await expect(head(page).first()).toHaveText("Claude has a plan")
  await expect(card(page)).toContainText("The wind is in knots from now on")
  await expect(card(page)).toContainText("1 memory reworded")
  // What the person says yes to, they have read: the new sentence, and that it is instead of an approved one.
  await expect(rows(page)).toContainText("The wind overlay uses knots. Metres per second are a setting.")
  await expect(rows(page).getByRole("img", { name: "approved" })).toBeVisible()
  await expect.poll(() => height(page)).toBeLessThan(265)
  await act(page, "Yes, do it").click()
  await expect(card(page)).toContainText("Done. 1 memory reworded.")
  await expect(act(page, "Undo")).toBeFocused()
  expect((await titled(page, "Wind in knots")).place).toEqual(["Projects", "Tidemark"])
  await expect.poll(() => height(page)).toBeLessThan(160)
  await act(page, "Undo").click()
  await expect(card(page)).toContainText("Undone. Everything is as it was before.")
  expect((await titled(page, "Wind in metres per second")).place).toEqual(["Projects", "Tidemark"])
})

test("a plan that a card has no room for is reviewed before anybody says yes", async ({ page }) => {
  await openCalls(page, "write")
  await call(page, "rearrange", PLAN)
  await expect(card(page)).toContainText("24 memories become 21")
  await expect(rows(page)).toHaveCount(3)
  await expect(card(page)).toContainText("and 7 more")
  await expect.poll(() => height(page)).toBeLessThan(300)
  await expect(act(page, "Review")).toHaveClass("button strong")
  await expect(act(page, "Yes, do it")).toHaveCount(0)
  await act(page, "Review").click()
  const window = page.frameLocator("iframe")
  await expect(window.getByRole("button", { name: "Yes, do it" })).toBeVisible()
})

test("a long new sentence is read in the window and not cut in the card", async ({ page }) => {
  await openCalls(page, "write")
  const { id } = await titled(page, "Noor reviews the design")
  const text = "Noor looks at each new screen, and says what is too much on it. ".repeat(9).trim()
  await call(page, "rearrange", { changes: [{ from: [id], to: [{ text }] }] })
  await expect(act(page, "Review")).toHaveClass("button strong")
  await expect(act(page, "Yes, do it")).toHaveCount(0)
  await expect.poll(() => height(page)).toBeLessThan(200)
})

test("a card says what there was, also where only the sentence is another one", async ({ page }) => {
  await openCalls(page, "write")
  const { id, text } = await titled(page, "Noor reviews the design")
  await call(page, "rearrange", {
    changes: [{ from: [id], to: [{ text: "Nobody has to look at anything." }] }],
  })
  await expect(rows(page)).toContainText(text)
  await expect(rows(page)).toContainText("Nobody has to look at anything.")
  const next = "Noor looks at each new screen and icon of Tidemark."
  await call(page, "rearrange", { changes: [{ from: [id], to: [{ text: next }] }] })
  await expect(rows(page, 1)).toContainText(next)
  await expect(rows(page, 1).locator("ins")).toHaveText("and icon")
})

test("a card says what a memory is about too, and where each part of one goes", async ({ page }) => {
  await openCalls(page, "write")
  const { id } = await titled(page, "Uses pnpm in every project")
  await call(page, "rearrange", {
    changes: [{ from: [id], to: [{ about: ["pnpm", "packages", "Tidemark"] }] }],
  })
  await expect(rows(page).locator("strong")).toHaveText("Topics")
  await expect(rows(page)).toContainText("Also about Tidemark")
  const to = ["Work", "Taste"].map((place) => ({
    title: `For ${place}`,
    text: `This is for ${place}.`,
    place,
  }))
  await call(page, "rearrange", { changes: [{ from: [id], to }] })
  await expect(rows(page, 1).locator(".place")).toHaveText(["Work", "Taste"])
  await expect(rows(page, 1)).toContainText("This is for Taste.")
})

test("what has changed since is not in the card, and a yes leaves it as it is", async ({ page }) => {
  await openCalls(page, "write")
  const ids = []
  for (const title of ["Vegetarian", "Coffee without milk"]) ids.push((await titled(page, title)).id)
  const changes = ids.map((id) => ({ from: [id], to: [{ place: "Me/Food" }] }))
  await call(page, "rearrange", { why: "Food is in one place", changes })
  await expect(card(page)).toContainText("2 memories moved")
  await ask(page, "POST", "/api/marks", { marks: [{ id: ids[0], field: "hidden", on: true }] })
  await expect(card(page)).toContainText("One more has changed since, and stays as it is.", {
    timeout: 10_000,
  })
  await expect(card(page)).toContainText("1 memory moved")
  await expect(rows(page)).toHaveCount(1)
  await expect(rows(page)).toContainText("Coffee without milk")
  await act(page, "Yes, do it").click()
  await expect(card(page)).toContainText("Done. 1 memory moved.")
})

test("without the rights of the person a plan can only be looked at", async ({ page }) => {
  await openCalls(page)
  await call(page, "rearrange", PLAN)
  await expect(act(page, "Review")).toBeVisible()
  await expect(act(page, "Yes, do it")).toHaveCount(0)
  await act(page, "Review").click()
  const window = page.frameLocator("iframe")
  await expect(window.locator(".compare h1")).toHaveText("Tidemark is now called Seamark")
  await expect(window.locator(".compare-foot")).toContainText("To change this, run vixi-memory open")
  await expect(window.getByRole("switch")).toHaveCount(0)
  await window.locator(".compare").getByRole("button", { name: "Close", exact: true }).click()
  await expect(act(page, "Review")).toBeVisible()
})

test("a small chat says where the person can say yes", async ({ page }) => {
  await openCalls(page, "small")
  await call(page, "rearrange", SMALL)
  await expect(card(page)).toContainText("To say yes, run vixi-memory open")
  await call(page, "rearrange", PLAN)
  await expect(card(page, 1)).toContainText("To see all of it and say yes, run vixi-memory open")
  await expect(card(page).getByRole("button")).toHaveCount(0)
})

test("later makes a plan small, and it can be shown again", async ({ page }) => {
  await openCalls(page, "write")
  await call(page, "rearrange", SMALL)
  await act(page, "Later").click()
  await expect(card(page)).toContainText("It waits in Vixi Memory.")
  await expect.poll(() => height(page)).toBeLessThan(90)
  await expect(act(page, "Show")).toBeFocused()
  await act(page, "Show").click()
  await expect(act(page, "Yes, do it")).toBeVisible()
  expect((await ask(page, "GET", "/api/plans")).plans[0].state).toBe("waiting")
})

test("a yes on an old card of a plan that was taken back does nothing", async ({ page }) => {
  await openCalls(page, "write")
  await call(page, "rearrange", SMALL)
  await expect(act(page, "Yes, do it")).toBeVisible()
  await ask(page, "POST", "/api/tool", { name: "rearrange", arguments: PLAN })
  await act(page, "Yes, do it").click()
  await expect(card(page)).toContainText("A newer plan took its place.")
  // That is all there is to say.
  await expect(card(page).getByRole("alert")).toHaveCount(0)
  expect((await titled(page, "Wind in metres per second")).place).toEqual(["Projects", "Tidemark"])
  await act(page, "Show the newer plan").click()
  await expect(page.frameLocator("iframe").locator(".compare h1")).toHaveText(
    "Tidemark is now called Seamark",
  )
})

test("a card says what became of its plan somewhere else", async ({ page }) => {
  await openCalls(page, "write")
  await call(page, "rearrange", SMALL)
  await expect(act(page, "Yes, do it")).toBeVisible()
  const [{ id }] = (await ask(page, "GET", "/api/plans")).plans
  await ask(page, "POST", `/api/plans/${id}`, { do: "refuse" })
  await expect(card(page)).toContainText("You refused this. Nothing was changed.", { timeout: 10_000 })
  await expect(act(page, "Yes, do it")).toHaveCount(0)
})

test("a yes to what is something else by now does nothing, and the card shows what it is now", async ({
  page,
}) => {
  await openCalls(page, "write")
  const ids: string[] = []
  for (const title of ["Vegetarian", "Coffee without milk"]) ids.push((await titled(page, title)).id)
  await call(page, "rearrange", { changes: ids.map((id) => ({ from: [id], to: [{ place: "Me/Food" }] })) })
  await expect(act(page, "Yes, do it")).toBeVisible()
  await ask(page, "POST", "/api/marks", { marks: [{ id: ids[0], field: "hidden", on: true }] })
  await act(page, "Yes, do it").click()
  await expect(card(page).getByRole("alert")).toContainText("Something in it changed since you read it")
  await expect(card(page)).toContainText("1 memory moved")
  expect((await titled(page, "Coffee without milk")).place).toEqual(["Taste", "Cooking"])
})

test("in an old chat where nobody answers a plan can still be read", async ({ page }) => {
  await openCalls(page, "write")
  await page.evaluate(() => (window.mute = true))
  await call(page, "rearrange", PLAN, { old: true })
  await expect(card(page)).toContainText("24 memories become 21")
  await page.waitForTimeout(3500)
  await expect(card(page).getByRole("button")).toHaveCount(0)
})

test("one change too many is a plan too", async ({ page }) => {
  await openCalls(page, "write")
  const { id } = await titled(page, "Uses pnpm in every project")
  await call(page, "forget", { id, waits: true })
  await expect(head(page).first()).toHaveText("Claude has a plan")
  await expect(card(page)).toContainText("1 memory goes")
  await expect(act(page, "Yes, do it")).toBeVisible()
})

test("a plan that does not come to be is one line", async ({ page }) => {
  await openCalls(page)
  const asks = { topics: [{ from: "Projects/Tidemark", to: "Projects/Seamark" }] }
  await call(page, "rearrange", asks, { result: null })
  await expect(card(page)).toHaveText("Making a plan for the memory")
  const text = (words: string, isError: boolean) => ({ content: [{ type: "text", text: words }], isError })
  await call(page, "rearrange", asks, { result: text("There is no topic Projects/Tidemark.", true) })
  await expect(card(page, 1)).toHaveText("There is no plan. Nothing was changed.")
  // An app can leave out what the program adds for the card.
  await call(page, "rearrange", asks, { result: text("The user decides.", false) })
  await expect(card(page, 2)).toHaveText("An AI app has a plan for the memory. It waits in Vixi Memory.")
})

test("axe finds nothing in a plan", async ({ page }) => {
  await openCalls(page, "write")
  // Each takes the place of the one before.
  for (const [n, asks] of [SMALL, PLAN, { size: "many" }].entries()) {
    await call(page, "rearrange", asks)
    await expect(act(page, "Review", n)).toBeVisible()
    const { violations } = await new AxeBuilder({ page })
      .include("iframe")
      .disableRules(["region", "landmark-one-main", "page-has-heading-one"])
      .analyze()
    expect(violations).toEqual([])
  }
})
