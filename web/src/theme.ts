import { useSyncExternalStore } from "react"
import type { Host } from "./host/host"
import { followKept, keep, readKept } from "./kept"
import { media } from "./media"
import { store } from "./store"

export type Look = "auto" | "light" | "dark"

/** Known in this tab before the program has answered, so that a reload does not flash. */
const LOOK = "vixi-memory.look"
const system = media("(prefers-color-scheme: light)")
const listeners = new Set<() => void>()
let hostTheme: "dark" | "light" | null = null
let page = ""

export function look(): Look {
  const chosen = readKept().look ?? store.get(LOOK)
  return chosen === "light" || chosen === "dark" ? chosen : "auto"
}

function theme(): "dark" | "light" {
  if (hostTheme) return hostTheme
  const chosen = look()
  if (chosen === "auto") return system.matches() ? "light" : "dark"
  return chosen
}

export function applyTheme() {
  document.documentElement.dataset.theme = theme()
  page = getComputedStyle(document.documentElement).getPropertyValue("--page")
  for (const tell of listeners) tell()
}

export const setLook = (look: Look) => keep({ look })

/** Inside another app the window has that app's theme and stands on its background, so that no edge shows. */
export function followHostLook(host: Host) {
  const root = document.documentElement
  root.dataset.embedded = ""
  const take = () => {
    const { theme, styles, safeAreaInsets } = host.context
    hostTheme = theme ?? null
    const ground = styles?.variables?.["--color-background-primary"]
    if (ground) root.style.setProperty("--page", ground)
    else root.style.removeProperty("--page")
    for (const [side, size] of Object.entries(safeAreaInsets ?? {})) {
      root.style.setProperty(`--safe-${side}`, `${size}px`)
    }
    applyTheme()
  }
  host.listen(take)
  take()
}

system.follow(applyTheme)
followKept(() => {
  store.set(LOOK, look())
  applyTheme()
})

function follow(tell: () => void) {
  listeners.add(tell)
  return () => listeners.delete(tell)
}

export const useTheme = () => useSyncExternalStore(follow, theme)
export const useLook = () => useSyncExternalStore(follow, look)
/** The colour behind everything, which the map needs to know to draw on it. */
export const usePageColour = () => useSyncExternalStore(follow, () => page)
