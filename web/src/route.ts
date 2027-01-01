import { useSyncExternalStore } from "react"

export type Route =
  | { page: "home" }
  /** A memory. */
  | { page: "note"; id: string }
  /** A section or a topic, by its names. */
  | { page: "topic"; place: string[] }
  /** Adding a way, or one that another computer uses, by its label. */
  | { page: "way"; known: string | null }
  /** The settings, and which part of them the person came for. */
  | { page: "settings"; at: Part | null }
  /** What an agent wants to change, or how the map was before such a change. */
  | { page: "plan" | "checkpoint"; id: string }
  | { page: Plain }

/** Pages that need nothing more than their name. */
const PLAIN = ["chats", "forgotten", "checkpoints", "add", "join", "recovery", "lost"] as const
type Plain = (typeof PLAIN)[number]
const PARTS = ["agents", "search", "computers", "ways", "kept"] as const
export type Part = (typeof PARTS)[number]

/** An address that was cut short can end in half a letter. Then it leads to something that does not exist. */
function decode(part: string) {
  try {
    return decodeURIComponent(part)
  } catch {
    return part
  }
}

export function readRoute(hash: string): Route {
  const [page, ...rest] = hash.replace(/^#\/?/, "").split("/").map(decode)
  const id = rest[0]
  if (page === "note" && id) return { page, id }
  if ((page === "plan" || page === "checkpoint") && id) return { page, id }
  if (page === "topic" && id) return { page, place: rest.filter(Boolean) }
  if (page === "settings") return { page, at: PARTS.find((part) => part === id) ?? null }
  if (page === "way") return { page, known: id ?? null }
  return { page: PLAIN.find((name) => name === page) ?? "home" }
}

export function writeRoute(route: Route) {
  const parts: (string | null)[] = [route.page === "home" ? "" : route.page]
  if ("id" in route) parts.push(route.id)
  if ("place" in route) parts.push(...route.place)
  if ("known" in route) parts.push(route.known)
  if ("at" in route) parts.push(route.at)
  return `#/${parts
    .filter((part) => part !== null)
    .map(encodeURIComponent)
    .join("/")}`
}

function follow(tell: () => void) {
  addEventListener("popstate", tell)
  addEventListener("hashchange", tell)
  return () => {
    removeEventListener("popstate", tell)
    removeEventListener("hashchange", tell)
  }
}

/** Where the person went. Inside another app the address and the history belong to that app, so they stay in here. */
let steps: string[] | null = null

export function keepStepsInside() {
  steps = ["#/"]
}

const hash = () => (steps ? steps.at(-1)! : location.hash)
let last = { hash: "", route: readRoute("") }

export function currentRoute() {
  if (hash() !== last.hash) last = { hash: hash(), route: readRoute(hash()) }
  return last.route
}

export function useRoute() {
  return useSyncExternalStore(follow, currentRoute)
}

/** How many steps back stay inside Vixi Memory. */
export function depth(): number {
  return steps ? steps.length - 1 : (history.state?.depth ?? 0)
}

export function go(route: Route) {
  const next = writeRoute(route)
  if (next === (hash() || "#/")) return
  if (steps) steps.push(next)
  else history.pushState({ depth: depth() + 1 }, "", next)
  dispatchEvent(new PopStateEvent("popstate"))
}

export function goBack() {
  if (depth() === 0) return go({ page: "home" })
  if (!steps) return history.back()
  steps.pop()
  dispatchEvent(new PopStateEvent("popstate"))
}
