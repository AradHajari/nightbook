import type { Activity, Around, Mark, Note, Named } from "../api/types"
import { branchesOf, leafOf, plain, type Act, type Below, type Branch, type Leaf } from "../branch/branch-of"
import { count, unmarked } from "../words"
import type { Call } from "./call"

export type Saying =
  /** Nothing of the memory to show: one line. */
  | { is: "line"; text: string }
  /** It is not known yet what there is, only how much of it. */
  | { is: "wait"; head: string; leaves: number }
  | { is: "branches"; head: string; branches: Branch[]; after: string | null }

/** What the person did here a moment ago, and what takes it back. */
export type Undos = ReadonlyMap<string, Act>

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

const some = (n: number) => (n === 1 ? "a memory" : count(n, "memory", "memories"))
const DID = { recall: "used", remember: "saved", move: "changed", forget: "forgot", rearrange: "rearranged" }
type Who = Did & { agent: string | null; near?: boolean }

/** "Claude used 2 memories". Only one that was somewhere else before was moved. */
export const headOf = ({ tool, agent, known, near }: Who, n: number, isMoved = false) => {
  if (known) return `${agentName(agent)} already knew this`
  if (near) return `${agentName(agent)} found ${some(n)} that may matter`
  return `${agentName(agent)} ${isMoved ? "moved" : DID[tool]} ${some(n)}`
}

const line = (text: string): Saying => ({ is: "line", text })

/**
 * One call in plain words. The call names its memories itself, so they are there at once and stay, whatever becomes of the
 * chat. `around` adds how they are now. `offline`: nothing can be asked now, and so nothing can be changed here.
 */
export function say(call: Call, around: Around | null, offline = false, undos: Undos = new Map()): Saying {
  const saying = sayCall(call, around, offline, undos)
  if (!offline || saying.is !== "branches") return saying
  const still = ({ below, ...leaf }: Leaf): Leaf => ({ ...leaf, below: below && { ...below, acts: [] } })
  return {
    ...saying,
    branches: saying.branches.map(({ place, leaves }) => ({ place, leaves: leaves.map(still) })),
  }
}

function sayCall(call: Call, around: Around | null, offline: boolean, undos: Undos): Saying {
  const { tool, state, notes, asks } = call
  if (state === "running") return sayRunning(call)
  if (tool === "forget") return sayForgotten(call, around, offline, undos)
  if (state === "stopped")
    return tool === "recall" ? line("The search in the memory was stopped.") : sayAsked(call, FAILED)
  if (state === "failed")
    return tool === "recall" ? line("The memory could not be searched.") : sayAsked(call, FAILED)
  if (call.chats) return line(`${agentName(call.agent)} looked in past chats.`)
  if (!notes.length)
    return line(`${agentName(call.agent)} looked in the memory. Nothing directly about this.`)

  const there = around?.notes.filter(
    ({ note, newer }) => !(newer ?? note).hidden || undos.has((newer ?? note).id),
  )
  // It stays moved, also when somebody has changed its words since.
  const isMoved = tool === "move" && ((asks.place.length > 0 && !asks.title) || Boolean(there?.[0]?.note.was))
  const head = headOf(call, notes.length, isMoved)
  const now = there && leavesOf(there, around!, call, undos)
  const leaves = notes.flatMap((named): Leaf[] => {
    const at = there?.findIndex(({ note }) => note.id.startsWith(named.id)) ?? -1
    if (at >= 0) return [now![at]]
    if (!named.title) return []
    if (around) return [leafOfNamed(named, { text: "Forgotten since" }, true)]
    return [leafOfNamed(tool === "remember" && !call.known ? { ...named, text: asks.text } : named)]
  })
  if (!leaves.length) {
    if (!around) return offline ? line(`${head}.`) : { is: "wait", head, leaves: notes.length }
    const [it, they] = call.known || call.near ? [". It was", ". They were"] : [" that was", " that were"]
    const all = notes.length === 1 ? it : they
    return line(`${head}${all} forgotten since.`)
  }
  const gone = around ? notes.length - leaves.length : 0
  return {
    is: "branches",
    head,
    branches: branchesOf(leaves),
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

function sayForgotten(
  { agent, state, notes: [named], known, chats }: Call,
  around: Around | null,
  offline: boolean,
  undos: Undos,
): Saying {
  const who = agentName(agent)
  if (state === "stopped") return line("Nothing was forgotten.")
  if (known) return line("It was forgotten already.")
  if (chats) return line(`${who} forgot something from a past chat.`)
  const isFailed = state === "failed"
  const head = `${who} ${isFailed ? "could not forget" : "forgot"} a memory`
  const show = (leaf: Leaf): Saying => ({ is: "branches", head, branches: branchesOf([leaf]), after: null })
  const note = around?.notes[0]?.note
  if (note) {
    if (isFailed)
      return show(
        leafOf(note, {
          text: note.confirmed ? "You approved it, so only you can forget it" : "It is still there",
        }),
      )
    return show(
      leafOf(note, note.hidden ? hidden(note, around!.mayChange, undos) : { text: "You brought it back" }),
    )
  }
  if (named?.title) return show(leafOfNamed(named, isFailed ? null : { text: "Forgotten" }, !isFailed))
  if (named && !around && !offline) return { is: "wait", head, leaves: 1 }
  return line(isFailed ? "Nothing was forgotten." : `${head}. You can bring it back in Vixi Memory.`)
}

const mark = (id: string, field: Mark["field"], on: boolean): Mark[] => [{ id, field, on }]

const hidden = ({ id }: Note, mayChange: boolean, undos: Undos): Below => ({
  text: "Forgotten",
  acts: mayChange ? [undos.get(id) ?? { label: "Undo", marks: mark(id, "hidden", false) }] : [],
})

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
    return leafOf(
      did.tool === "recall" ? asHeard(note) : note,
      belowOf(note, { ...did, rival, isNewer: entry.newer !== null, mayChange, undos }),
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
  mayChange: boolean
  undos: Undos
}

function belowOf(note: Note, { tool, known, rival, isNewer, mayChange, undos }: Known): Below | null {
  const { id, confirmed, accepted, changed } = note
  const undo = undos.get(id)
  const acts = undo ? [undo] : []
  if (note.hidden) return hidden(note, mayChange, undos)
  if (rival !== null) return { text: `Disagrees with ${rival ? `“${rival}”` : "another memory"}`, loud: true }
  if (isNewer) return { text: "Changed since then", acts }
  const was = tool === "move" ? note.was : null
  if (was) return { text: "Moved from", place: was }
  if (!confirmed && !accepted) {
    if (!mayChange) return { text: WAITS }
    const answers = [
      { label: "Approve", marks: mark(id, "confirmed", true).map((one) => ({ ...one, changed })) },
      { label: "Forget", marks: mark(id, "hidden", true) },
    ]
    return { text: WAITS, acts: answers }
  }
  if (!undo && (tool !== "remember" || known)) return null
  return { text: confirmed ? "Approved" : "Approved automatically", acts }
}
