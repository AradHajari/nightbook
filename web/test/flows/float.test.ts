import AxeBuilder from "@axe-core/playwright"
import { expect, type Page } from "@playwright/test"
import { test } from "./test"

type Wish = { do: string; height?: number; url?: string; show?: boolean }
type Note = {
  id: string
  title: string
  text: string
  place: string[]
  confirmed: boolean
  accepted: boolean
  hidden: boolean
}

const TOPIC = ["Projects", "Tidemark"]
const SENTENCE = "Version 4 ships before the harbour fair on 12 May."
const LONG = "The release goes out on Tuesday mornings after the sailing club has tried it. ".repeat(12)

const FIVE = ["One comes first.", "Two is next.", "Three.", LONG.slice(0, 77), "Five."]
const NAMES = ["One comes first", "Two is next", "Three", "The release goes out on Tuesday", "Five"]

const wishes = (page: Page) => page.evaluate(() => (window as unknown as { asked: Wish[] }).asked)
const pointer = (page: Page, ...at: number[]) =>
  page.evaluate((at) => (window as unknown as { pointer: (...at: number[]) => void }).pointer(...at), at)

async function call<T>(page: Page, method: string, path: string, body?: object): Promise<T> {
  const headers = {
    Authorization: `Bearer ${await page.evaluate(() => sessionStorage.getItem("vixi-memory.token"))}`,
  }
  return (await page.request.fetch(`/api/${path}`, { method, headers, data: body })).json()
}

const steps = (page: Page) => page.getByRole("group")
const titles = (page: Page) => page.locator(".memory-title")
/** The one whose sentence can be read. */
const current = (page: Page) => page.locator(".memory[data-open] .memory-title")
const TITLE = "Version 4 before the harbour fair"
/** An agent saves something. Without a title of its own it is called by its first words. */
const saved = async (page: Page, text = SENTENCE, more = {}) => {
  const title = text === SENTENCE ? TITLE : text.split(/[ .]/).slice(0, 6).join(" ")
  return (await call<{ id: string }>(page, "POST", "pretend", { text, title, place: TOPIC, ...more })).id
}
/** One that the person said yes to, so that no agent replaces it. */
const approved = async (page: Page, text: string) => {
  const id = await saved(page, text)
  await call(page, "POST", "marks", { marks: [{ id, field: "confirmed", on: true }] })
  return id
}
const noteOf = async (page: Page, id: string) => (await call<{ note: Note }>(page, "GET", `notes/${id}`)).note
const notesOf = async (page: Page) => (await call<{ notes: Note[] }>(page, "GET", "map")).notes
const opened = async (page: Page) => (await wishes(page)).find((wish) => wish.do === "open")?.url

test.beforeEach(async ({ page }) => {
  await page.setViewportSize({ width: 360, height: 420 })
  await page.addInitScript(() => {
    const asked: unknown[] = []
    Object.assign(window, { asked, ipc: { postMessage: (wish: string) => asked.push(JSON.parse(wish)) } })
  })
  await page.goto("/float.html#ticket=demo")
  await expect.poll(() => page.evaluate(() => "pointer" in window)).toBe(true)
  await page.clock.install()
})

test("a new memory is shown, waits for the pointer, and goes by itself", async ({ page }) => {
  const id = await saved(page)
  await expect(page.getByRole("heading")).toHaveText("Claude saved a memory")
  await expect(page.locator(".place")).toHaveText("Projects › Tidemark")
  await expect(titles(page)).toHaveText(TITLE)
  await expect(page.getByText(SENTENCE)).toBeVisible()
  const { height } = (await page.locator(".float").boundingBox())!
  expect((await wishes(page)).at(-1)).toMatchObject({ do: "show", height: Math.ceil(height), dark: true })
  await pointer(page, 100, 100)
  await page.clock.runFor(20_000)
  await expect(page.getByRole("button", { name: "Approve" })).toBeVisible()
  await pointer(page)
  await page.clock.runFor(8000)
  await expect(page.locator(".card")).toHaveCount(0)
  expect((await wishes(page)).at(-1)?.do).toBe("hide")
  expect(await noteOf(page, id)).toMatchObject({ confirmed: false, accepted: false })
  await page.clock.runFor(200_000)
  expect((await wishes(page)).at(-1)?.do).toBe("end")
})

