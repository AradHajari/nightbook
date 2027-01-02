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
const did = (tool: string, notes: unknown[], more: Asked = {}) => ({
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
/** What the cards ask the program itself, past the chat. */
const askedBy = (page: Page) => {
  const all: string[] = []
  page.on("request", (one) => {
    const { pathname, search } = new URL(one.url())
    if (pathname.startsWith("/card/") && one.method() !== "OPTIONS") all.push(pathname + search)
  })
  return all
}
/** From now on nobody is there for the cards. */
const stop = (page: Page) => page.route("**/card/**", (one) => one.abort())
const act = (page: Page, name: string, n = 0) => card(page, n).getByRole("button", { name, exact: true })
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
})

test("a search holds the room of what it finds, and then shows the memories and nothing else", async ({
  page,
}) => {
  const asked = askedBy(page)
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
  expect(asked).toEqual([expect.stringMatching(/^\/card\/around\?ids=/)])
  expect(await heard(page, "resources/read")).toEqual([])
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
  // The sentence of the first one has a line less, and the second one gets its buttons once it is saved.
  const heights = (await heard(page, "ui/notifications/size-changed")).map(({ height }) => height)
  expect(heights).toEqual([142, 122, 142, 170])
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
  await card(page).getByRole("button", { name: "View map" }).click()
  await expect.poll(() => heard(page, "ui/request-display-mode")).toEqual([{ mode: "fullscreen" }])
  const view = page.frameLocator("iframe")
  await expect(view.getByText("The canvas version was too slow")).toBeVisible()
  await expect(view.locator("input")).toHaveValue("")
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
  await card(page).getByRole("button", { name: "View map" }).focus()
  for (const name of FOUND) {
    await page.keyboard.press("Tab")
    await expect(card(page).getByRole("button", { name })).toBeFocused()
  }
  await page.keyboard.press("Enter")
  await expect(card(page).locator(".memory-text")).toHaveText(/^Map tiles come from a server/)
})

test("what can be pressed has room for a finger", async ({ browser }) => {
  const phone = await browser.newContext({
    viewport: { width: 390, height: 844 },
    hasTouch: true,
    isMobile: true,
  })
  const page = await phone.newPage()
  await openCalls(page)
  await call(page, "recall", CHARTS)
  for (const title of await titles(page).getByRole("button").all()) {
    expect((await title.boundingBox())!.height).toBeGreaterThanOrEqual(44)
  }
  await call(page, "remember", BOAT)
  for (const name of ["Undo", "View map"])
    expect((await act(page, name, 1).boundingBox())!.height).toBeGreaterThanOrEqual(44)
  await phone.close()
})

