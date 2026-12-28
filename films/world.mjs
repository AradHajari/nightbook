// A small made-up world for the films: a shop called Harbor Coffee, with its own home folder, its own Nightbook and
// its own settings for every agent. Nothing in it touches the memory or the settings of the person who runs this.

import { execFile, spawn, spawnSync } from "node:child_process"
import { randomUUID } from "node:crypto"
import {
  chmodSync,
  existsSync,
  mkdirSync,
  readFileSync,
  readdirSync,
  realpathSync,
  rmSync,
  symlinkSync,
  writeFileSync,
} from "node:fs"
import { homedir } from "node:os"
import { basename, join, resolve } from "node:path"
import { promisify } from "node:util"

const root = resolve(import.meta.dirname, "..")
export const program = join(root, "target/release/nightbook")

/** What the agents are told about their work. */
export const BRIEF =
  "The online store of Harbor Coffee.\n\nAnswer in one short sentence, at most ten words.\nKeep notes just as short and plain, and for this project only.\n"

/** Paths can be seen in a terminal, so they are short and belong to nobody. */
const PLACE = process.env.HARBOR ?? "/tmp/harbor"
/** The search models are downloaded once and kept between runs. */
const MODELS = "/tmp/harbor-models"

/** Where everything of a world is, also of one that was made before. */
export function openWorld(name, home = join(PLACE, name)) {
  return {
    home,
    work: join(home, "online-store"),
    nightbook: join(home, ".nightbook"),
    claude: join(home, ".claude"),
    codex: join(home, ".codex"),
    tools: join(home, ".tools"),
    program,
  }
}

export function makeWorld(name, place, build = program) {
  const world = { ...openWorld(name, place), program: build }
  const { home } = world
  closeWorld(world)
  rmSync(home, { recursive: true, force: true })
  for (const folder of [world.work, world.nightbook, world.claude, world.codex, world.tools, MODELS])
    mkdirSync(folder, { recursive: true })
  // Nightbook asks macOS for the name of the computer.
  addTool(world, "scutil", 'echo "Harbor Coffee"')
  symlinkSync(MODELS, join(world.nightbook, "models"))
  return world
}

/** Puts a program in front of the one of the same name. */
export function addTool(world, name, script) {
  writeFileSync(join(world.tools, name), `#!/bin/sh\n${script}\n`)
  chmodSync(join(world.tools, name), 0o755)
}

/** What every program in the made-up world gets to see. Nothing else of the real one is passed on. */
export function worldEnv(world) {
  return {
    HOME: world.home,
    PATH: `${world.tools}:${world.home}/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin`,
    LANG: "en_US.UTF-8",
    TERM: "xterm-256color",
    COLORTERM: "truecolor",
    NIGHTBOOK_HOME: world.nightbook,
    CLAUDE_CONFIG_DIR: world.claude,
    CODEX_HOME: world.codex,
    // Nothing may open in the browser of the person who runs this.
    NIGHTBOOK_NO_BROWSER: "1",
    ...world.env,
  }
}

export function nightbook(world, ...args) {
  const run = spawnSync(world.program, args, { env: worldEnv(world), cwd: world.work, encoding: "utf8" })
  if (run.status !== 0) throw new Error(run.stderr || run.stdout)
  return run.stdout.trim()
}

/** Everything the program knows, over the same local API its window uses. */
export async function ask(world, path, body) {
  const { port, token } = JSON.parse(readFileSync(join(world.nightbook, "process.json"), "utf8"))
  const headers = { Authorization: `Bearer ${token}`, "Content-Type": "application/json" }
  const answer = await fetch(`http://127.0.0.1:${port}${path}`, {
    method: body ? "POST" : "GET",
    headers,
    body: body && JSON.stringify(body),
  })
  if (!answer.ok) throw new Error(`${path}: ${await answer.text()}`)
  return answer.json()
}