test("approve, forget and undo do what they say", async ({ page }) => {
  const id = await saved(page)
  await page.getByRole("button", { name: "Approve" }).click()
  await expect(page.getByRole("status")).toHaveText("Approved")
  await expect.poll(async () => (await noteOf(page, id)).confirmed).toBe(true)
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, id)).confirmed).toBe(false)
  await page.getByRole("button", { name: "Forget" }).click()
  await expect(page.getByRole("status")).toHaveText("Forgotten")
  await expect.poll(async () => (await noteOf(page, id)).hidden).toBe(true)
})

test("an undo that is faster than the program takes back all the same", async ({ page }) => {
  const id = await saved(page)
  await page.route("**/api/marks", async (route) => {
    const answer = await route.fetch()
    await new Promise((done) => setTimeout(done, 300))
    await route.fulfill({ response: answer })
  })
  await page.getByRole("button", { name: "Approve" }).click()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect(page.getByRole("status")).toHaveText("Not approved yet")
  await expect.poll(async () => (await noteOf(page, id)).confirmed).toBe(true)
  await expect.poll(async () => (await noteOf(page, id)).confirmed).toBe(false)
  // And once more, now that nothing is on its way.
  await page.getByRole("button", { name: "Forget" }).click()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, id)).hidden).toBe(true)
  await expect.poll(async () => (await noteOf(page, id)).hidden).toBe(false)
})

/** Everything in the window lies in it, whatever its height is. */
const isInside = (page: Page) =>
  page.locator(".float").evaluate((window) => {
    const all = window.getBoundingClientRect()
    const parts = [...window.querySelectorAll(".card span, .card button, .card h1")]
    return parts
      .filter((part) => part.checkVisibility())
      .every((part) => {
        const { left, right, top, bottom } = part.getBoundingClientRect()
        return left >= all.left && right <= all.right && top >= all.top && bottom <= all.bottom
      })
  })

for (const width of [280, 320, 360]) {
  test(`in a window of ${width} pixels nothing is cut off`, async ({ page }) => {
    await page.setViewportSize({ width, height: 640 })
    const state = page.getByRole("status")
    const isAskedFor = async () => {
      const missing = async () =>
        (await page.locator(".float").boundingBox())!.height - (await wishes(page)).at(-1)!.height!
      await expect.poll(missing).toBeLessThanOrEqual(0)
      expect(await missing()).toBeGreaterThan(-1)
      expect(await isInside(page)).toBe(true)
    }
    for (const text of FIVE.slice(0, 3)) await saved(page, text)
    await expect(steps(page)).toHaveText("1 of 3")
    await isAskedFor()
    await page.getByRole("button", { name: "Menu" }).click()
    await page.getByRole("button", { name: "Dismiss" }).click()
    await expect(page.locator(".card")).toHaveCount(1)

    const old = await approved(page, "Offline charts cover the whole coast.")
    await saved(page, LONG, { replaces: [old] })
    await expect(state).toHaveText("Disagrees with “Offline charts cover the whole coast”Read all of it")
    await expect(page.getByRole("button", { name: "Compare" })).toBeVisible()
    await isAskedFor()
    await page.getByRole("button", { name: "Forget" }).click()
    await page.clock.runFor(60_000)

    await saved(page, "a".repeat(400), { title: "b".repeat(60), place: ["Projects", "c".repeat(40)] })
    await expect(state).toHaveText("Not approved yetRead all of it")
    await isAskedFor()
    await page.route("**/api/marks", (route) => route.abort())
    await page.getByRole("button", { name: "Approve" }).click()
    await expect(state).toContainText("That did not work.")
    await isAskedFor()
  })
}

