import type { Host } from "../host/host"
import { Problem } from "./problem"
import { straight, wayOf } from "./straight"
import type { Transport } from "./transport"
import type { State, Topic } from "./types"

const LOOK = 5000
const PATIENCE = 30_000

/**
 * The window inside another app: that app passes everything on, except where a card can ask the program itself. There is no
 * stream of changes.
 */
export function embedded(host: Host): Transport {
  let tell: Parameters<Transport["changes"]>[0] = () => {}

  const read = async (path: string) => {
    const way = wayOf(host)
    if (way) {
      try {
        return await straight(way, "GET", path)
      } catch (cause) {
        // Nobody there knows this card. The app may still reach the program in its own way.
        if (!(cause instanceof Problem && cause.offline)) throw cause
      }
    }
    const uri = `ui://vixi-memory${path}`
    const answer = await host.ask("resources/read", { uri }, PATIENCE)
    const { contents } = answer as { contents?: { text?: string }[] }
    return JSON.parse(contents?.[0]?.text ?? "null") as unknown
  }

  // The app may ask the person first, so a change waits as long as it takes.
  const write = async (method: string, path: string, body: unknown) => {
    const way = wayOf(host)
    if (way && path === UNDO) return straight(way, method, path, body)
    const answer = (await host.ask("tools/call", {
      name: "window",
      arguments: { method, path, body: body ?? null },
    })) as { structuredContent?: unknown; isError?: boolean; content?: { text?: string }[] }
    if (answer.isError) {
      throw Problem.from({ error: answer.content?.[0]?.text }, "Vixi Memory could not do that.", 400)
    }
    tell("all")
    return answer.structuredContent ?? null
  }

  return {
    async request(method, path, body, signal) {
      const answer = await (method === "GET" ? read(path) : write(method, path, body))
      signal?.throwIfAborted()
      return answer
    },

    changes(changed, onLink) {
      tell = changed
      let before: State | null = null
      let broken = false
      let timer = 0
      let stopped = false

      const look = async () => {
        clearTimeout(timer)
        if (document.visibilityState === "hidden") return
        try {
          const now = (await read("/api/state")) as State
          if (stopped) return
          onLink(null)
          if (broken) changed("all")
          else if (before) whatChanged(before, now).forEach((topic) => changed(topic))
          before = now
          broken = false
        } catch (cause) {
          if (stopped) return
          broken = true
          onLink(new Problem(cause instanceof Problem ? cause.message : NO_ANSWER, null, 0))
        }
        timer = window.setTimeout(look, LOOK)
      }

      void look()
      document.addEventListener("visibilitychange", look)
      return () => {
        stopped = true
        clearTimeout(timer)
        document.removeEventListener("visibilitychange", look)
      }
    },
  }
}

/** Nothing else can be changed by a card. What it takes back, its key says. */
const UNDO = "/api/undo"
const NO_ANSWER = "Vixi Memory does not answer."

/** Without a stream, two looks at the state tell what has to be read again. */
export function whatChanged(before: State, now: State): Topic[] {
  const differs = (...parts: (keyof State)[]) =>
    parts.some((part) => JSON.stringify(before[part]) !== JSON.stringify(now[part]))
  const topics: Topic[] = []
  if (differs("revision", "counts", "forgotten", "indexing")) topics.push("memory")
  if (differs("models")) topics.push("models")
  if (differs("agents")) topics.push("agents")
  if (differs("sharing", "pairing")) topics.push("sharing")
  if (differs("settings", "damage")) topics.push("settings")
  return topics
}
