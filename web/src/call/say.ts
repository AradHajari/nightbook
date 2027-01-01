import type { Activity, Around, Mark, Note } from "../api/types"
import { branchesOf, leafOf, type Act, type Below, type Branch } from "../branch/branch-of"
import { count, unmarked } from "../words"
import type { Call } from "./call"

export type Saying =
  /** Nothing of the memory to show: one line. */
  | { is: "line"; text: string; again?: boolean }
  /** It is not known yet what there is, only how much of it. */
  | { is: "wait"; head: string; leaves: number }
  | { is: "branches"; head: string; branches: Branch[]; after: string | null }

/** What the person did here a moment ago, and what takes it back. */
export type Undos = ReadonlyMap<string, Act>

const NAMES: Record<string, string> = {
  claude: "Claude",
  codex: "Codex",
  opencode: "OpenCode",
  antigravity: "Antigravity",
  gemini: "Gemini",
  cursor: "Cursor",
  pi: "Pi",
}
/** An agent chooses what it calls itself, so only a known name is said. */
export const agentName = (id: string | null) =>
  id !== null && Object.hasOwn(NAMES, id) ? NAMES[id] : "An agent"

const some = (n: number) => (n === 1 ? "a memory" : count(n, "memory", "memories"))
const DID = { recall: "used", remember: "saved", move: "changed", forget: "forgot" }
type Who = Did & { agent: string | null }

/** "Claude used 2 memories". Only one that was somewhere else before was moved. */
export const headOf = ({ tool, agent, known }: Who, n: number, was: string[] | null = null) =>
  known
    ? `${agentName(agent)} already knew this`
    : `${agentName(agent)} ${was ? "moved" : DID[tool]} ${some(n)}`

const line = (text: string, again?: boolean): Saying => ({ is: "line", text, again })

/** One call in plain words, as things are now. */
export function say(call: Call, around: Around | null, offline = false, undos: Undos = new Map()): Saying {
  const { tool, state, ids } = call
  if (state === "running") return sayRunning(call)
  if (tool === "forget") return sayForgotten(call, around, offline, undos)
  if (state === "stopped")
    return tool === "recall" ? line("The search in the memory was stopped.") : sayAsked(call, FAILED)
  if (state === "failed")
    return tool === "recall" ? line("The memory could not be searched.") : sayAsked(call, FAILED)
  if (call.chats) return line(`${agentName(call.agent)} looked in past chats.`)
  if (!ids.length) return line(`${agentName(call.agent)} looked in the memory. Nothing saved about this yet.`)
  const was = tool === "move" && around?.notes[0] ? wasOf(around.notes[0].note) : null
  const head = headOf(call, ids.length, was)
  if (offline) return line(`${head}. Nightbook does not answer.`, true)
  if (!around) return { is: "wait", head, leaves: ids.length }

  const there = around.notes.filter(
    ({ note, newer }) => !(newer ?? note).hidden || undos.has((newer ?? note).id),
  )
  if (!there.length) {
    const all = call.known ? ". It was" : ids.length === 1 ? " that was" : " that were"
    return line(`${head}${all} forgotten since.`)
  }
  const gone = ids.length - there.length
  const leaves = leavesOf(there, around, call, undos)
  return {
    is: "branches",
    head,
    // Beside a sentence there is room to show what else the topic has.
    branches: branchesOf(leaves, leaves.length === 1 ? around.near : []),
    after: gone > 0 ? `${gone === 1 ? "One more was" : `${gone} more were`} forgotten since.` : null,
  }
}

const FAILED = "This was not saved"
const WAITS = "Not approved yet"

function sayRunning(call: Call): Saying {
  if (call.tool === "recall") return { is: "wait", head: "Looking in the memory", leaves: 1 }
  if (call.tool === "forget") return line("Forgetting a memory")
  return sayAsked(call, call.tool === "move" ? "Changing a memory" : "Saving a memory")
}