test("undo brings back what an approval had hidden", async ({ page }) => {
  const old = await saved(page, "Version 4 ships in June.")
  const id = await saved(page, SENTENCE, { replaces: [old] })
  const approve = page.getByRole("button", { name: "Approve" })
  await expect(approve).toBeVisible()
  const rival = await saved(page, "Version 4 ships in July.", { replaces: [old] })
  await approve.click()
  await expect.poll(async () => (await noteOf(page, rival)).hidden).toBe(true)
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, rival)).hidden).toBe(false)
  expect((await noteOf(page, id)).confirmed).toBe(false)
})

test("it approves by itself only what was seen whole", async ({ page }) => {
  await call(page, "POST", "settings", { autoApprove: true })
  const id = await saved(page)
  await expect(page.getByText("Will be approved automatically")).toBeVisible()
  await page.clock.runFor(3000)
  await pointer(page, 100, 100)
  await expect(page.getByText("Paused")).toBeVisible()
  await page.clock.runFor(10_000)
  expect((await noteOf(page, id)).accepted).toBe(false)
  await pointer(page)
  await page.clock.runFor(3500)
  await expect(page.getByRole("status")).toHaveText("Approved")
  expect(await noteOf(page, id)).toMatchObject({ confirmed: false, accepted: true })
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, id)).accepted).toBe(false)
  await page.clock.runFor(8000)
  await expect(page.locator(".card")).toHaveCount(0)

  const long = await saved(page, LONG)
  await expect(page.getByRole("status")).toHaveText("Not approved yetRead all of it")
  await page.clock.runFor(60_000)
  await expect(page.locator(".card")).toHaveCount(0)
  expect((await noteOf(page, long)).accepted).toBe(false)
})

test("five saved memories have their time one after the other, and are approved by themselves", async ({
  page,
}) => {
  await call(page, "POST", "settings", { autoApprove: true })
  const ids: string[] = []
  for (const text of FIVE) ids.push(await saved(page, text))
  await expect(page.getByRole("heading")).toHaveText("Claude saved 5 memories")
  for (const [i, name] of NAMES.entries()) {
    await expect(current(page)).toHaveText(name)
    await expect(titles(page)).toHaveCount(3)
    await expect(steps(page)).toHaveText(`${i + 1} of 5`)
    await page.clock.runFor(6100)
    await expect(page.getByRole("status")).toHaveText("Approved")
    expect(await noteOf(page, ids[i])).toMatchObject({ confirmed: false, accepted: true })
    await page.clock.runFor(i < 4 ? 1300 : 4100)
  }
  await expect(page.locator(".card")).toHaveCount(0)
})

test("the arrows lead to all of them and to nothing else, and stay under the pointer", async ({ page }) => {
  for (const text of FIVE) await saved(page, text)
  await expect(steps(page)).toHaveText("1 of 5")
  const next = page.getByRole("button", { name: "Next", exact: true })
  await pointer(page, 300, 200)
  /** From the lower edge, which stands still. */
  const place = async () => {
    const [arrow, window] = await Promise.all([next.boundingBox(), page.locator(".float").boundingBox()])
    return [arrow!.x + arrow!.width, window!.y + window!.height - arrow!.y]
  }
  const first = await place()
  for (const [i, name] of NAMES.entries()) {
    await expect(current(page)).toHaveText(name)
    await expect(steps(page)).toHaveText(`${i + 1} of 5`)
    expect(await place()).toEqual(first)
    await next.click()
  }
  await expect(current(page)).toHaveText(NAMES[0])
  await page.getByRole("button", { name: "Previous" }).click()
  await expect(steps(page)).toHaveText("5 of 5")

  // Left alone it goes on with those that had no time of their own yet.
  await pointer(page)
  await expect(page.locator(".float")).not.toHaveAttribute("data-over")
  await page.clock.runFor(7100)
  await expect(steps(page)).toHaveText("1 of 5")
})

test("a title that is not the current one becomes it, and the current one opens the big window", async ({
  page,
}) => {
  const ids: string[] = []
  for (const text of FIVE.slice(0, 3)) ids.push(await saved(page, text))
  await page.getByRole("button", { name: NAMES[1] }).click()
  await expect(current(page)).toHaveText(NAMES[1])
  expect(await opened(page)).toBeUndefined()
  await page.getByRole("button", { name: NAMES[1] }).click()
  await expect.poll(() => opened(page)).toContain(ids[1])
})

