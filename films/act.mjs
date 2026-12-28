// Lets the real agents play a film and keeps what they said and did: node films/act.mjs tell-one-ask-another
// The films are drawn from these logs. Run it again only when the words should change.

import { execFileSync, spawnSync } from "node:child_process"
import { cpSync, existsSync, mkdirSync, readFileSync, rmSync, symlinkSync, writeFileSync } from "node:fs"
import { join, resolve } from "node:path"
import { writePast } from "./past.mjs"
import { recordTake, TAKES } from "./takes.mjs"
import { recordWindow } from "./window.mjs"
import {
  BRIEF,
  addTool,
  ask,
  claude,
  closeWorld,
  codex,
  makeWorld,
  nightbook,
  onlyTheShop,
  openWorld,
  program,
  welcome,
  worldEnv,
} from "./world.mjs"

/** These happen in one shop, one after another, and each begins with what the one before left there. */
const SHOP = ["setup", "tell-one-ask-another", "a-fact-changes", "gift-cards", "the-window", "two-computers"]
const COMPUTER = "laptop"
const projects = ["online-store", "loyalty-card", "newsletter", "roasting-plan"]
/** What the second computer hears of in the end. */
const LEARNED = "Every order gets a free sample. Remember that."

const keep = (name, log) =>
  writeFileSync(join(import.meta.dirname, "logs", `${name}.json`), JSON.stringify(log, null, 2) + "\n")

const kept = (name) => JSON.parse(readFileSync(join(import.meta.dirname, "logs", `${name}.json`), "utf8"))

/** Where the shop is kept as a scene left it. */
const after = (name) => openWorld(join("after", name)).home

/** The shop as the scene before this one left it. */
function shopFor(name) {
  const last = SHOP[SHOP.indexOf(name) - 1]
  if (!existsSync(after(last))) throw new Error(`Play this one first: node films/act.mjs ${last}`)
  const world = openWorld(COMPUTER)
  closeWorld(world)
  rmSync(world.home, { recursive: true, force: true })
  cpSync(after(last), world.home, { recursive: true, verbatimSymlinks: true, preserveTimestamps: true })
  for (const file of ["CLAUDE.md", "AGENTS.md"]) writeFileSync(join(world.work, file), BRIEF)
  return world
}

function leaveShop(world, name) {
  closeWorld(world)
  rmSync(after(name), { recursive: true, force: true })
  cpSync(world.home, after(name), { recursive: true, verbatimSymlinks: true, preserveTimestamps: true })
}

/** Its name, and no network or account of the person, which Nightbook would find. */
function call(world, computer) {
  addTool(world, "scutil", `echo "${computer}"`)
  for (const tool of ["tailscale", "gh"]) addTool(world, tool, "exit 1")
}

const plays = {
  "tell-one-ask-another": async (world) => [
    await claude(world, world.work, "We never release on a Friday. Remember that."),
    await codex(world, "Can I release this Friday?"),
  ],
  "a-fact-changes": async (world) => [
    await claude(world, world.work, "Our delivery day is Tuesday. Remember that."),
    await claude(world, world.work, "Delivery day is now Thursday."),
    await claude(world, world.work, "Which day is delivery, and which was it before?"),
  ],
}

/** The agents are asked, each in a session of its own. */
async function talk(name) {
  const world = shopFor(name)
  nightbook(world, "status")
  try {
    await onlyTheShop(world, projects)
    const sessions = await plays[name](world)
    await onlyTheShop(world, projects)
    keep(name, { sessions, memory: await ask(world, "/api/map") })
    leaveShop(world, name)
  } finally {
    closeWorld(world)
  }
}

/** `undo` is a take of the screen. Here the same is said in this shop, and its note waits for a yes as it does there. */
async function giftCards() {
  const world = shopFor("gift-cards")
  nightbook(world, "status")
  try {
    const { notes } = await ask(world, "/api/map")
    // The small window approves a note when nobody says anything. It stays closed here, so this does what it would do.
    await ask(world, "/api/marks", { marks: notes.map(({ id }) => ({ id, field: "accepted", on: true })) })
    await claude(world, world.work, "Gift cards never expire. Remember that.")
    const [waiting] = await toReview(world)
    const { text } = kept("undo").notes[0]
    if (waiting?.text !== text || waiting.project === null)
      throw new Error(`"${waiting?.text}" (${waiting?.project}) is not "${text}" of this project. Play it again.`)
    leaveShop(world, "gift-cards")
  } finally {
    closeWorld(world)
  }
}

