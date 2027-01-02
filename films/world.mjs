// The made-up world of Mara, who writes small software: her own home folder, her own Vixi Memory and her own settings for
// every agent. Nothing in it touches the memory or the settings of the person who runs this.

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
export const program = join(root, "target/release/vixi-memory")

/** What the agents are told about their work. */
export const BRIEF =
  "The online shop of Fernleaf, which sells plants.\n\nAnswer in one short sentence, at most eight words.\nKeep memories just as short and plain.\n"

export const PLACE = process.env.MARA ?? "/tmp/mara"
/** The search models are downloaded once and kept between runs. */
const MODELS = "/tmp/mara-models"

/** Where everything of a world is, also of one that was made before. */
export function openWorld(name, home = join(PLACE, name)) {
  return {
    home,
    work: join(home, "fernleaf-shop"),
    memory: join(home, ".vixi/memory"),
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
  for (const folder of [world.work, world.memory, world.claude, world.codex, world.tools, MODELS])
    mkdirSync(folder, { recursive: true })
  symlinkSync(MODELS, join(world.memory, "models"))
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
    VIXI_MEMORY_HOME: world.memory,
    CLAUDE_CONFIG_DIR: world.claude,
    CODEX_HOME: world.codex,
    // Nothing may open in the browser of the person who runs this.
    VIXI_MEMORY_NO_BROWSER: "1",
    ...world.env,
  }
}

export function vixi(world, ...args) {
  const run = spawnSync(world.program, args, { env: worldEnv(world), cwd: world.work, encoding: "utf8" })
  if (run.status !== 0) throw new Error(run.stderr || run.stdout)
  return run.stdout.trim()
}

/** Everything the program knows, over the same local API its window uses. */
export async function ask(world, path, body) {
  const { port, token } = JSON.parse(readFileSync(join(world.memory, "process.json"), "utf8"))
  const headers = { Authorization: `Bearer ${token}`, "Content-Type": "application/json" }
  const answer = await fetch(`http://127.0.0.1:${port}${path}`, {
    method: body ? "POST" : "GET",
    headers,
    body: body && JSON.stringify(body),
  })
  if (!answer.ok) throw new Error(`${path}: ${await answer.text()}`)
  return answer.json()
}

/** Stops everything if Vixi Memory knows other chats than those of Mara, before anybody or any model gets to see them. */
export async function onlyMara(world) {
  const { projects } = await ask(world, "/api/chats")
  const strange = projects.filter(({ name }) => name !== basename(world.work))
  if (strange.length) throw new Error(`Vixi Memory knows ${strange.length} projects that are not Mara's`)
}

export function closeWorld(world) {
  if (existsSync(join(world.memory, "process.json"))) spawnSync(world.program, ["stop"], { env: worldEnv(world) })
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

/** Claude Code gets Vixi Memory and no other tool, so it cannot see anything outside. */
export function claudeTools(world) {
  const servers = join(world.home, "servers.json")
  // Claude Code itself has the home folder of the person. Vixi Memory would read their past conversations there.
  const server = { command: world.program, args: ["mcp"], env: worldEnv(world) }
  writeFileSync(servers, JSON.stringify({ mcpServers: { "vixi-memory": server } }))
  return [
    "--tools",
    "",
    "--allowedTools",
    "mcp__vixi-memory",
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
 * A new session of Claude Code in a terminal, as a person has it. Only then Vixi Memory takes the words for those of a
 * person, and a note leads back to them. Gives everything it said and did.
 */
export async function claude(world, prompt, model) {
  const id = randomUUID()
  const place = realpathSync(world.work)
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
        return [{ kind: "call", at, tool: part.name.replace("mcp__vixi-memory__", ""), input: part.input }]
      if (part.type !== "tool_result") return []
      const text = [part.content].flat().map((one) => one.text ?? one)
      return [{ kind: "result", at, text: text.join("\n") }]
    })
  })
  const answers = records.filter(({ type }) => type === "assistant")
  return { agent: "Claude Code", model: answers.at(-1).message.model, events }
}

/**
 * Claude Code asks some things before the first session, and tells the model whose account it is. Here that is Mara's:
 * only the sign-in itself is the person's.
 */
export async function welcome(world) {
  const file = join(world.claude, ".claude.json")
  const projects = { [realpathSync(world.work)]: { hasTrustDialogAccepted: true } }
  const known = { hasCompletedOnboarding: true, hasSeenAutoDefaultNotice: true, theme: "dark", projects }
  writeFileSync(file, JSON.stringify(known))
  const env = { ...claudeEnv(world) }
  delete env.CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC
  const first = ["-p", "Say yes.", "--model", "claude-haiku-5-5", "--no-session-persistence", ...claudeTools(world)]
  await promisify(execFile)(which("claude"), first, { cwd: world.work, env })
  const { oauthAccount } = JSON.parse(readFileSync(file, "utf8"))
  if (!oauthAccount) throw new Error("Claude Code did not write down an account, so it cannot be replaced")
  const mara = { displayName: "Mara", fullName: "Mara Lind", organizationName: "Mara Lind" }
  const account = { ...oauthAccount, ...mara, emailAddress: "mara@example.com" }
  writeFileSync(file, JSON.stringify({ ...known, oauthAccount: account }))
  writeFileSync(join(world.claude, "settings.json"), JSON.stringify({ spinnerTipsEnabled: false }))
}

/**
 * A new session of Codex, or the last one goes on. Its sign-in is linked into the made-up world and taken out again.
 */
export async function codex(world, prompt, model, goesOn = false) {
  const auth = join(world.codex, "auth.json")
  rmSync(auth, { force: true })
  symlinkSync(join(homedir(), ".codex/auth.json"), auth)
  writeFileSync(
    join(world.codex, "config.toml"),
    `model = "${model}"\n\n[mcp_servers.vixi-memory]\ncommand = "${program}"\nargs = ["mcp"]\n` +
      `env = { VIXI_MEMORY_HOME = "${world.memory}" }\ndefault_tools_approval_mode = "approve"\n`,
  )
  const events = [{ kind: "person", at: 0, text: prompt }]
  const env = worldEnv(world)
  env.PATH += `:${join(which("codex"), "..")}`
  const args = ["exec", "--json", "--skip-git-repo-check", "--sandbox", "read-only"]
  args.push(...(goesOn ? ["resume", "--last"] : []), prompt)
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