test("after an answer the next one comes, also under the pointer", async ({ page }) => {
  const ids: string[] = []
  for (const text of FIVE.slice(0, 3)) ids.push(await saved(page, text))
  await expect(steps(page)).toHaveText("1 of 3")
  await pointer(page, 60, 300)
  await page.getByRole("button", { name: "Approve" }).click()
  await page.clock.runFor(2100)
  await expect(current(page)).toHaveText(NAMES[1])
  await page.getByRole("button", { name: "Forget" }).click()
  await page.clock.runFor(2100)
  await expect(current(page)).toHaveText(NAMES[2])
  await page.clock.runFor(20_000)
  await expect(current(page)).toHaveText(NAMES[2])
  const [first, second, third] = await Promise.all(ids.map((id) => noteOf(page, id)))
  expect([first.confirmed, second.hidden, third.confirmed || third.hidden]).toEqual([true, true, false])

  // An answer can still be taken back.
  await page.getByRole("button", { name: "Previous" }).click()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, ids[1])).hidden).toBe(false)
})

test("one that comes meanwhile joins the others and moves nothing", async ({ page }) => {
  await saved(page, FIVE[0])
  await expect(current(page)).toHaveText(NAMES[0])
  await expect(steps(page)).toHaveCount(0)
  await saved(page, FIVE[1])
  await expect(steps(page)).toHaveText("1 of 2")
  await expect(current(page)).toHaveText(NAMES[0])
  await page.clock.runFor(7100)
  await expect(current(page)).toHaveText(NAMES[1])
})

test("behind a locked screen nothing is approved", async ({ page }) => {
  await call(page, "POST", "settings", { autoApprove: true })
  await page.evaluate(() => {
    Object.defineProperty(document, "visibilityState", { get: () => "hidden" })
    document.dispatchEvent(new Event("visibilitychange"))
  })
  const id = await saved(page)
  await expect(page.locator(".card")).toHaveCount(1)
  await page.clock.runFor(60_000)
  expect((await noteOf(page, id)).accepted).toBe(false)
  await expect(page.locator(".card")).toHaveCount(1)
})

const aside = (page: Page, is: boolean) =>
  page.evaluate((is) => (window as unknown as { aside: (is: boolean) => void }).aside(is), is)

test("while the person types it steps aside, and its time stands still", async ({ page }) => {
  await call(page, "POST", "settings", { autoApprove: true })
  const id = await saved(page)
  const card = page.locator(".float")
  await expect(card).toHaveAttribute("data-visible")
  await page.clock.runFor(4000)
  await aside(page, true)
  await expect(card).not.toHaveAttribute("data-visible")
  await page.clock.runFor(60_000)
  expect((await noteOf(page, id)).accepted).toBe(false)

  await aside(page, false)
  await expect(card).toHaveAttribute("data-visible")
  await page.clock.runFor(1500)
  await expect(page.getByRole("status")).toHaveText("Will be approved automatically")
  await page.clock.runFor(1000)
  await expect(page.getByRole("status")).toHaveText("Approved")
})

test("a lookup that stepped aside comes back, but not after a long time", async ({ page }) => {
  await call(page, "POST", "pretend", { notes: [(await notesOf(page))[0].id] })
  const card = page.locator(".float")
  await expect(card).toHaveAttribute("data-visible")
  await aside(page, true)
  await page.clock.runFor(30_000)
  await aside(page, false)
  await expect(card).toHaveAttribute("data-visible")
  await aside(page, true)
  await page.clock.runFor(61_000)
  await expect(card).toHaveCount(0)
})

