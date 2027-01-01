import { store } from "../store"
import { asProblem, Problem, type Refused } from "./problem"
import type { Transport } from "./transport"
import type { Topic } from "./types"

const TOKEN = "vixi-memory.token"
const RETRY = 3000
/** So long an answer may take when the program looks at what it has, when it has work to do, and over the network. */
const PATIENCE = { quick: 8000, slow: 60_000, network: 300_000 }
const isQuick = (method: string, path: string) =>
  path === "/api/session" || (method === "GET" && !/^\/api\/(sharing|search(?!.*typing=true))/.test(path))
const isFar = (path: string) => path.startsWith("/api/sharing")

/** A ticket is good for another try as long as the program has not answered to it. */
let ticket: string | null = null

/**
 * `vixi-memory open` puts a ticket in the address. It works once and buys the token every request needs. What comes after
 * it is where to go then.
 */
export async function enter(): Promise<boolean> {
  const [, fresh, page] = /^#ticket=([^/]+)(\/.*)?$/.exec(location.hash) ?? []
  if (fresh) {
    ticket = decodeURIComponent(fresh)
    history.replaceState(null, "", page ? `#${page}` : location.pathname)
  }
  if (ticket) {
    try {
      const answer = await direct.request("POST", "/api/session", { ticket })
      ticket = null
      store.set(TOKEN, (answer as { token: string }).token)
    } catch (cause) {
      if (!asProblem(cause).offline) ticket = null
      // An old link does no harm to a window that is signed in already.
      if (!store.get(TOKEN)) throw cause
    }
  }
  return store.get(TOKEN) !== null
}

/** A question notices that the program is gone sooner than the stream of changes does. */
let onLink: (problem: Problem | null) => void = () => {}
/** Questions are numbered: an answer to one from before a failure does not say that the program is there again. */
let asked = 0
let failed = 0

async function ask(method: string, path: string, body?: unknown, signal?: AbortSignal) {
  const headers: Record<string, string> = {}
  const token = store.get(TOKEN)
  if (token) headers.Authorization = `Bearer ${token}`
  if (body !== undefined) headers["Content-Type"] = "application/json"

  let answer: Response
  try {
    answer = await fetch(path, {
      method,
      headers,
      signal,
      // With a cache, Firefox lets a request wait for the same one of another window, and that of the changes never ends.
      cache: "no-store",
      body: body === undefined ? undefined : JSON.stringify(body),
    })
  } catch (cause) {
    // Nobody waits for it any more, or it took too long.
    if (signal?.aborted) throw signal.reason // Safari gives its own error, not the reason.
    throw new Problem("Vixi Memory is not running.", "Run `vixi-memory open` in a terminal.", 0)
  }
  if (answer.ok) return answer

  const said = (await answer.json().catch(() => null)) as Refused | null
  throw Problem.from(said, "Vixi Memory could not do that.", answer.status)
}

/** Gives up when the program says nothing for so long. `answered` ends the waiting. */
function patience(time: number, signal?: AbortSignal) {
  const late = new AbortController()
  const timer = setTimeout(
    () =>
      late.abort(new Problem("Vixi Memory does not answer.", "It may be busy. Try again in a moment.", 408)),
    time,
  )
  return {
    signal: signal ? AbortSignal.any([signal, late.signal]) : late.signal,
    answered: () => clearTimeout(timer),
  }
}

/** Takes the finished events out of what has arrived so far. */
export function takeEvents(text: string): { topics: Topic[]; rest: string } {
  const parts = text.split(/\r?\n\r?\n/)
  const rest = parts.pop() ?? ""
  const topics = parts.flatMap((part) => {
    const data = part
      .split(/\r?\n/)
      .filter((line) => line.startsWith("data:"))
      .map((line) => line.slice(5).trim())
      .join("\n")
    if (!data) return []
    try {
      return [(JSON.parse(data) as { what: Topic }).what]
    } catch {
      return []
    }
  })
  return { topics, rest }
}

/** The window as a page of the program itself: requests with a token, and a stream of changes. */
export const direct: Transport = {
  async request(method, path, body, signal) {
    const quick = isQuick(method, path)
    const number = ++asked
    const wait = patience(PATIENCE[quick ? "quick" : isFar(path) ? "network" : "slow"], signal)
    try {
      const text = await ask(method, path, body, wait.signal).then((answer) => answer.text())
      if (quick && number > failed) onLink(null)
      return text ? JSON.parse(text) : null
    } catch (cause) {
      if (cause instanceof Problem && (cause.locked || (quick && cause.offline))) {
        failed = asked
        onLink(cause)
      }
      throw cause
    } finally {
      wait.answered()
    }
  },

  /**
   * Follows the stream and comes back by itself after a break. A browser keeps only six connections to one address,
   * so a hidden window lets go of its own when another one is looked at, or the next would never get an answer. The
   * last one keeps it, because the program stops when nobody listens.
   */
  changes(changed, tellLink) {
    const windows = new BroadcastChannel("vixi-memory.windows")
    let stream = new AbortController()
    let retry = 0
    let asleep = false
    let broken = false
    let isOpen = false
    let again = 0
    onLink = (problem) => {
      tellLink(problem)
      clearTimeout(again)
      // While the stream is there nothing else would ask once more.
      if (problem?.offline && isOpen) again = window.setTimeout(changed, RETRY, "all")
    }

    const read = async () => {
      const { signal } = (stream = new AbortController())
      const number = ++asked
      try {
        const wait = patience(PATIENCE.quick, signal)
        const answer = await ask("GET", "/api/changes", undefined, wait.signal).finally(wait.answered)
        const reader = answer.body!.pipeThrough(new TextDecoderStream()).getReader()
        isOpen = true
        const isLate = number <= failed
        if (!isLate) tellLink(null)
        if (broken || isLate) changed("all")
        broken = false
        let text = ""
        for (;;) {
          const { done, value } = await reader.read()
          if (done) break
          const { topics, rest } = takeEvents(text + value)
          text = rest
          topics.forEach(changed)
        }
      } catch (cause) {
        if (signal.aborted) return
        const problem = asProblem(cause)
        tellLink(problem)
        if (problem.locked) return
      }
      isOpen = false
      broken = true
      retry = window.setTimeout(read, RETRY)
    }

    const sleep = () => {
      asleep = broken = true
      isOpen = false
      stream.abort()
      clearTimeout(retry)
      clearTimeout(again)
    }
    const hidden = () => document.visibilityState === "hidden"
    const look = () => {
      if (hidden()) return
      windows.postMessage("seen")
      if (!asleep) return
      asleep = false
      void read()
    }
    windows.onmessage = () => hidden() && sleep()

    void read()
    look()
    document.addEventListener("visibilitychange", look)
    addEventListener("pageshow", look)
    addEventListener("pagehide", sleep)
    return () => {
      onLink = () => {}
      sleep()
      windows.close()
      document.removeEventListener("visibilitychange", look)
      removeEventListener("pageshow", look)
      removeEventListener("pagehide", sleep)
    }
  },
}
