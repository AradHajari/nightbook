import AxeBuilder from "@axe-core/playwright"
import { expect, type Page } from "@playwright/test"
import { test } from "./test"

type Wish = { do: string; height?: number; url?: string; show?: boolean }
type Note = { id: string; text: string; confirmed: boolean; accepted: boolean; hidden: boolean }

const PROJECT = "github.com/maralind/tidemark"
const SENTENCE = "Version 4 ships before the harbour fair on 12 May."
const LONG = "The release goes out on Tuesday mornings after the sailing club has tried it. ".repeat(12)

const wishes = (page: Page) => page.evaluate(() => (window as unknown as { asked: Wish[] }).asked)
const pointer = (page: Page, ...at: number[]) =>
  page.evaluate((at) => (window as unknown as { pointer: (...at: number[]) => void }).pointer(...at), at)

async function call<T>(page: Page, method: string, path: string, body?: object): Promise<T> {
  const headers = {
    Authorization: `Bearer ${await page.evaluate(() => sessionStorage.getItem("nightbook.token"))}`,
  }
  return (await page.request.fetch(`/api/${path}`, { method, headers, data: body })).json()
}

const steps = (page: Page) => page.getByRole("group")
const caption = (page: Page) => page.locator(".large button")
const saved = async (page: Page, text = SENTENCE, more = {}) =>
  (await call<{ id: string }>(page, "POST", "pretend", { text, project: PROJECT, ...more })).id
const noteOf = async (page: Page, id: string) => (await call<{ note: Note }>(page, "GET", `notes/${id}`)).note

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

test("a new note is shown, waits for the pointer, and goes by itself", async ({ page }) => {
  const id = await saved(page)
  await expect(page.getByText("Claude Code saved · tidemark")).toBeVisible()
  await expect(page.getByRole("button", { name: SENTENCE, exact: true })).toBeVisible()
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
  await expect(page.getByRole("status")).toHaveText("Waits for your yes")
  await expect.poll(async () => (await noteOf(page, id)).confirmed).toBe(true)
  await expect.poll(async () => (await noteOf(page, id)).confirmed).toBe(false)
  // And once more, now that nothing is on its way.
  await page.getByRole("button", { name: "Forget" }).click()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, id)).hidden).toBe(true)
  await expect.poll(async () => (await noteOf(page, id)).hidden).toBe(false)
})

test("nothing in the small window is cut off or lies over its edge", async ({ page }) => {
  const old = await saved(page, "Offline charts cover the whole coast.", { confirmed: true })
  const isInside = () =>
    page.locator(".small").evaluate((row) => {
      const { right } = row.getBoundingClientRect()
      return [...row.children].every((part) => part.getBoundingClientRect().right <= right + 0.5)
    })
  await saved(page, "Offline charts cover 10 kilometres.", { replaces: [old] })
  await expect(page.getByRole("button", { name: "Approve" })).toBeVisible()
  await page.clock.runFor(60_000)
  await expect(page.locator(".card")).toHaveCount(0)
  await saved(page, LONG, { replaces: [old] })
  await expect(page.getByRole("status")).toHaveText("Disagrees with another note")
  expect(await isInside()).toBe(true)
  await expect(page.getByRole("button", { name: "Compare" })).toBeVisible()
  await page.getByRole("button", { name: "Forget" }).click()
  await saved(page, LONG)
  await expect(page.getByRole("status")).toHaveText("Waits for your yes")
  expect(await isInside()).toBe(true)
  await page.route("**/api/marks", (route) => route.abort())
  await page.getByRole("button", { name: "Approve" }).click()
  await expect(page.getByRole("status")).toContainText("That did not work.")
  expect(await isInside()).toBe(true)
  await expect(page.getByRole("button", { name: "Open" })).toBeVisible()
})

test("in the narrowest window everything of several notes is there", async ({ page }) => {
  await page.setViewportSize({ width: 280, height: 460 })
  for (const text of FIVE.slice(0, 2)) await saved(page, text)
  await expect(steps(page)).toHaveText("1 of 2 saved")
  const card = (await page.locator(".float").boundingBox())!
  expect((await wishes(page)).at(-1)).toMatchObject({ do: "show", height: Math.ceil(card.height) })
  for (const button of await page.locator(".actions button").all()) {
    const { x, y, width, height } = (await button.boundingBox())!
    expect(x).toBeGreaterThanOrEqual(card.x)
    expect(x + width).toBeLessThanOrEqual(card.x + card.width)
    expect(y + height).toBeLessThanOrEqual(card.y + card.height)
  }
})

test("undo brings back what an approval had hidden", async ({ page }) => {
  const old = await saved(page, "Version 4 ships in June.", { confirmed: true })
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
  await expect(page.getByText("Approves by itself")).toBeVisible()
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
  await expect(page.getByRole("status")).toHaveText("Waits for your yes")
  await expect(page.getByRole("button", { name: "Read the whole note" })).toBeVisible()
  await page.clock.runFor(60_000)
  await expect(page.locator(".card")).toHaveCount(0)
  expect((await noteOf(page, long)).accepted).toBe(false)
})

