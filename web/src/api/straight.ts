import type { Host } from "../host/host"
import { Problem, type Refused } from "./problem"

// The way from a card in a chat to the program on the same computer. An app ends the program of a chat that is quiet, and
// then nobody passes anything on.

/** Where the program listens, and the key for what this card shows. */
type Way = { at: string; key: string }

const PATIENCE = 10_000

/**
 * Only for a page that comes from this computer: from it, or out of an app. Anywhere else a browser would ask the person
 * for the rights to a local network.
 */
function isHere({ protocol, hostname }: Location) {
  if (["http:", "https:"].includes(protocol)) return ["127.0.0.1", "localhost", "[::1]"].includes(hostname)
  return !["about:", "blob:", "data:"].includes(protocol)
}

export function wayOf({ call }: Host): Way | null {
  const way = call.result?._meta?.["vixi-memory/card"] as Partial<Way> | undefined
  if (typeof way?.key !== "string" || !isHere(location)) return null
  return /^http:\/\/127\.0\.0\.1:\d+$/.test(way.at ?? "") ? (way as Way) : null
}

/** Asks for `/api/...` as a card. What does not know the card counts as not there. */
export async function straight({ at, key }: Way, method: string, path: string, body?: unknown) {
  let answer: Response
  try {
    answer = await fetch(at + path.replace(/^\/api/, "/card"), {
      method,
      headers: { "X-Card": key, ...(body !== undefined && { "Content-Type": "application/json" }) },
      body: body === undefined ? undefined : JSON.stringify(body),
      signal: AbortSignal.timeout(PATIENCE),
    })
  } catch {
    throw new Problem("Vixi Memory does not answer.", null, 0)
  }
  const said = (await answer.json().catch(() => null)) as unknown
  if (answer.ok) return said
  const status = answer.status === 403 ? 0 : answer.status
  throw Problem.from(said as Refused | null, "Vixi Memory could not do that.", status)
}
