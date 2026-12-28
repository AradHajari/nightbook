import type { Topic } from "./types"

type Listener = { topics: Topic[]; read: () => void }

const PAUSE = 1000

const listeners = new Set<Listener>()
const waiting = new Map<Listener, number>()
const lastRead = new WeakMap<Listener, number>()
let held = 0

/** While the window changes something, nothing is read again: the answer could be from before. */
export async function holdChanges<T>(work: () => Promise<T>) {
  held++
  try {
    return await work()
  } finally {
    held--
  }
}

/** Calls `read` when one of the topics changed. */
export function listen(topics: Topic[], read: () => void) {
  const listener = { topics, read }
  listeners.add(listener)
  return () => {
    listeners.delete(listener)
    clearTimeout(waiting.get(listener))
    waiting.delete(listener)
  }
}

/** Something changed in the program. It is read at most once a second, however many changes arrive. */
export const changed = (topic: Topic | "all") => readAgain(topic, PAUSE)

/** The person changed something here, and what they see follows their hand. */
export const changedHere = (topic: Topic | "all") => readAgain(topic, 0)

function readAgain(topic: Topic | "all", pause: number) {
  for (const listener of listeners) {
    if ((topic !== "all" && !listener.topics.includes(topic)) || (pause && waiting.has(listener))) continue
    clearTimeout(waiting.get(listener))
    const wait = Math.max(0, (lastRead.get(listener) ?? 0) + pause - Date.now())
    const run = () => {
      if (held) return waiting.set(listener, window.setTimeout(run, PAUSE))
      waiting.delete(listener)
      lastRead.set(listener, Date.now())
      listener.read()
    }
    waiting.set(listener, window.setTimeout(run, wait))
  }
}