/** Stops everything if Nightbook knows more than this shop, before anybody or any model gets to see it. */
export async function onlyTheShop(world, folders) {
  const { projects } = await ask(world, "/api/map")
  const strange = projects.filter(({ name }) => !folders.map((folder) => basename(folder)).includes(name))
  if (strange.length) throw new Error(`Nightbook knows ${strange.length} projects that are not of the shop`)
}

export function closeWorld(world) {
  if (existsSync(join(world.nightbook, "process.json"))) spawnSync(world.program, ["stop"], { env: worldEnv(world) })
  // The sign-in is only borrowed.
  rmSync(join(world.codex, "auth.json"), { force: true })
}

/** Runs a program and hands over each line of JSON it prints, with the time since the start. */
function lines(command, args, options, take) {
  return new Promise((done, fail) => {
    const start = Date.now()
    const child = spawn(command, args, { ...options, stdio: ["ignore", "pipe", "pipe"] })
    let rest = ""
    let errors = ""
    child.stderr.on("data", (data) => (errors += data))
    child.stdout.on("data", (data) => {
      const parts = (rest + data).split("\n")
      rest = parts.pop()
      for (const line of parts) if (line.startsWith("{")) take(JSON.parse(line), Date.now() - start)
    })
    child.on("error", fail)
    child.on("close", (code) => (code ? fail(new Error(`${command} stopped with ${code}\n${errors}`)) : done()))
  })
}

export const which = (name) => spawnSync("which", [name], { encoding: "utf8" }).stdout.trim()

/** Claude Code gets Nightbook and no other tool, so it cannot see anything outside. */
export function claudeTools(world) {
  const servers = join(world.home, "servers.json")
  // Claude Code itself has the home folder of the person. Nightbook would read their past conversations there.
  const server = { command: world.program, args: ["mcp"], env: worldEnv(world) }
  writeFileSync(servers, JSON.stringify({ mcpServers: { nightbook: server } }))
  return [
    "--tools",
    "",
    "--allowedTools",
    "mcp__nightbook",
    "--strict-mcp-config",
    "--mcp-config",
    servers,
    "--no-chrome",
    // Skills of the account would come along.
    "--disable-slash-commands",
    "--permission-mode",
    "default",
  ]
}

/** Its own settings folder, but the sign-in of the person, which Claude Code reads by itself. */
export const claudeEnv = (world) => ({
  ...worldEnv(world),
  HOME: homedir(),
  USER: process.env.USER,
  CLAUDE_SECURESTORAGE_CONFIG_DIR: "",
  // Or it asks again whose account it is.
  CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC: "1",
  IS_DEMO: "1",
  CLAUDE_CODE_HIDE_CWD: "1",
  CLAUDE_CODE_ENABLE_PROMPT_SUGGESTION: "false",
})

/**
 * A new session of Claude Code in a terminal, as a person has it. Only then Nightbook takes the words for those of a
 * person, and a note leads back to them. Gives everything it said and did.
 */
export async function claude(world, folder, prompt, { model = "claude-opus-5-6" } = {}) {
  const id = randomUUID()
  const place = realpathSync(folder)
  const transcript = join(world.claude, "projects", place.replace(/[/.]/g, "-"), `${id}.jsonl`)
  const command = [which("claude"), "--session-id", id, "--model", model, ...claudeTools(world)]
  const terminal = join(import.meta.dirname, "typed.py")
  const run = [terminal, transcript, prompt, ...command]
  await promisify(execFile)("python3", run, { cwd: place, env: claudeEnv(world) })
  const records = readFileSync(transcript, "utf8")
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line))
    .filter(({ type, isMeta }) => ["user", "assistant"].includes(type) && !isMeta)
  const events = records.flatMap(({ type, timestamp, message }) => {
    const at = Date.parse(timestamp) - Date.parse(records[0].timestamp)
    const parts = typeof message.content === "string" ? [{ type: "text", text: message.content }] : message.content
    return parts.flatMap((part) => {
      if (part.type === "text") return [{ kind: type === "user" ? "person" : "agent", at, text: part.text }]
      if (part.type === "tool_use")
        return [{ kind: "call", at, tool: part.name.replace("mcp__nightbook__", ""), input: part.input }]
      if (part.type !== "tool_result") return []
      const text = [part.content].flat().map((one) => one.text ?? one)
      return [{ kind: "result", at, text: text.join("\n") }]
    })
  })
  const answers = records.filter(({ type }) => type === "assistant")
  return { agent: "Claude Code", model: answers.at(-1).message.model, events }
}