/** The notes that wait for a yes. */
const toReview = async (world) =>
  (await ask(world, "/api/map")).notes.filter(({ accepted, confirmed }) => !accepted && !confirmed)

/** What waits for a yes, the map, a search, and the conversation behind a note. */
async function lookAround() {
  const world = shopFor("the-window")
  nightbook(world, "status")
  const [told] = kept("tell-one-ask-another").sessions
  try {
    // Claude Code writes down its settings when it ends, and would undo what this adds to them.
    nightbook(world, "setup", "--yes")
    await ask(world, "/api/settings", { floating: false })
    await onlyTheShop(world, projects)
    const address = nightbook(world, "open", "--print").split("\n").at(-1)
    const window = await recordWindow(
      "the-window",
      address,
      { width: 904, height: 452, pointer: [0.6, 0.8], before: loaded },
      async ({ page, wait, until, move, click, type, read, stay, step }) => {
        /** Off the words. */
        const off = (x = 640, y = 150) => move(x, y)
        await wait(100)
        await stay("Did you mean this?", (await toReview(world))[0].text)
        await click(page.getByRole("button", { name: /^Approve:/ }))
        await off()
        await wait(700)
        // What it says about this lies on the notes, and goes away by itself.
        await stay("Approved")
        await until(async () => !(await page.getByText("Approved", { exact: true }).isVisible()))
        await wait(50)
        step()
        await wait(200)
        await stay(...(await ask(world, "/api/map")).notes.map(({ text }) => text))
        step()
        await wait(200)
        await type(page.getByRole("textbox", { name: "Search" }), "friday")
        await wait(900)
        const found = page.getByRole("list", { name: "Results" }).getByRole("button").first()
        await stay(found)
        await click(found)
        await off()
        await wait(300)
        step()
        await wait(200)
        await read(page.locator(".said-by"))
        await stay(page.locator(".said-by"))
        // No line is cut in half at the upper edge.
        await read(page.locator(".details-body").getByRole("button", { name: "Erase for good" }), 192)
        await stay(page.locator(".part").first())
        await click(page.getByText("Open the conversation"))
        await until(() => page.getByText(told.events.at(-1).text, { exact: true }).last().isVisible())
        // It goes to the sentence by itself, and only then can it be moved.
        await wait(300)
        await read(page.locator(".details-body p").first(), 192)
        await off(560, 400)
        await wait(300)
        await stay("You", told.events[0].text, "Claude Code", told.events.at(-1).text)
      },
    )
    keep("the-window", { window })
    leaveShop(world, "the-window")
  } finally {
    closeWorld(world)
  }
}

/**
 * Two computers with one memory. Both are made up, and what one puts into its shared folder the other finds in its own,
 * because both are the same folder of this computer.
 */
