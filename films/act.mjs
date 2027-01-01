// Lets the real agents play the film and keeps what they said and did, and what the map was after it: node act.mjs
// The film is drawn from this log. Play it again only when the words should change. CHEAP=1 tries it with small models.

import { execFile } from "node:child_process"
import { mkdirSync, symlinkSync, writeFileSync } from "node:fs"
import { join } from "node:path"
import { promisify } from "node:util"
import { fill } from "./mara.mjs"
import {
  BRIEF,
  addTool,
  ask,
  claude,
  closeWorld,
  codex,
  makeWorld,
  nightbook,
  onlyMara,
  program,
  welcome,
  worldEnv,
} from "./world.mjs"

const MODELS = process.env.CHEAP
  ? { claude: "claude-haiku-5-5", codex: "gpt-6-luna" }
  : { claude: "claude-opus-5-6", codex: "gpt-6.3-astra" }
const TELL = "Free shipping starts at 50 euros. Remember that."
const ASK = "From what amount is shipping free?"
const CHANGE = "We raised it to 80 euros. Remember that."

/** Its name, and no network or account of the person, which Nightbook would find. */
function call(world, computer) {
  addTool(world, "scutil", `echo "${computer}"`)
  for (const tool of ["tailscale", "gh"]) addTool(world, tool, "exit 1")
  addTool(world, "nightbook", `exec "${program}" "$@"`)
}

const notesOf = async (world) => (await ask(world, "/api/map")).notes

/** What the window asks for, without where this was played. */
async function stateOf(world) {
  const state = await ask(world, "/api/state")
  return { ...state, folder: "~/.nightbook", sharing: { ...state.sharing, routes: [] } }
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
  const run = promisify(execFile)("python3", [terminal, "100", `nightbook join ${code}`, question, "y"], {
    env: worldEnv(second),
    cwd: second.home,
  })
  await said
  const { stdout } = await run
  // The code is worth nothing any more, and too long to be read.
  return JSON.parse(stdout.replaceAll(code, `${code.slice(0, 24)}…`))
}

const first = makeWorld("first")
const second = makeWorld("second")
call(first, "MacBook Pro")
call(second, "MacBook Air")
try {
  for (const file of ["CLAUDE.md", "AGENTS.md"]) writeFileSync(join(first.work, file), BRIEF)
  nightbook(first, "status")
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
  const keepMap = async () => void maps.push(await notesOf(first))
  const told = await claude(first, TELL, MODELS.claude)
  await keepMap()
  const asked = await codex(first, ASK, MODELS.codex)
  await keepMap()
  const changed = await codex(first, CHANGE, MODELS.codex, true)
  await keepMap()

  const known = new Set(maps[0].map(({ id }) => id))
  const own = maps.slice(1).map((notes) => notes.filter(({ id }) => !known.has(id)))
  console.log(JSON.stringify({ told, asked, changed, own }, null, 1))
  if (!process.env.CHEAP && own.some((notes) => notes.length !== 1))
    throw new Error("This is not one memory that changes. Play it again.")

  const [{ id }] = own.at(-1)
  const story = await ask(first, `/api/notes/${id}`)
  await ask(first, "/api/marks", { marks: [{ id, field: "confirmed", on: true }] })
  await keepMap()
  const state = await stateOf(first)

  nightbook(second, "status")
  await ask(second, "/api/settings", { floating: false, window: { started: true } })
  const terminal = await pair(first, second)
  await until(
    "the same map",
    async () => {
      const there = new Map((await notesOf(second)).map((note) => [note.id, note]))
      return maps.at(-1).every(({ id, text, confirmed }) => {
        const one = there.get(id)
        return one?.text === text && one.confirmed === confirmed
      })
    },
    30_000,
  )
  const log = {
    at,
    state,
    before: maps[0],
    own: own.map(([note]) => note),
    story,
    sessions: [told, asked, changed],
  }
  const file = process.env.CHEAP ? "/tmp/mara/cheap.json" : join(import.meta.dirname, "logs", "one-map.json")
  writeFileSync(file, JSON.stringify({ ...log, second: { state: await stateOf(second), terminal } }, null, 1) + "\n")
  console.log(file)
} finally {
  for (const world of [first, second]) closeWorld(world)
}
