import type { Activity } from "../api/types"
import type { ToolCall } from "../host/host"

/** What an agent does with the memory in one call. */
export type Call = {
  tool: Activity["tool"]
  state: "running" | "done" | "failed" | "stopped"
  /** What the agent asks for, or what it wants to save. */
  words: string
  /** The notes, conversations and messages it touched, the best first. */
  ids: string[]
  /** The place of the sentence it found. */
  passage: string | null
  /** How many of each it found, if the program said so. */
  found: { notes: number; sessions: number } | null
  weak: boolean
  /** The memory had the note already that the agent wanted to save. */
  known: boolean
  /** When it was done, if the program said so. */
  at: number | null
}

/**
 * Reads a call as an app shows it. An app that leaves out what the program adds for this card still has the text. No
 * words are taken from the result, only ids: another server could have written it, and they would look like the memory's.
 */
export function readCall({ arguments: asked, result, stopped }: ToolCall): Call | null {
  const did = result?._meta?.["nightbook/activity"] as Activity | undefined
  const text = result?.content?.map((part) => part.text ?? "").join("\n") ?? ""
  const given = (name: string) => (typeof asked?.[name] === "string" ? (asked[name] as string).trim() : "")
  const tool = did?.tool ?? toolOf(asked)
  if (!tool) return null
  const touched = did ? [...did.notes, ...did.sessions] : result?.isError ? [] : idsIn(tool, text)
  return {
    tool,
    state: result?.isError ? "failed" : result ? "done" : stopped ? "stopped" : "running",
    words: given(tool === "recall" ? "query" : "text"),
    ids: tool === "forget" ? [given("id")].filter(Boolean) : touched,
    passage: did?.passage ?? null,
    found: did ? { notes: did.notes.length, sessions: did.sessions.length } : null,
    weak: did?.weak ?? text.includes("Weak matches"),
    known: text.startsWith("Already known: "),
    at: did?.at ?? null,
  }
}

function toolOf(asked: ToolCall["arguments"]): Activity["tool"] | null {
  if (!asked) return null
  if ("query" in asked) return "recall"
  if ("text" in asked) return "remember"
  return "id" in asked ? "forget" : null
}

/** What was saved comes first, and similar notes after it. */
function idsIn(tool: Activity["tool"], text: string) {
  const ids = [...text.matchAll(/(?:^|: |as )\[([0-9a-z]{6,})(?::\d+)?\]/gm)].map(([, id]) => id)
  return tool === "recall" ? [...new Set(ids)] : ids.slice(0, 1)
}