test("a lookup shows what the agent used, and asks for nothing", async ({ page }) => {
  const notes = (await notesOf(page)).filter(({ confirmed }) => confirmed)
  const [first, second] = [notes[0], notes.find(({ place }) => place[0] !== notes[0].place[0])!]
  await call(page, "POST", "pretend", { agent: "codex", notes: [first.id, second.id] })
  await expect(page.getByRole("heading")).toHaveText("Codex used 2 memories")
  await expect(titles(page)).toHaveText([first.title, second.title])
  await expect(page.locator(".place")).toHaveText([first, second].map(({ place }) => place.join(" › ")))
  await expect(page.getByRole("button", { name: /Approve|Forget/ })).toHaveCount(0)
  await page.getByRole("button", { name: "Open map" }).click()
  await expect.poll(() => opened(page)).toContain(first.id)
})

test("what an agent forgot can be taken back at once", async ({ page }) => {
  const { id, title } = (await notesOf(page)).find(({ confirmed }) => !confirmed)!
  await call(page, "POST", "marks", { marks: [{ id, field: "hidden", on: true }] })
  await call(page, "POST", "pretend", { tool: "forget", notes: [id] })
  await expect(page.getByRole("heading")).toHaveText("Claude forgot a memory")
  await expect(titles(page)).toHaveText(title)
  await expect(page.getByRole("status")).toHaveText("Forgotten")
  await page.getByRole("button", { name: "Undo" }).click()
  await expect(page.getByRole("status")).toHaveText("You brought it back")
  await expect.poll(async () => (await noteOf(page, id)).hidden).toBe(false)
})

test("one that was moved is shown where it is now", async ({ page }) => {
  const { id, title, place } = (await notesOf(page)).find(({ confirmed }) => confirmed)!
  await call(page, "POST", "pretend", { tool: "move", notes: [id] })
  await expect(page.getByRole("heading")).toHaveText(/^Claude (moved|changed) a memory$/)
  await expect(titles(page)).toHaveText(title)
  await expect(page.locator(".place").first()).toHaveText(place.join(" › "))
  await expect(page.locator(".actions")).toHaveCount(0)
})

test("it says which program the agent runs in, and is done when that app is gone", async ({ page }) => {
  await call(page, "POST", "settings", { autoApprove: true })
  const id = await saved(page, SENTENCE, { process: 4711 })
  await expect(page.locator(".card")).toHaveCount(1)
  expect((await wishes(page)).at(-1)).toMatchObject({ do: "show", process: 4711 })
  await page.evaluate(() => (window as unknown as { gone: () => void }).gone())
  await page.clock.runFor(10_000)
  await expect(page.locator(".card")).toHaveCount(0)
  expect((await noteOf(page, id)).accepted).toBe(false)
})

test("a button is lit only while the pointer is on it, also after a click", async ({ page }) => {
  await saved(page, FIVE[0])
  await saved(page)
  const look = (name: string) =>
    page.getByRole("button", { name }).evaluate((button) => {
      for (const change of button.getAnimations()) change.finish()
      const { color, backgroundColor } = getComputedStyle(button)
      return [color, backgroundColor]
    })
  for (const name of ["Approve", "Forget", "Next"]) {
    const { x, y, width, height } = (await page.getByRole("button", { name }).boundingBox())!
    const usual = await look(name)
    // The page hears of the pointer with a click, and not that it left. The window says both.
    await page.mouse.move(x + width / 2, y + height / 2)
    await pointer(page, x + width / 2, y + height / 2)
    expect(await look(name)).not.toEqual(usual)
    await pointer(page)
    expect(await look(name)).toEqual(usual)
  }
})

test("one that is too long is read in the big window", async ({ page }) => {
  const id = await saved(page, LONG)
  await page.getByRole("button", { name: "Read all of it" }).click()
  await expect.poll(() => opened(page)).toContain(id)
})

test("the way to the menu is always there, and lies over nothing", async ({ page }) => {
  await saved(page)
  await saved(page, LONG)
  const menu = page.getByRole("button", { name: "Menu" })
  await expect(menu).toBeVisible()
  const isClear = () =>
    menu.evaluate((button) => {
      const at = button.getBoundingClientRect()
      const others = [...document.querySelectorAll(".float button")].filter((one) => one !== button)
      return others.every((one) => {
        const { left, right, top, bottom } = one.getBoundingClientRect()
        return right <= at.left || left >= at.right || bottom <= at.top || top >= at.bottom
      })
    })
  expect(await isClear()).toBe(true)
  await menu.click()
  await expect(page.getByRole("button", { name: "Dismiss" })).toBeVisible()
  // What lies under the open menu cannot be pressed.
  const rows = page.locator(".menu button")
  const { y, height } = (await menu.boundingBox())!
  expect((await rows.first().boundingBox())!.y).toBeGreaterThanOrEqual(y + height)
})