test("a card that used memories says how they are now", async ({ page }) => {
  await openCalls(page)
  const save = async (text: string) => {
    const asks = { text, title: text.slice(4, -1), place: "Projects/Tidemark" }
    const { _meta } = await ask(page, "POST", "/api/tool", { name: "remember", arguments: asks })
    return _meta["vixi-memory/activity"].notes[0]
  }
  const replaced = await save("The harbour master answers on channel 9.")
  const erased = await save("The door code of the club house is 4711.")
  for (const one of [replaced, erased]) await call(page, "recall", CHARTS, { result: did("recall", [one]) })
  await expect(card(page, 1)).toContainText("4711")
  await ask(page, "POST", "/api/erase", { id: erased.id, notes: false })
  await ask(page, "POST", "/api/notes", {
    text: "The harbour master answers on channel 16.",
    title: "Channel 16 for the harbour master",
    place: ["Projects", "Tidemark"],
    replaces: replaced.id,
  })

  // Nobody tells them, so they ask by themselves soon after.
  await expect(titles(page)).toHaveText("Channel 16 for the harbour master", { timeout: 8000 })
  await expect(card(page).locator(".memory-below")).toHaveText("Changed since then")
  await expect(titles(page, 1)).toHaveText("door code of the club house is 4711")
  await expect(card(page, 1).locator(".memory-below")).toHaveText("Removed since")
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

test("what the memory had already is no change", async ({ page }) => {
  await openCalls(page)
  await call(page, "remember", BOAT)
  await call(page, "remember", BOAT)
  await expect(head(page, 1)).toHaveText("Claude already knew this")
  await expect(act(page, "Undo", 1)).toHaveCount(0)
})

/** Everything that stands in a card, and that nothing is on its way. */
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
  await stop(page)
  // Once the app says so, and once it says nothing at all.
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
    await expect(card(page, n).getByRole("button", { name: "View map" })).toHaveCount(0, { timeout: 5000 })
    for (const k of [n + 1, n + 2]) {
      await expect(card(page, k)).toContainText(
        "To undo this, first ask your AI about your memory, or run vixi-memory open",
        { timeout: 5000 },
      )
      await expect(card(page, k).getByRole("button", { name: /Undo|View map/ })).toHaveCount(0)
    }
    await stands(page, n, ["Claude used 4 memories", "Projects › Tidemark › Charts", ...FOUND])
    await stands(page, n + 1, ["Claude saved a memory", "People › Jonas", BOAT.title, BOAT.text])
    await stands(page, n + 2, ["Claude removed a memory", "People › Jonas", BOAT.title])
  }
  for (const frame of cards(page)) await expect(frame.locator("body")).not.toContainText(/answer|try again/i)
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
  const asked = askedBy(page)
  await openCalls(page)
  for (let i = 0; i < 20; i++) await call(page, "recall", CHARTS, { old: true })
  await expect(titles(page, 1)).toHaveCount(4)
  const reads = async () => asked.length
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

test("where there is no fullscreen, a card says where the map is", async ({ page }) => {
  await openCalls(page, "small")
  await call(page, "recall", CHARTS)
  await expect(titles(page)).toHaveText(FOUND)
  await expect(act(page, "View map")).toHaveCount(0)
  await call(page, "remember", BOAT)
  await expect(act(page, "Undo", 1)).toBeVisible()
  await expect(card(page, 1)).toContainText("To see the map, run vixi-memory open")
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

/** The same in rows, all of them open or to be opened. */
const ODD = {
  changes: SAVED.map(({ place, ...one }, i) => ({
    from: [],
    to: [{ ...one, place: i ? place : "Me/Must know" }],
  })),
}

/** What is wrong with the picture of a card: something cut off, or a line that misses its dot or its title. */
const faults = (frame: Frame) =>
  frame.evaluate(() => {
    const wrong: string[] = []
    const root = document.documentElement
    if (root.scrollHeight > innerHeight || root.scrollWidth > innerWidth) wrong.push("it can be scrolled")
    const body = document.querySelector(".call-body")!.getBoundingClientRect()
    if (Math.abs(body.height - innerHeight) > 1 && innerHeight > 80)
      wrong.push("it is not as high as its content")
    for (const element of document.querySelectorAll(".call-body :is(span, button, p, small), h2")) {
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
    await openCalls(page, `theme=${theme}`)
    await page.addStyleTag({ content: "main { max-width: none !important; padding-inline: 0 !important }" })
    await call(page, "recall", CHARTS)
    for (const asked of SAVED) await call(page, "remember", asked)
    await call(page, "rearrange", ODD)
    await call(page, "rearrange", { size: "some" })
    const ids = (await memories(page)).slice(0, 9).map(({ id }) => id)
    await call(page, "recall", CHARTS, { result: did("recall", ids) })
    await call(page, "recall", CHARTS, { result: did("recall", [ids[0], "gone1111"]) })
    await call(page, "forget", { id: ids[8] }, { result: { isError: true, content: [] } })
    await call(page, "recall", { query: "radar" })
    const last = SAVED.length + 6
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

const rows = (page: Page, n = 0) => card(page, n).locator(".rows li")
const buttons = (page: Page, n = 0) => card(page, n).locator(".call-foot button")
const isThere = async (page: Page, title: string) => (await titled(page, title)) !== undefined

test.describe("in an app that ended the program of a quiet chat", () => {
  test("each kind of change says what it did, and Undo takes it back", async ({ page }) => {
    await page.setViewportSize({ width: 760, height: 2600 })
    await openCalls(page)
    const [pnpm, noor, wind, milk] = await Promise.all(
      [
        "Uses pnpm in every project",
        "Noor reviews the design",
        "Wind in metres per second",
        "Coffee without milk",
      ].map((title) => titled(page, title)),
    )
    await call(page, "remember", BOAT)
    await call(page, "remember", { id: noor.id, text: "Noor looks at each new screen." })
    await call(page, "remember", { id: milk.id, place: "Me/Food" })
    await call(page, "forget", { id: pnpm.id })
    await call(page, "rearrange", {
      changes: [
        { from: [wind.id], to: [{ title: "Wind in knots", text: "Knots." }] },
        { from: [], to: [{ text: "Tides are in metres.", title: "Tides in metres", place: "Me" }] },
      ],
    })
    await page.evaluate(() => (window.asleep = true))

    await expect(card(page)).toContainText(`Claude saved a memoryPeople › Jonas${BOAT.title}${BOAT.text}`)
    await expect(head(page, 1)).toHaveText("Claude changed a memory")
    await expect(card(page, 1).locator(".memory-below")).toHaveText(`Was: ${noor.text}`)
    await expect(head(page, 2)).toHaveText("Claude moved a memory")
    await expect(card(page, 2).locator(".memory-below")).toHaveText("Was in Taste › Cooking")
    await expect(head(page, 3)).toHaveText("Claude removed a memory")
    await expect(titles(page, 3)).toHaveCSS("text-decoration-line", "line-through")
    await expect(head(page, 4)).toHaveText("Claude changed 2 memories")
    await expect(rows(page, 4)).toHaveText([
      "Wind in knotsWas called “Wind in metres per second”",
      "Tides in metresNew in Me",
    ])
    for (let n = 0; n < 5; n++) {
      await expect(buttons(page, n)).toHaveText(["Undo", "View map"])
      const before = await height(page, n)
      await act(page, "Undo", n).click()
      await expect(head(page, n)).toHaveText("Undone")
      await expect(buttons(page, n)).toHaveText(["View map"])
      expect(await height(page, n)).toBe(before)
    }

    await page.evaluate(() => (window.asleep = false))
    expect(await isThere(page, BOAT.title)).toBe(false)
    expect(await isThere(page, "Tides in metres")).toBe(false)
    expect((await titled(page, "Coffee without milk")).place).toEqual(["Taste", "Cooking"])
    for (const { title, text } of [pnpm, noor, wind]) expect((await titled(page, title)).text).toBe(text)
  })

  test("the map opens where the change is, with the same rows and Undo", async ({ page }) => {
    await openCalls(page)
    await call(page, "rearrange", { size: "some" })
    await page.evaluate(() => (window.asleep = true))
    await expect(head(page)).toHaveText("Claude changed 24 memories")
    await expect(card(page)).toContainText("24 became 21")
    await expect(rows(page)).toHaveCount(3)
    await expect(card(page)).toContainText("and 9 more")
    await act(page, "View map").click()
    const view = page.frameLocator("iframe")
    await expect(view.locator(".compare h1")).toHaveText("Claude changed 24 memories")
    await expect(view.locator(".rows li")).toHaveCount(11)
    await view.getByRole("button", { name: /^Wind in knots/ }).click()
    await view.getByRole("button", { name: "Undo Wind in knots" }).click()
    await expect(view.locator(".rows li", { hasText: "Undone" })).toHaveCount(1)
    await view.locator(".compare").getByRole("button", { name: "Undo", exact: true }).click()
    await expect(view.locator(".compare h1")).toHaveText("Undone")
    await view.locator(".compare").getByRole("button", { name: "Close", exact: true }).click()
    await expect(head(page)).toHaveText("Undone")
    await page.evaluate(() => (window.asleep = false))
    expect(await isThere(page, "Wind in metres per second")).toBe(true)
  })

  test("a new memory has its page too", async ({ page }) => {
    await openCalls(page)
    await call(page, "remember", BOAT)
    await page.evaluate(() => (window.asleep = true))
    await act(page, "View map").click()
    const view = page.frameLocator("iframe")
    await expect(view.locator(".compare h1")).toHaveText("Claude saved a memory")
    await view.locator(".compare").getByRole("button", { name: "Undo", exact: true }).click()
    await expect(view.locator(".compare h1")).toHaveText("Undone")
  })
})

test("what was changed since stays, and the card says so", async ({ page }) => {
  await openCalls(page)
  const ids = []
  for (const title of ["Vegetarian", "Coffee without milk"]) ids.push((await titled(page, title)).id)
  await call(page, "rearrange", { changes: ids.map((id) => ({ from: [id], to: [{ place: "Me/Food" }] })) })
  await expect(act(page, "Undo")).toBeVisible()
  await ask(page, "POST", "/api/marks", { marks: [{ id: ids[0], field: "hidden", on: true }] })
  // The card showed something else, so nothing is done yet, and then it shows that.
  await act(page, "Undo").click()
  await expect(card(page).getByRole("status")).toContainText("changed since")
  await expect(rows(page)).toHaveText([
    "VegetarianChanged since, stays",
    "Coffee without milkNow under Me › Food",
  ])
  await act(page, "Undo").click()
  await expect(head(page)).toHaveText("Undone")
  await expect(card(page).getByRole("status")).toHaveText("What was changed since stays.")
  await expect(rows(page)).toHaveText(["VegetarianChanged since, stays", "Coffee without milkUndone"])
  expect((await titled(page, "Coffee without milk")).place).toEqual(["Taste", "Cooking"])
  expect(await isThere(page, "Vegetarian")).toBe(false)
})

test("a card says what became of its change somewhere else", async ({ page }) => {
  await openCalls(page)
  const { notes } = await call(page, "remember", BOAT)
  await expect(act(page, "Undo")).toBeVisible()
  await ask(page, "POST", "/api/marks", { marks: [{ id: notes[0].id, field: "hidden", on: true }] })
  await expect(head(page)).toHaveText("Undone", { timeout: 10_000 })
  await expect(buttons(page)).toHaveText(["View map"])
})

test("a card whose change is not kept any more says so, and still has the map", async ({ page }) => {
  await openCalls(page)
  const [milk, pnpm] = await Promise.all(
    ["Coffee without milk", "Uses pnpm in every project"].map((title) => titled(page, title)),
  )
  // Only the last changes are kept.
  await page.route("**/card/this", (one) =>
    one.fulfill({
      status: 404,
      headers: { "Access-Control-Allow-Origin": "*" },
      json: { error: "This plan no longer exists" },
    }),
  )
  await call(page, "remember", { id: milk.id, place: "Me/Food" })
  await call(page, "forget", { id: pnpm.id })
  await expect(card(page).getByRole("status")).toHaveText("This is too old to undo here.")
  await expect(buttons(page)).toHaveText(["View map"])
  await expect(card(page, 1).getByRole("status")).toHaveText(
    "This is too old to undo here. What was removed may still be under Forgotten.",
  )
  await expect(buttons(page, 1)).toHaveCount(0)
  for (const n of [0, 1]) await expect(card(page, n)).not.toContainText("vixi-memory open")
  await act(page, "View map").click()
  await expect(page.frameLocator("iframe").first().locator(".panel")).toContainText("Coffee without milk")
})

test("a card whose new memory was erased says so", async ({ page }) => {
  await openCalls(page)
  const { notes } = await call(page, "remember", BOAT)
  await expect(act(page, "Undo")).toBeVisible()
  await ask(page, "POST", "/api/erase", { id: notes[0].id, notes: false })
  await expect(card(page).getByRole("status")).toHaveText("This memory was erased.", { timeout: 10_000 })
  await expect(buttons(page)).toHaveCount(0)
})

test("what comes with every answer from now on is open from the start", async ({ page }) => {
  await openCalls(page)
  const { id, text } = await titled(page, "Vegetarian")
  const { id: other } = await titled(page, "Coffee without milk")
  const changes = [
    { from: [id], to: [{ place: "Me/Must know" }] },
    { from: [other], to: [{ place: "Me" }] },
  ]
  await call(page, "rearrange", { changes })
  await expect(rows(page)).toHaveText([
    `VegetarianNow in Must know${text}`,
    "Coffee without milkNow under Me",
  ])
  // Nothing on a card hides behind a press.
  await expect(rows(page).getByRole("button")).toHaveCount(0)
})

test("what goes into Must know is never only counted", async ({ page }) => {
  await openCalls(page)
  const all = (await memories(page)).filter(({ confirmed, place }) => confirmed && place[0] === "Projects")
  const moves = all.slice(0, 6).map(({ id }) => ({ from: [id], to: [{ place: "Work" }] }))
  const latex = { title: "Allergic to latex", text: "Has a mild latex allergy.", place: "Me/Must know" }
  await call(page, "rearrange", { changes: [...moves, { from: [], to: [latex] }] })
  await expect(head(page)).toHaveText("Claude changed 7 memories")
  await expect(rows(page).first()).toHaveText(`${latex.title}New in Must know${latex.text}`)
  await expect(rows(page)).toHaveCount(3)
  await expect(card(page)).toContainText("and 4 more")
})

test("a saved memory is not taken back after the person decided something about it", async ({ page }) => {
  await openCalls(page)
  const { notes } = await call(page, "remember", BOAT)
  await expect(act(page, "Undo")).toBeVisible()
  await ask(page, "POST", "/api/marks", { marks: [{ id: notes[0].id, field: "confirmed", on: true }] })
  // The card has not heard of it yet.
  await act(page, "Undo").click()
  await expect(card(page).getByRole("status")).toHaveText("It was changed since, and that stays.")
  await expect(buttons(page)).toHaveText(["View map"])
  expect(await isThere(page, BOAT.title)).toBe(true)
})

test("with the keys, Undo says what it did, and the focus stays in the card", async ({ page }) => {
  await openCalls(page)
  await call(page, "remember", BOAT)
  await act(page, "Undo").press("Enter")
  await expect(card(page).locator("[aria-live]")).toHaveText("Undone")
  await expect(card(page)).toBeFocused()
})

test("a title that is the sentence is there once", async ({ page }) => {
  await openCalls(page)
  const { notes } = await call(page, "remember", {
    title: "Likes black tea",
    text: "Likes black tea.",
    place: "Me",
  })
  const change = { from: [notes[0].id], to: [{ title: "Likes green tea", text: "Likes green tea." }] }
  await call(page, "rearrange", { changes: [change] })
  await expect(card(page, 1)).toHaveText(
    /^Claude changed a memoryMeLikes green teaWas: Likes black tea\.Undo/,
  )
})

test("a change that does not come to be is one line", async ({ page }) => {
  await openCalls(page)
  const asks = { topics: [{ from: "Projects/Tidemark", to: "Projects/Seamark" }] }
  const text = (words: string, isError: boolean) => ({ content: [{ type: "text", text: words }], isError })
  await call(page, "rearrange", asks, { result: null })
  await call(page, "rearrange", asks, { result: text("There is no topic Projects/Tidemark.", true) })
  // An app can leave out what the program adds for the card.
  await call(page, "rearrange", asks, { result: text("Done.", false) })
  for (const n of [0, 1, 2]) await expect(card(page, n).locator("p")).toHaveCount(1)
  for (const n of [0, 1, 2]) await expect(card(page, n).getByRole("button")).toHaveCount(0)
})
