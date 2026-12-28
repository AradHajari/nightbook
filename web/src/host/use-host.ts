import { useSyncExternalStore } from "react"
import type { DisplayMode, Host, ToolCall } from "./host"

/** An app that gives a whole page and still calls it inline gets the whole window. */
const PAGE = 600

/** What the place the window is shown in allows. */
export type Surroundings = {
  /** Shown inside another app. */
  embedded: boolean
  /** A small card between messages: the map, the search and one open thing. */
  card: boolean
  /** Without this, everything that changes the memory is left out. */
  canChange: boolean
  canGrow: boolean
  /** What the agent was asked to show, or searched for. */
  query: string | null
  /** The call this card belongs to. */
  call: ToolCall | null
}

const OWN_WINDOW: Surroundings = {
  embedded: false,
  card: false,
  canChange: true,
  canGrow: false,
  query: null,
  call: null,
}

let host: Host | null = null
let around = OWN_WINDOW
const listeners = new Set<() => void>()

function look({ context, call }: Host): Surroundings {
  const { displayMode, availableDisplayModes = [], containerDimensions } = context
  const card = displayMode !== "fullscreen" && !((containerDimensions?.height ?? 0) > PAGE)
  return {
    embedded: true,
    card,
    canChange: context.nightbook?.write === true,
    canGrow: card && availableDisplayModes.includes("fullscreen"),
    query: words(call.arguments?.query),
    call,
  }
}

const words = (value: unknown) => (typeof value === "string" && value.trim()) || null

let cardHeight = 0

/** As a card the window is so high, until it asks for another height. */
export function beSoHigh(height: number) {
  if (height === cardHeight) return
  cardHeight = height
  if (around.card) tellHeight()
}

function tellHeight() {
  const height = Math.min(cardHeight, host!.context.containerDimensions?.maxHeight ?? cardHeight)
  host!.tell("ui/notifications/size-changed", { width: document.documentElement.clientWidth, height })
}

const SOON = 1000

/** Whether the app gave most of the height that was asked for. It says so as soon as it did. */
export function hasRoom(height: number) {
  const isEnough = () => innerHeight > height * 0.7
  return new Promise<boolean>((resolve) => {
    const settle = () => {
      removeEventListener("resize", look)
      clearTimeout(end)
      resolve(isEnough())
    }
    const look = () => {
      if (isEnough()) settle()
    }
    const end = setTimeout(settle, SOON)
    addEventListener("resize", look)
    look()
  })
}

/** From here on the window lives inside this app, and does what it allows. */
export function liveIn(next: Host, height: number) {
  host = next
  cardHeight = height
  const follow = () => {
    const was = around
    around = look(next)
    if (around.card && !was.card) tellHeight()
    listeners.forEach((listener) => listener())
  }
  next.listen(follow)
  follow()
}

function subscribe(listener: () => void) {
  listeners.add(listener)
  return () => listeners.delete(listener)
}

export const useHost = () => useSyncExternalStore(subscribe, () => around)

/** Asks for another size, and says whether it was given. */
export async function askFor(mode: DisplayMode) {
  try {
    const given = (await host?.ask("ui/request-display-mode", { mode })) as { mode?: DisplayMode } | undefined
    return given?.mode === mode
  } catch {
    return false
  }
}
