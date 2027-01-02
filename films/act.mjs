// Lets the real agents play the film and keeps what they said and did, and what the map was after it: node act.mjs
// The film is drawn from this log. Play it again only when the words should change. CHEAP=1 tries it with small models.

import { execFile } from "node:child_process"
import { mkdirSync, symlinkSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { promisify } from "node:util"
import { fill } from "./mara.mjs"
import {
  BRIEF,
  PLACE,
  addTool,
  ask,
  claude,
  closeWorld,
  codex,
  makeWorld,
  onlyMara,
  program,
  vixi,
  welcome,
  worldEnv,
} from "./world.mjs"

const MODELS = process.env.CHEAP
  ? { claude: "claude-haiku-5-5", codex: "gpt-6-luna" }
  : { claude: "claude-opus-5-6", codex: "gpt-6.3-astra" }
const TELL = "Free shipping starts at 50 euros. Remember that."
const ASK = "From what amount is shipping free?"
const CHANGE = "We raised it to 80 euros. Remember that."
const TIDY = "My shop notes got messy. Tidy up."

/** Its name, and no network or account of the person, which Vixi Memory would find. */
function call(world, computer) {
  addTool(world, "scutil", `echo "${computer}"`)
  for (const tool of ["tailscale", "gh"]) addTool(world, tool, "exit 1")
  addTool(world, "vixi-memory", `exec "${program}" "$@"`)
}

const notesOf = async (world) => (await ask(world, "/api/map")).notes

/** What the small window does with automatic approval: what was shown there and nobody said no to is approved. */
async function accept(world) {
  const marks = (await notesOf(world))
    .filter(({ confirmed, accepted }) => !confirmed && !accepted)
    .map(({ id }) => ({ id, field: "accepted", on: true }))
  await ask(world, "/api/marks", { marks })
}

/** What the program gives to a card in a chat about the last change, and how the memory was after it. */
async function tidied(world, before) {
  const { activity } = await ask(world, "/api/activity")
  const did = activity.filter(({ tool, plan }) => tool === "rearrange" && plan)
  if (did.length !== 1) throw new Error(`Claude rearranged ${did.length} times. Play it again.`)
  const { process: _, ...call } = did[0]
  await accept(world)
  const plan = await ask(world, `/api/plans/${call.plan.id}`)
  if (plan.groups.some(({ undone, outdated }) => undone || outdated)) throw new Error("Undo would not take it all back")
  const now = await notesOf(world)
  const old = new Map(before.map((note) => [note.id, note.changed]))
  const gone = before.filter(({ id }) => !now.some((note) => note.id === id)).map(({ id }) => id)
  const notes = now.filter(({ id, changed }) => old.get(id) !== changed)
  const after = new Set(plan.groups.flatMap((group) => group.after.map(({ id }) => id)))
  if (notes.some(({ id }) => !after.has(id))) throw new Error("Claude also did something else. Play it again.")
  return { call, plan, gone, notes }
}

/** What the window asks for, without where this was played. */
async function stateOf(world) {
  const state = await ask(world, "/api/state")
  return { ...state, folder: "~/.vixi/memory", sharing: { ...state.sharing, routes: [] } }
}

async function until(what, isThere, time = 600_000) {
  const end = Date.now() + time
  while (!(await isThere())) {
    if (Date.now() > end) throw new Error(`Waited too long for ${what}`)
    await new Promise((done) => setTimeout(done, 300))
  }
}

/** The second computer joins with the code of the first, in its terminal. Both are this one, with a folder in common. */
async function pair(first, second) {
  const shared = join(first.home, "Shared")
  mkdirSync(shared)
  symlinkSync(shared, join(second.home, "Shared"))
  await ask(first, "/api/sharing/routes", { kind: "folder", value: shared })
  const { code } = await ask(first, "/api/sharing/invite", {})
  const compare = async () => (await ask(first, "/api/sharing/pairing")).stage === "compare"
  const said = until("the numbers", compare).then(() => ask(first, "/api/sharing/answer", { same: true }))
  const question = "show the same numbers? [y/N] "
  const terminal = join(import.meta.dirname, "terminal.py")
  const run = promisify(execFile)("python3", [terminal, "100", `vixi-memory join ${code}`, question, "y"], {
    env: worldEnv(second),
    cwd: second.home,
  })
  await said
  const { stdout } = await run
  // The code is worth nothing any more, and too long to be read.
  return JSON.parse(stdout.replaceAll(code, `${code.slice(0, 26)}…`))
}

const first = makeWorld("first")
const second = makeWorld("second")
call(first, "MacBook Pro")
call(second, "MacBook Air")
try {
  for (const file of ["CLAUDE.md", "AGENTS.md"]) writeFileSync(join(first.work, file), BRIEF)
  vixi(first, "status")
  await ask(first, "/api/settings", { floating: false, window: { started: true } })
  await fill(first)
  await ask(first, "/api/models", { on: true })
  await until("the search models", async () => {
    const { models } = await ask(first, "/api/state")
    return models.state === "ready" && !models.waiting
  })
  await onlyMara(first)
  await welcome(first)

  const at = Date.now()
  const maps = [await notesOf(first)]
  const known = new Set(maps[0].map(({ id }) => id))
  const own = () => maps.slice(1).map((notes) => notes.filter(({ id }) => !known.has(id)))
  const keepMap = async () => {
    await accept(first)
    maps.push(await notesOf(first))
    const news = own().at(-1)
    const isSame = maps[0].every(({ id }) => maps.at(-1).some((note) => note.id === id))
    if (news.length !== 1 || !isSame) throw new Error("This is not one memory that changes. Play it again.")
  }
  const told = await claude(first, TELL, MODELS.claude)
  await keepMap()
  const asked = await codex(first, ASK, MODELS.codex)
  await keepMap()
  const changed = await codex(first, CHANGE, MODELS.codex, true)
  await keepMap()

  console.log(JSON.stringify([told, asked, changed], null, 1))

  const messy = await claude(first, TIDY, MODELS.claude)
  console.log(JSON.stringify(messy, null, 1))
  const tidy = await tidied(first, maps.at(-1))
  console.log(JSON.stringify(tidy.plan.groups, null, 1))
  const last = await notesOf(first)
  const state = await stateOf(first)

  vixi(second, "status")
  await ask(second, "/api/settings", { floating: false, window: { started: true } })
  const terminal = await pair(first, second)
  await until(
    "the same map",
    async () => {
      const there = new Map((await notesOf(second)).map((note) => [note.id, note]))
      return there.size === last.length && last.every(({ id, text }) => there.get(id)?.text === text)
    },
    30_000,
  )
  const log = {
    at,
    state,
    before: maps[0],
    own: own().map(([note]) => note),
    tidy,
    sessions: [told, asked, changed, messy],
  }
  const file = process.env.CHEAP ? join(PLACE, "cheap.json") : join(import.meta.dirname, "logs", "one-map.json")
  writeFileSync(file, JSON.stringify({ ...log, second: { state: await stateOf(second), terminal } }, null, 1) + "\n")
  console.log(file)
} finally {
  for (const world of [first, second]) closeWorld(world)
}