/** The agent's own words, as long as the memory has not said that it has them. */
function sayAsked({ tool, asks: { text, title, place } }: Call, head: string): Saying {
  if (!text && !title)
    return tool === "move" && head !== FAILED ? { is: "wait", head, leaves: 1 } : line(`${head}.`)
  const words = { title: title || text, text: text || title, place: place.length ? place : ["Unsorted"] }
  // It will say so when it is saved too, so nothing moves then.
  const leaf = leafOf({ ...NOTHING, ...words }, head === FAILED ? null : { text: WAITS })
  return { is: "branches", head, branches: branchesOf([leaf]), after: null }
}

const NOTHING: Note = {
  id: "",
  title: "",
  text: "",
  place: [],
  placed: true,
  strength: 0,
  about: [],
  project: null,
  quote: null,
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

function sayForgotten(
  { agent, state, ids, chats }: Call,
  around: Around | null,
  offline: boolean,
  undos: Undos,
): Saying {
  const who = agentName(agent)
  if (state === "stopped") return line("Nothing was forgotten.")
  if (chats) return line(`${who} forgot something from a past chat.`)
  const nothing =
    state === "failed"
      ? line("Nothing was forgotten.")
      : line(`${who} forgot a memory. You can bring it back in Nightbook.`)
  if (!ids.length || offline) return nothing
  if (!around) return { is: "wait", head: `${who} forgot a memory`, leaves: 1 }
  const note = around.notes[0]?.note
  if (!note) return nothing
  const below = (): Below => {
    if (state === "failed")
      return { text: note.confirmed ? "You approved it, so only you can forget it" : "It is still there" }
    if (!note.hidden) return { text: "You brought it back" }
    return hidden(note, around.mayChange, undos)
  }
  return {
    is: "branches",
    head: state === "failed" ? `${who} could not forget a memory` : `${who} forgot a memory`,
    branches: branchesOf([leafOf(note, below())], around.near),
    after: null,
  }
}

const mark = (id: string, field: Mark["field"], on: boolean): Mark[] => [{ id, field, on }]

const hidden = ({ id }: Note, mayChange: boolean, undos: Undos): Below => ({
  text: "Forgotten",
  acts: mayChange ? [undos.get(id) ?? { label: "Undo", marks: mark(id, "hidden", false) }] : [],
})

export const wasOf = ({ was }: Note & { was?: string[] | null }) => was ?? null

/** Each memory with what there is to know about it. */
export function leavesOf(notes: Around["notes"], around: Around, did: Did, undos: Undos = new Map()) {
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
    // Who approves one of them forgets the other, so that is done where both can be read.
    const mayChange = around.mayChange && !note.conflictsWith.length
    return leafOf(note, belowOf(note, { ...did, rival, isNewer: entry.newer !== null, mayChange, undos }))
  })
}

type Did = Pick<Activity, "tool" | "known">

type Known = Did & {
  /** The title of one that disagrees. It is empty if that one is not here. */
  rival: string | null
  isNewer: boolean
  mayChange: boolean
  undos: Undos
}

function belowOf(note: Note, { tool, known, rival, isNewer, mayChange, undos }: Known): Below | null {
  const { id, confirmed, accepted } = note
  const undo = undos.get(id)
  const acts = undo ? [undo] : []
  if (note.hidden) return hidden(note, mayChange, undos)
  if (rival !== null) return { text: `Disagrees with ${rival ? `“${rival}”` : "another memory"}`, loud: true }
  if (isNewer) return { text: "Changed since then", acts }
  const was = tool === "move" ? wasOf(note) : null
  if (was) return { text: "Moved from", place: was }
  if (!confirmed && !accepted) {
    if (!mayChange) return { text: WAITS }
    const answers = [
      { label: "Approve", marks: mark(id, "confirmed", true) },
      { label: "Forget", marks: mark(id, "hidden", true) },
    ]
    return { text: WAITS, acts: answers }
  }
  if (!undo && (tool !== "remember" || known)) return null
  return { text: confirmed ? "Approved" : "Approved by itself", acts }
}
