import type { IncomingMessage, ServerResponse } from "node:http"
import type { Plugin } from "vite"
import type { Activity } from "../src/api/types.ts"
import { tellClock } from "./clock.ts"
import { showInChat } from "./host.ts"
import { Refusal, World, type Scenario } from "./world.ts"

const SCENARIOS: Scenario[] = [
  "demo",
  "fresh",
  "pair",
  "new",
  "empty",
  "alone",
  "huge",
  "brought",
  "trouble",
  "broken",
  "member",
  "stranger",
  "odd",
  "stopped",
  "restored",
  "restored-member",
  "troubles",
]

const scenarioOf = (name: string) =>
  SCENARIOS.find((one) => one === name) ?? (/^\d+$/.test(name) ? (name as Scenario) : undefined)

/** Answers /api in `npm run dev` and `npm run demo` as the program would. It is never part of the build. */
export function madeUpProgram(): Plugin {
  const worlds = new Map<string, World>()
  const answer = (request: IncomingMessage, response: ServerResponse, next: () => void) => {
    if (!/^\/(api|card)\//.test(request.url ?? "")) return next()
    respond(worlds, request, response).catch((error: unknown) => {
      const refusal = error instanceof Refusal ? error : new Refusal(String(error), null, 500)
      const { message, help, needs, status, now } = refusal
      send(response, status, { error: message, help, needs, ...now })
    })
  }
  const tell = (address: string | undefined) => {
    if (!address) return
    const other = address.replace("localhost", "127.0.0.1")
    console.log(`\n  Mara's memory  ${address}#ticket=demo`)
    console.log(`  The first run  ${address}#ticket=fresh`)
    console.log(`  Two computers  ${address}#ticket=pair and ${other}#ticket=new\n`)
  }
  return {
    name: "made-up-program",
    configureServer(server) {
      server.middlewares.use(showInChat)
      server.middlewares.use(answer)
      server.httpServer?.once("listening", () => setImmediate(() => tell(server.resolvedUrls?.local[0])))
    },
    configurePreviewServer(server) {
      server.middlewares.use(tellClock)
      server.middlewares.use(showInChat)
      server.middlewares.use(answer)
    },
  }
}

/** A day of trying things out, or all flows one after another, would fill the computer's memory. */
const MOST_WORLDS = 40

async function respond(worlds: Map<string, World>, request: IncomingMessage, response: ServerResponse) {
  const url = new URL(request.url!, "http://localhost")
  const [, way, ...parts] = url.pathname.split("/")
  const path = parts.join("/")
  if (way === "card") {
    // The card stands in a page of the app, and asks from there.
    response.setHeader("Access-Control-Allow-Origin", "*")
    response.setHeader("Access-Control-Allow-Headers", "x-card, content-type")
    if (request.method === "OPTIONS") return send(response, 200, null)
    const [token, id] = String(request.headers["x-card"]).split(" ")
    const world = worlds.get(token)
    if (!world) throw new Refusal("This is not for you", null, 403)
    return send(response, 200, world.card(id, request.method!, path, url.searchParams, await read(request)))
  }
  const body = await read(request)

  if (path === "session") {
    const scenario = scenarioOf(String(body.ticket))
    if (!scenario) throw new Refusal("This link was already used or is too old", "Run: vixi-memory open", 401)
    return send(response, 200, { token: `${scenario}.${crypto.randomUUID()}` })
  }

  const token = request.headers.authorization?.replace("Bearer ", "") ?? ""
  // A new window gets a world of its own, and so does one that was open before this server started.
  const scenario = scenarioOf(token.split(".")[0])
  if (!scenario) throw new Refusal("This window is not signed in", "Run: vixi-memory open", 401)
  const world = worlds.get(token) ?? new World(scenario)
  // Those that were used last are kept.
  worlds.delete(token)
  worlds.set(token, world)
  if (worlds.size > MOST_WORLDS) worlds.delete(worlds.keys().next().value!)

  if (path === "changes") return stream(world, response)
  if (path === "search" && url.searchParams.get("typing") !== "true") await pause(450)
  // Sharing asks other programs on this computer, or the network.
  if (["sharing", "sharing/routes", "sharing/recover"].includes(path)) await pause(700)
  const answer = world.handle(request.method!, path, url.searchParams, body)
  if (path === "tool") addKey(answer as Called, token, `http://${request.headers.host}`)
  send(response, 200, answer)
}

type Called = { _meta: Record<string, unknown> }

/** With it the card of this call reaches the program itself. */
function addKey({ _meta }: Called, token: string, at: string) {
  const { plan, notes } = _meta["vixi-memory/activity"] as Activity
  _meta["vixi-memory/card"] = { at, key: `${token} ${plan?.id ?? notes[0]?.id}` }
}

const pause = (ms: number) => new Promise((done) => setTimeout(done, ms))

async function read(request: IncomingMessage): Promise<Record<string, unknown>> {
  let text = ""
  for await (const part of request) text += part
  return text ? JSON.parse(text) : {}
}

function send(response: ServerResponse, status: number, value: unknown) {
  response.writeHead(status, { "Content-Type": "application/json", "Cache-Control": "no-store" })
  response.end(JSON.stringify(value))
}

function stream(world: World, response: ServerResponse) {
  response.writeHead(200, { "Content-Type": "text/event-stream", "Cache-Control": "no-store" })
  response.write(": hello\n\n")
  const stop = world.listen((what) => response.write(`data: ${JSON.stringify({ what })}\n\n`))
  response.on("close", stop)
}