async function meet() {
  const laptop = shopFor("two-computers")
  const desktop = makeWorld("desktop")
  call(desktop, "Desktop")
  mkdirSync(join(laptop.home, "Shared"))
  symlinkSync(join(laptop.home, "Shared"), join(desktop.home, "Shared"))
  const notes = async (world) => (await ask(world, "/api/map")).notes
  const low = 424
  try {
    for (const world of [laptop, desktop]) nightbook(world, "status")
    const { agents } = await ask(laptop, "/api/state")
    if (agents.some(({ installed, connected }) => installed && !connected)) throw new Error("An agent is not connected")
    const onlyTheirs = async () => {
      for (const world of [laptop, desktop]) await onlyTheShop(world, projects)
    }
    await onlyTheirs()
    const known = (await notes(laptop)).length

    const addresses = [laptop, desktop].map((world) => nightbook(world, "open", "--print").split("\n").at(-1))
    let session
    let met
    const size = { width: 452, height: 476, shown: 624, gap: 32 }
    const window = await recordWindow(
      "two-computers",
      addresses,
      {
        ...size,
        pointer: [0.6, 0.9],
        before: async (first, second) => {
          await loaded(first, second)
          for (const page of [first, second]) await page.evaluate(ownClipboard)
          await first.getByRole("button", { name: "Settings" }).click()
          // Not so far up that the folder of this made-up computer would be in the picture.
          await first.locator("#computers").evaluate((section) => {
            section.scrollIntoView()
            section.closest(".page").scrollTop -= 80
          })
        },
      },
      async ({ pages: [first, second], frame, wait, until, move, click, keys, step, stay, resting }) => {
        const button = (page, name) => page.getByRole("button", { name, exact: typeof name === "string" })
        const sees = (page, title) => () => page.getByRole("heading", { name: title }).isVisible()
        const lead = (page) => page.locator(".lead").first()
        await wait(300)
        await click(button(first, "Add a computer"))
        await until(() => button(first, /A folder/).isVisible())
        await wait(700)
        await stay("How should they reach each other?", lead(first))
        await click(button(first, /A folder/))
        await wait(500)
        await keys(first, "~/Shared")
        await wait(200)
        await stay("~/Shared")
        await click(button(first, "Use it"))
        await until(sees(first, "Paste this on the new computer"))
        await wait(700)
        await stay("Paste this on the new computer")
        await click(button(first, "Copy the code"))
        await wait(300)
        await stay("Copied")

        step()
        await wait(100)
        await click(button(second, "I have a code from another computer"))
        await move(size.width + size.gap + 330, 420)
        await wait(500)
        await stay("Paste the code", lead(second))
        // The program would go on at once. It waits until the code in the field could be seen.
        let goOn
        const seen = new Promise((done) => (goOn = done))
        await second.route("**/api/**", async (route) => {
          if (route.request().method() === "POST") await seen
          await route.continue()
        })
        const code = await first.evaluate(() => window.copied)
        await second.getByRole("textbox", { name: "Code" }).evaluate(paste, code)
        await wait(1000)
        await stay(code)
        goOn()
        for (const page of [first, second]) await until(sees(page, "Same three numbers?"))
        await wait(250)
        step()
        await wait(250)
        await stay("Same three numbers?", lead(first), first.locator(".numbers"))
        await click(button(first, "They are the same"))
        await wait(500)
        await stay("Almost there", lead(first))
        await click(button(second, "They are the same"))
        await until(sees(first, "Desktop is in"))
        await until(sees(second, "This computer is in"))
        await until(async () => (await notes(desktop)).length === known)
        // Until its first report is there, Laptop says that it has not heard from Desktop yet.
        await until(async () =>
          (await ask(laptop, "/api/state")).sharing.computers.every(({ you, seen }) => you || seen),
        )
        await wait(250)
        step()
        await move(size.width + size.gap + 330, 440)
        await stay("Desktop is in", lead(first))

        // The next page of the film: both maps, in lower windows.
        await button(first, "Later").click()
        await until(() => button(first, "Close settings").isVisible())
        await button(first, "Close settings").click()
        await button(second, "Open the map").click()
        for (const page of [first, second]) {
          await page.setViewportSize({ width: size.width, height: low })
          await page.mouse.move(2, 2)
          await until(() => page.getByRole("tab", { name: "Notes" }).isVisible())
          await page.clock.runFor(3000)
        }
        met = await frame()
        // The note can be on both before the film shows its words. So the second window waits until the first has shown it.
        resting.add(second)
        session = await claude(laptop, join(laptop.home, "online-store"), LEARNED)
        for (const page of [first, second]) {
          resting.delete(page)
          await until(() => page.getByText("Did you mean this?").isVisible())
          step()
          await wait(1500)
          await stay("Did you mean this?", (await toReview(laptop))[0].text)
        }
      },
    )
    await onlyTheirs()
    const scale = size.shown / size.width
    keep("two-computers", {
      session: { ...session, prompt: LEARNED },
      window: { ...window, met, low: low * scale },
    })
  } finally {
    for (const world of [laptop, desktop]) closeWorld(world)
  }
}

