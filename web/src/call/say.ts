import type { Activity, Around, Note, Named } from "../api/types"
import { branchesOf, leafOf, plain, type Below, type Branch, type Leaf } from "../branch/branch-of"
import { memories } from "../plan/plain"
import { unmarked } from "../words"
import type { Call } from "./call"

export type Saying =
  /** Nothing of the memory to show: one line. */
  | { is: "line"; text: string }
  /** It is not known yet what there is, only how much of it. */
  | { is: "wait"; head: string; leaves: number }
  | { is: "branches"; head: string; branches: Branch[]; after: string | null }

const NAMES: Record<string, string> = {
  claude: "Claude",
  "claude-desktop": "Claude",
  codex: "Codex",
  opencode: "OpenCode",
  antigravity: "Antigravity",
  gemini: "Gemini",
  cursor: "Cursor",
  pi: "Pi",
}
/** An agent chooses what it calls itself, so only a known name is said. */
export const agentName = (id: string | null) =>
  id !== null && Object.hasOwn(NAMES, id) ? NAMES[id] : "An AI app"

const DID = { recall: "used", remember: "saved", move: "changed", forget: "removed", rearrange: "changed" }

type Who = Did & { agent: string | null; near?: boolean }

/** "Claude used 2 memories". Of a memory that got another title or place, or other words, `did` says what it was. */
export const headOf = ({ tool, agent, known, near }: Who, n: number, did = DID[tool]) => {
  if (known) return `${agentName(agent)} already knew this`
  if (near) return `${agentName(agent)} found ${memories(n)} that may matter`
  return `${agentName(agent)} ${did} ${memories(n)}`
}

const line = (text: string): Saying => ({ is: "line", text })

/**
 * One call in plain words. The call names its memories itself, so they are there at once and stay, whatever becomes of the
 * chat. `around` adds how they are now.
 */
export function say(call: Call, around: Around | null, offline = false): Saying {
  const { tool, state, notes, agent, known } = call
  if (state === "running") return sayRunning(call)
  if (state === "stopped" || state === "failed") {
    if (tool === "recall")
      return line(
        state === "stopped" ? "The search in the memory was stopped." : "The memory could not be searched.",
      )
    if (tool === "rearrange") return line("Nothing was changed.")
    return tool === "forget" ? line("Nothing was removed.") : sayAsked(call, FAILED)
  }
  if (tool === "forget" && known) return line("It was removed already.")
  if (call.chats) {
    return line(
      `${agentName(agent)} ${tool === "forget" ? "removed something from" : "looked in"} past chats.`,
    )
  }
  if (tool === "rearrange") return line(`${agentName(agent)} changed the memory.`)
  if (!notes.length)
    return tool === "forget"
      ? line(`${agentName(agent)} removed something from the memory.`)
      : line(`${agentName(agent)} looked in the memory. Nothing directly about this.`)
  return sayFound(call, around, offline)
}

/** Whether it changed something, so that there is something to take back. */
export const isChange = ({ tool, state, known, notes, plan }: Call) =>
  state === "done" && !known && (plan !== null || (tool === "remember" && notes.length === 1))

function sayFound(call: Call, around: Around | null, offline: boolean): Saying {
  const { notes } = call
  const there = around?.notes.filter(({ note, newer }) => !(newer ?? note).hidden)
  const head = headOf(call, notes.length)
  const now = there && leavesOf(there, around!, call)
  const leaves = notes.flatMap((named): Leaf[] => {
    const at = there?.findIndex(({ note }) => note.id.startsWith(named.id)) ?? -1
    if (at >= 0) return [now![at]]
    if (!named.title) return []
    return [around ? leafOfNamed(named, { text: "Removed since" }, true) : leafOfNamed(named)]
  })
  if (!leaves.length) {
    if (!around) return offline ? line(`${head}.`) : { is: "wait", head, leaves: notes.length }
    const [it, they] = call.known || call.near ? [". It was", ". They were"] : [" that was", " that were"]
    return line(`${head}${notes.length === 1 ? it : they} removed since.`)
  }
  const gone = around ? notes.length - leaves.length : 0
  return {
    is: "branches",
    head,
    branches: branchesOf(leaves),
    after: gone > 0 ? `${gone === 1 ? "One more was" : `${gone} more were`} removed since.` : null,
  }
}

const FAILED = "This was not saved"

function sayRunning(call: Call): Saying {
  if (call.tool === "recall") return { is: "wait", head: "Looking in the memory", leaves: 1 }
  if (call.tool === "forget") return line("Removing a memory")
  if (call.tool === "rearrange") return line("Changing the memory")
  return sayAsked(call, call.tool === "move" || call.asks.corrects ? "Changing a memory" : "Saving a memory")
}

/** The agent's own words, as long as the memory has not said that it has them. */
function sayAsked({ tool, asks: { text, title, place } }: Call, head: string): Saying {
  if (!text && !title)
    return tool === "move" && head !== FAILED ? { is: "wait", head, leaves: 1 } : line(`${head}.`)
  const words = { title: title || text, text: text || title, place: place.length ? place : ["Unsorted"] }
  const leaf = leafOf({ ...NOTHING, ...words, confirmed: true })
  return { is: "branches", head, branches: branchesOf([leaf]), after: null }
}

const NOTHING: Note = {
  id: "",
  title: "",
  text: "",
  place: [],
  placed: true,
  was: null,
  changed: "",
  strength: 0,
  about: [],
  project: null,
  quote: null,
  heard: null,
  source: null,
  agent: null,
  computer: "",
  made: 0,
  confirmed: false,
  accepted: false,
  hidden: false,
  used: null,
  replaces: [],
  replacedBy: null,
  conflictsWith: [],
}

/** As the call names it, when nothing more is known. */
const leafOfNamed = (
  { id, title, place, text }: Named & { text?: string },
  below: Below | null = null,
  hidden = false,
) => leafOf({ ...NOTHING, id, title, text: text || title, place, confirmed: true, hidden }, below)

/** Each memory with what there is to know about it. */
export function leavesOf(notes: Around["notes"], around: Around, did: Did) {
  const titles = new Map(
    [...notes.map(({ note }) => note), ...around.near].map(({ id, title }) => [id, unmarked(title)]),
  )
  const told = new Set<string>()
  return notes.map((entry) => {
    const note = entry.newer ?? entry.note
    // Of two that disagree the first one says so.
    const [other] = note.conflictsWith.filter((id) => !told.has(id))
    told.add(note.id)
    const rival = other === undefined ? null : (titles.get(other) ?? "")
    return leafOf(
      did.tool === "recall" ? asHeard(note) : note,
      belowOf({ ...did, rival, isNewer: entry.newer !== null }),
    )
  })
}

/**
 * What the agent heard can be something else than what was noted. The person sees both, and says yes to what was noted. The
 * title and the rest of the place are from an agent too.
 */
function asHeard(note: Note): Note {
  const { heard, text, agent, place } = note
  if (!heard) return note
  const isSame = plain(heard) === plain(text)
  return {
    ...note,
    title: heard,
    text: isSame ? heard : `${agentName(agent)} noted: ${text}`,
    place: place.slice(0, 2),
  }
}

type Did = Pick<Activity, "tool" | "known">

type Known = Did & {
  /** The title of one that disagrees. It is empty if that one is not here. */
  rival: string | null
  isNewer: boolean
}

function belowOf({ rival, isNewer }: Known): Below | null {
  if (rival !== null) return { text: `Disagrees with ${rival ? `“${rival}”` : "another memory"}`, loud: true }
  if (isNewer) return { text: "Changed since then" }
  return null
}