const FIVE = ["One comes first.", "Two is next.", "Three.", LONG.slice(0, 77), "Five."]

test("five saved notes have their time one after the other, and are approved by themselves", async ({
  page,
}) => {
  await call(page, "POST", "settings", { autoApprove: true })
  const ids: string[] = []
  for (const text of FIVE) ids.push(await saved(page, text))
  await expect(page.getByText("Claude Code saved 5 notes · tidemark")).toBeVisible()
  for (const [i, text] of FIVE.entries()) {
    await expect(caption(page)).toHaveText(text)
    await expect(steps(page)).toHaveText(`${i + 1} of 5 saved`)
    await page.clock.runFor(6100)
    await expect(page.getByRole("status")).toHaveText("Approved")
    expect(await noteOf(page, ids[i])).toMatchObject({ confirmed: false, accepted: true })
    await page.clock.runFor(i < 4 ? 1300 : 4100)
  }
  await expect(page.locator(".card")).toHaveCount(0)
})

test("the arrows lead to all of them and to what lies around, and skip nothing", async ({ page }) => {
  for (const text of FIVE) await saved(page, text)
  await expect(steps(page)).toHaveText("1 of 5 saved")
  const next = page.getByRole("button", { name: "Next", exact: true })
  const place = (await next.boundingBox())!
  const seen = new Set([await caption(page).innerText()])
  await next.hover()
  await pointer(page, 300, 200)
  for (let n = 2; n <= 5 + 14; n++) {
    await next.click()
    await expect(steps(page)).toHaveText(n <= 5 ? `${n} of 5 saved` : `${n - 5} of 14 nearby`)
    seen.add(await caption(page).innerText())
    // It can be pressed again and again without looking.
    const { y, x, width } = (await next.boundingBox())!
    expect([y, x + width]).toEqual([place.y, place.x + place.width])
  }
  expect(seen.size).toBe(19)
  await next.click()
  await expect(caption(page)).toHaveText(FIVE[0])
  await page.getByRole("button", { name: "Previous" }).click()
  await expect(steps(page)).toHaveText("14 of 14 nearby")

  // Left alone it goes on with those that had no time of their own yet.
  await pointer(page)
  await expect(page.locator(".float")).not.toHaveAttribute("data-over")
  await page.clock.runFor(12_000)
  await expect(steps(page)).toHaveText("1 of 5 saved")
})

test("after an answer the next one comes, also under the pointer", async ({ page }) => {
  const ids: string[] = []
  for (const text of FIVE.slice(0, 3)) ids.push(await saved(page, text))
  await expect(steps(page)).toHaveText("1 of 3 saved")
  await pointer(page, 60, 300)
  await page.getByRole("button", { name: "Approve", exact: true }).click()
  await page.clock.runFor(2100)
  await expect(caption(page)).toHaveText(FIVE[1])
  await page.getByRole("button", { name: "Forget" }).click()
  await page.clock.runFor(2100)
  await expect(caption(page)).toHaveText(FIVE[2])
  await page.clock.runFor(20_000)
  await expect(caption(page)).toHaveText(FIVE[2])
  const [first, second, third] = await Promise.all(ids.map((id) => noteOf(page, id)))
  expect([first.confirmed, second.hidden, third.confirmed || third.hidden]).toEqual([true, true, false])

  // An answer can still be taken back.
  await page.getByRole("button", { name: "Previous" }).click()
  await page.getByRole("button", { name: "Undo" }).click()
  await expect.poll(async () => (await noteOf(page, ids[1])).hidden).toBe(false)
})

test("a note that comes meanwhile joins the others and moves nothing", async ({ page }) => {
  await saved(page, FIVE[0])
  await expect(caption(page)).toHaveText(FIVE[0])
  await expect(steps(page)).toHaveText("14 nearby")
  await saved(page, FIVE[1])
  await expect(steps(page)).toHaveText("1 of 2 saved")
  await expect(caption(page)).toHaveText(FIVE[0])
  await page.clock.runFor(7100)
  await expect(caption(page)).toHaveText(FIVE[1])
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
  await expect(page.getByRole("status")).toHaveText("Approves by itself")
  await page.clock.runFor(1000)
  await expect(page.getByRole("status")).toHaveText("Approved")
})