/** The film begins when the map is there. */
async function loaded(...pages) {
  for (const page of pages) {
    await page.waitForLoadState("networkidle").catch(() => {})
    await page.clock.runFor(3000)
  }
}

/** Runs in the page: what is copied stays there, and does not take the place of what the person has copied. */
function ownClipboard() {
  navigator.clipboard.writeText = async (text) => void (window.copied = text)
}

/** Runs in the page: what the keys for pasting do. */
function paste(field, text) {
  const clipboardData = new DataTransfer()
  clipboardData.setData("text", text)
  field.dispatchEvent(new ClipboardEvent("paste", { clipboardData, bubbles: true, cancelable: true }))
}

/** Installs Nightbook with the line from the README on a computer with past sessions, and opens its window. */
async function setUp() {
  const world = makeWorld(COMPUTER)
  call(world, "Laptop")
  writePast(world)
  const line = "curl -fsSL https://raw.githubusercontent.com/AradHajari/nightbook/main/install.sh | sh"
  // This checkout stands in for the address and the release, so that the film shows the version that is here.
  const here = resolve(import.meta.dirname, "..")
  addTool(
    world,
    "curl",
    `case "$*" in *raw.githubusercontent.com*) cat "${here}/install.sh" ;; *) exec /usr/bin/curl "$@" ;; esac`,
  )
  const releases = join(world.home, ".release")
  const file = "nightbook-aarch64-apple-darwin.tar.gz"
  mkdirSync(releases)
  execFileSync("tar", ["-czf", join(releases, file), "-C", join(program, ".."), "nightbook"])
  writeFileSync(join(releases, "SHA256SUMS"), execFileSync("shasum", ["-a", "256", file], { cwd: releases }))
  try {
    const questions = [
      "Connect Claude Code? [Y/n] ",
      "Connect Codex? [Y/n] ",
      "Show what agents remember in a small window for a few seconds? [y/N] ",
    ].flatMap((question) => [question, "y"])
    const env = { ...worldEnv(world), NIGHTBOOK_RELEASES: `file://${releases}` }
    const terminal = join(import.meta.dirname, "terminal.py")
    const screen = execFileSync("python3", [terminal, "58", line, ...questions], {
      env,
      cwd: world.home,
      encoding: "utf8",
    })
    // The browser may not open here, so setup prints the address it would have opened. That is where the film goes on.
    let address
    const events = JSON.parse(screen).map(({ kind, text }) => ({
      kind,
      text: text.replace(/^http:\S+\n/m, (found) => ((address = found.trim()), "")),
    }))
    // The small window would come on the screen of the person who runs this.
    await ask(world, "/api/settings", { floating: false })
    const window = await recordWindow(
      "setup",
      address,
      { width: 778, height: 414, pointer: [0.62, 0.86], before: loaded },
      async ({ page, wait, move, click, read, stay }) => {
        await wait(700)
        await click(page.getByText("Free shipping from 40 dollars").first())
        await move(520, 360)
        await wait(400)
        await stay(page.locator(".details-body h2"), page.locator(".details-body p").first())
        // No line is cut in half at the upper edge.
        await read(page.locator(".details-body").getByRole("button", { name: "Forget conversation" }), 184)
        await stay("You Show free shipping in the cart from 40 dollars on. Claude Code", page.getByText("Done. The cart now says"))
      },
    )
    keep("setup", { terminal: events, window })
    await welcome(world, [...projects.map((project) => join(world.home, project))])
    leaveShop(world, "setup")
  } finally {
    closeWorld(world)
  }
}

const [scene] = process.argv.slice(2)
const scenes = {
  setup: setUp,
  "gift-cards": giftCards,
  "the-window": lookAround,
  "two-computers": meet,
  ...Object.fromEntries(Object.keys(plays).map((name) => [name, () => talk(name)])),
  ...Object.fromEntries(TAKES.map((name) => [name, async () => keep(name, await recordTake(name))])),
}
if (!scenes[scene]) throw new Error(`There is no scene called ${scene}. There are: ${Object.keys(scenes).join(", ")}`)
await scenes[scene]()