test("the menu hides it for an hour or turns it off", async ({ page }) => {
  await saved(page)
  await page.locator(".more").click()
  await page.getByRole("button", { name: "Hide for an hour" }).click()
  await expect.poll(async () => (await wishes(page)).at(-1)?.do).toBe("end")
  const { settings } = await call<{ settings: { floatingAfter: number } }>(page, "GET", "state")
  expect(settings.floatingAfter).toBeGreaterThan((await page.evaluate(() => Date.now())) + 59 * 60_000)
})

test("two memories of the same millisecond are both shown", async ({ page }) => {
  const at = await page.evaluate(() => Date.now())
  await saved(page, "One.", { at })
  await expect(titles(page)).toHaveText("One")
  await saved(page, "Two.", { at })
  await expect(steps(page)).toHaveText("1 of 2")
})

test("the menu fits on the smallest card", async ({ page }) => {
  await saved(page, "One.")
  await page.locator(".more").click()
  const card = (await page.locator(".float").boundingBox())!
  for (const button of await page.locator(".menu button").all()) {
    const { y, height } = (await button.boundingBox())!
    expect(height).toBeGreaterThanOrEqual(32)
    expect(y).toBeGreaterThanOrEqual(card.y)
    expect(y + height).toBeLessThanOrEqual(card.y + card.height)
  }
})

test("who does not want it in screenshots keeps it out of them", async ({ page }) => {
  await saved(page)
  const shows = async () => (await wishes(page)).findLast((wish) => wish.do === "pictures")?.show
  await expect.poll(shows).toBe(true)
  await page.locator(".more").click()
  await page.getByRole("button", { name: "Hide from screenshots" }).click()
  await expect.poll(shows).toBe(false)
  const { settings } = await call<{ settings: { floatingInPictures: boolean } }>(page, "GET", "state")
  expect(settings.floatingInPictures).toBe(false)
  await page.locator(".more").click()
  await expect(page.getByRole("button", { name: "Show in screenshots" })).toBeVisible()
})

test("a drag moves the window and presses nothing", async ({ page }) => {
  const id = await saved(page)
  await page.getByRole("button", { name: "Forget" }).hover()
  await page.mouse.down()
  await page.mouse.move(200, 100, { steps: 4 })
  await page.mouse.up()
  const asked = (await wishes(page)).map((wish) => wish.do)
  expect(asked.filter((wish, i) => wish !== asked[i - 1]).slice(-3)).toEqual(["grab", "drag", "drop"])
  expect((await noteOf(page, id)).hidden).toBe(false)
})

for (const [name, text] of [
  ["a memory", SENTENCE],
  ["a long memory", LONG],
  ["an Arabic memory", "تُحفظ أوقات المد في tidemark لمدة ست ساعات فقط."],
]) {
  test(`${name} can be read by everybody, dark and light`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" })
    await call(page, "POST", "settings", { autoApprove: true })
    await saved(page, text)
    await saved(page, FIVE[0])
    await expect(page.locator(".float[data-visible]")).toBeVisible()
    for (const colorScheme of ["dark", "light"] as const) {
      await page.emulateMedia({ colorScheme })
      await expect(page.locator("html")).toHaveAttribute("data-theme", colorScheme)
      const { violations } = await new AxeBuilder({ page }).analyze()
      expect(
        violations.map(({ id, nodes }) => `${id}: ${nodes.map((node) => node.html).join(" | ")}`),
      ).toEqual([])
    }
  })
}

const rearrange = (page: Page, size = "some") =>
  call(page, "POST", "tool", { name: "rearrange", arguments: { size } })