test("a lookup that stepped aside comes back, but not after a long time", async ({ page }) => {
  const { notes } = await call<{ notes: Note[] }>(page, "GET", "map")
  await call(page, "POST", "pretend", { notes: [notes[0].id], project: PROJECT })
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

test("a lookup shows the best note, and a click opens it in the big window", async ({ page }) => {
  const { notes } = await call<{ notes: Note[] }>(page, "GET", "map")
  const ids = ["Tide times", "Forecasts older"].map((text) => notes.find((n) => n.text.startsWith(text))!)
  const found = { agent: "codex", project: PROJECT, notes: ids.map(({ id }) => id) }
  await call(page, "POST", "pretend", found)
  await expect(page.getByText("Codex found · tidemark")).toBeVisible()
  await expect(page.locator(".fan li")).toHaveText([/^Tide times/, /^Forecasts older/])
  await expect(steps(page)).toHaveText("1 of 2 found")
  await page.getByRole("button", { name: ids[0].text, exact: true }).click()
  await expect
    .poll(async () => (await wishes(page)).find((wish) => wish.do === "open")?.url)
    .toContain(ids[0].id)
})

test("names below each other that begin alike show where they differ", async ({ page }) => {
  const store = "Harbor Coffee's online store"
  const texts = [`${store} ships free from 40 dollars.`, `${store} ships on Tuesdays and Thursdays.`]
  for (const text of texts) await saved(page, text)
  // The menu leaves the first one less room.
  await expect(page.locator(".fan li")).toHaveText([/^…free from/, /^…on Tuesdays/])
  await expect(page.locator(".fan li button").first()).toHaveAccessibleDescription(texts[0])
})

test("pointing at a star shows what it says and moves nothing, and a click opens it", async ({ page }) => {
  await saved(page)
  const star = page.locator(".fan li button").nth(1)
  const { x, y } = (await star.boundingBox())!
  const heights = async () =>
    (await wishes(page)).flatMap((wish) => (wish.do === "show" ? [wish.height] : []))
  const [name, height] = [await star.getAttribute("aria-description"), (await heights()).at(-1)]
  const names = await page.locator(".fan").innerText()
  await pointer(page, x + 40, y + 10)
  await expect(page.locator(".large p")).toHaveText(name!)
  expect(await page.locator(".fan").innerText()).toBe(names)
  await expect(page.getByRole("button", { name: SENTENCE, exact: true })).toBeHidden()
  await pointer(page)
  await expect(page.locator(".large p")).toHaveCount(0)
  expect(new Set(await heights())).toEqual(new Set([height]))
  await star.click()
  await expect
    .poll(async () => (await wishes(page)).find((wish) => wish.do === "open")?.url)
    .toContain("note")
})

test("the line below says what became of the note that is pointed at, and which one it is", async ({
  page,
}) => {
  const { notes } = await call<{ notes: Note[] }>(page, "GET", "map")
  const marks = notes.map(({ id }) => ({ id, field: "confirmed", on: true }))
  await call(page, "POST", "marks", { marks })
  await saved(page)
  const state = page.getByRole("status")
  await expect(state).toHaveText("Waits for your yes")
  const { x, y } = (await page.locator(".fan li button").nth(1).boundingBox())!
  await pointer(page, x + 40, y + 10)
  await expect(state).toHaveText("Approved by you")
  await expect(steps(page)).toHaveText("1 of 14 nearby")
  await pointer(page)
  await expect(state).toHaveText("Waits for your yes")
  await expect(steps(page)).toHaveText("14 nearby")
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

test("of a conversation it shows the sentence that matched, as it was said", async ({ page }) => {
  const { sessions } = await call<{ sessions: { id: string }[] }>(page, "GET", "sessions")
  const talk = await call<{ messages: { id: string; text: string }[] }>(
    page,
    "GET",
    `sessions/${sessions[0].id}`,
  )
  const { id, text } = talk.messages[0]
  const sentence = text.split("\n")[0].slice(0, 60)
  const passage = `${id}.0.${sentence.length}`
  await call(page, "POST", "pretend", { sessions: [sessions[0].id], passage })
  await expect(page.getByText("Claude Code found")).toBeVisible()
  await page.getByRole("button", { name: sentence }).click()
  await expect.poll(async () => (await wishes(page)).find((wish) => wish.do === "open")?.url).toContain(id)
})

test("a button is lit only while the pointer is on it, also after a click", async ({ page }) => {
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

test("a note that is too long is opened by the words that say so", async ({ page }) => {
  const id = await saved(page, LONG)
  await page.getByRole("button", { name: "Read the whole note" }).click()
  await expect.poll(async () => (await wishes(page)).find((wish) => wish.do === "open")?.url).toContain(id)
})

test("the way to the menu is always there, and lies over nothing", async ({ page }) => {
  await saved(page)
  await call(page, "POST", "pretend", { text: LONG, project: PROJECT })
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

test("two notes of the same millisecond are both shown", async ({ page }) => {
  const at = await page.evaluate(() => Date.now())
  await saved(page, "One.", { at })
  await expect(page.getByRole("button", { name: "One.", exact: true })).toBeVisible()
  await saved(page, "Two.", { at })
  await expect(steps(page)).toContainText("1 of 2")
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

for (const [name, text, more] of [
  ["a note", SENTENCE, {}],
  ["a long note", LONG, {}],
  ["an Arabic note", "تُحفظ أوقات المد في tidemark لمدة ست ساعات فقط.", {}],
] as const) {
  test(`${name} can be read by everybody, dark and light`, async ({ page }) => {
    await page.emulateMedia({ reducedMotion: "reduce" })
    await call(page, "POST", "settings", { autoApprove: true })
    await saved(page, text, more)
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