/**
 * Claude Code asks some things before the first session, and tells the model whose account it is. Here that is the
 * shop: only the sign-in itself is the person's.
 */
export async function welcome(world, folders) {
  const file = join(world.claude, ".claude.json")
  const projects = Object.fromEntries(folders.map((folder) => [realpathSync(folder), { hasTrustDialogAccepted: true }]))
  const known = { hasCompletedOnboarding: true, hasSeenAutoDefaultNotice: true, theme: "dark", projects }
  writeFileSync(file, JSON.stringify(known))
  const env = { ...claudeEnv(world) }
  delete env.CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC
  const first = ["-p", "Say yes.", "--model", "claude-opus-5-6", "--no-session-persistence", ...claudeTools(world)]
  await promisify(execFile)(which("claude"), first, { cwd: folders[0], env })
  const { oauthAccount } = JSON.parse(readFileSync(file, "utf8"))
  if (!oauthAccount) throw new Error("Claude Code did not write down an account, so it cannot be replaced")
  const shop = { displayName: "Harbor Coffee", fullName: "Harbor Coffee", organizationName: "Harbor Coffee" }
  const account = { ...oauthAccount, ...shop, emailAddress: "hello@harborcoffee.example" }
  account.planDisplayName = "for Harbor Coffee"
  writeFileSync(file, JSON.stringify({ ...known, oauthAccount: account }))
  writeFileSync(join(world.claude, "settings.json"), JSON.stringify({ spinnerTipsEnabled: false }))
}

/** A new session of Codex. Its sign-in is linked into the made-up world and taken out again. */
export async function codex(world, prompt, { model = "gpt-6.3-astra" } = {}) {
  const auth = join(world.codex, "auth.json")
  rmSync(auth, { force: true })
  symlinkSync(join(homedir(), ".codex/auth.json"), auth)
  writeFileSync(
    join(world.codex, "config.toml"),
    `model = "${model}"\n\n[mcp_servers.nightbook]\ncommand = "${program}"\nargs = ["mcp"]\n` +
      `env = { NIGHTBOOK_HOME = "${world.nightbook}" }\ndefault_tools_approval_mode = "approve"\n`,
  )
  const events = [{ kind: "person", at: 0, text: prompt }]
  const env = worldEnv(world)
  env.PATH += `:${join(which("codex"), "..")}`
  const args = ["exec", "--json", "--skip-git-repo-check", "--sandbox", "read-only", prompt]
  try {
    await lines(which("codex"), args, { cwd: world.work, env }, ({ type, item }, at) => {
      if (type !== "item.completed") return
      if (item.type === "agent_message") events.push({ kind: "agent", at, text: item.text })
      if (item.type === "mcp_tool_call") {
        events.push({ kind: "call", at, tool: item.tool, input: item.arguments })
        events.push({ kind: "result", at, text: item.result?.content?.map((c) => c.text).join("\n") })
      }
    })
  } finally {
    rmSync(auth, { force: true })
  }
  return { agent: "Codex", model: codexModel(world), events }
}

/** Codex does not say in its answer which model it used, but it writes it down with the session. */
function codexModel(world) {
  const folder = join(world.codex, "sessions")
  const newest = readdirSync(folder, { recursive: true })
    .filter((name) => name.endsWith(".jsonl"))
    .sort()
    .at(-1)
  const records = readFileSync(join(folder, newest), "utf8")
    .trim()
    .split("\n")
    .map((line) => JSON.parse(line))
  return records.findLast(({ type }) => type === "turn_context").payload.model
}