const plans = async (page: Page) =>
  (await call<{ plans: { id: string; state: string }[] }>(page, "GET", "plans")).plans

test("a plan is shown, and is never approved here", async ({ page }) => {
  await rearrange(page)
  await expect(page.getByRole("heading").first()).toHaveText("Claude has a plan")
  await expect(page.locator(".plan-card")).toContainText("Tidemark is now called Seamark")
  await expect(page.locator(".plan-card")).toContainText("24 memories become 21")
  await expect(page.locator(".time")).toHaveCount(0)
  await expect(page.locator(".actions button")).toHaveText(["Review", "Later"])
  const { height } = (await page.locator(".float").boundingBox())!
  expect((await wishes(page)).at(-1)).toMatchObject({ do: "show", height: Math.ceil(height) })
  // It waits for the pointer, and then makes room. The plan is still there.
  await pointer(page, 100, 380)
  await page.clock.runFor(60_000)
  await expect(page.locator(".plan-card")).toBeVisible()
  await pointer(page)
  await page.clock.runFor(21_000)
  await expect(page.locator(".card")).toHaveCount(0)
  expect((await plans(page))[0].state).toBe("waiting")
})

test("a plan counts only what can still be done", async ({ page }) => {
  await rearrange(page)
  await expect(page.locator(".plan-card .sum")).toContainText("4 merged")
  const { notes } = await call<{ notes: Note[] }>(page, "GET", "map")
  const { id } = notes.find(({ title }) => title === "Works with no signal at all")!
  await call(page, "POST", "marks", { marks: [{ id, field: "hidden", on: true }] })
  await page.clock.runFor(1500)
  await expect(page.locator(".plan-card .sum")).toHaveText(
    "23 memories become 212 merged2 reworded17 moved1 goes",
  )
})

test("review opens the plan in the big window", async ({ page }) => {
  await rearrange(page)
  await page.getByRole("button", { name: "Review" }).click()
  const [{ id }] = await plans(page)
  await expect.poll(() => opened(page)).toContain(`/plan/${id}`)
})

test("a plan that is decided in the chat goes away here", async ({ page }) => {
  await rearrange(page)
  await expect(page.locator(".plan-card")).toBeVisible()
  const [{ id }] = await plans(page)
  await call(page, "POST", `plans/${id}`, { do: "refuse" })
  await page.clock.runFor(3000)
  await expect(page.locator(".card")).toHaveCount(0)
})

test("a plan that grows with single changes does so where it stands", async ({ page }) => {
  const forget = async (title: string) => {
    const { notes } = await call<{ notes: Note[] }>(page, "GET", "map")
    const { id } = notes.find((note) => note.title === title)!
    await call(page, "POST", "tool", { name: "forget", arguments: { id, waits: true } })
    await page.clock.runFor(1500)
  }
  await forget("Uses pnpm in every project")
  await expect(page.locator(".plan-card h2")).toHaveText("Uses pnpm in every project")
  await forget("Vegetarian")
  await expect(page.locator(".plan-card h2")).toHaveText("Uses pnpm in every project and 1 more")
  await expect(page.locator(".plan-card")).toContainText("2 memories go")
  await page.getByRole("button", { name: "Later" }).click()
  await page.clock.runFor(1500)
  await forget("No tracking at all")
  await expect(page.locator(".card")).toHaveCount(0)
})

test("a plan waits behind a new memory that waits for an answer", async ({ page }) => {
  await saved(page)
  await expect(page.getByRole("button", { name: "Approve" })).toBeVisible()
  await rearrange(page, "one")
  await page.clock.runFor(1500)
  await expect(page.getByRole("button", { name: "Approve" })).toBeVisible()
  await page.getByRole("button", { name: "Approve" }).click()
  await page.clock.runFor(8000)
  await expect(page.locator(".plan-card")).toContainText("The wind is in knots from now on")
  // Half shown, its words are too pale.
  await expect.poll(() => page.evaluate(() => document.getAnimations().length)).toBe(0)
  const { violations } = await new AxeBuilder({ page }).analyze()
  expect(violations).toEqual([])
})
