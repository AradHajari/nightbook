import type { Activity, Named } from "../api/types"
import type { ToolCall } from "../host/host"

/** What an agent does with the memory in one call. */
export type Call = {
  tool: Activity["tool"]
  state: "running" | "done" | "failed" | "stopped"
  agent: string | null
  /** What the agent wants to save, in its own words. */
  asks: { text: string; title: string; place: string[] }
  /** The memories it touched, the best first. */
  ids: string[]
  /** It was saved already. */
  known: boolean
  /** Version 0.1 looked in past chats, and found nothing else there. */
  chats: boolean
  /** When it was done, if the program said so. */
  at: number | null
}

/** Before version 0.2 there were only ids, and those of the conversations too. */
type Did = Omit<Activity, "notes"> & { notes: (string | Named)[]; sessions?: string[] }

/**
 * Reads a call as an app shows it. An app that leaves out what the program adds for this card still has the text. No
 * words are taken from the result, only ids: another server could have written it, and they would look like the memory's.
 */
export function readCall({ arguments: asked, result, stopped }: ToolCall): Call | null {
  const did = result?._meta?.["nightbook/activity"] as Did | undefined
  const text = result?.content?.map((part) => part.text ?? "").join("\n") ?? ""
  const given = (name: string) => (typeof asked?.[name] === "string" ? (asked[name] as string).trim() : "")
  const tool = did?.tool ?? toolOf(asked)
  if (!tool) return null
  const answer = result?.isError ? { ids: [], chats: false } : did ? idsOf(did) : read(tool, text)
  return {
    tool,
    state: result?.isError ? "failed" : result ? "done" : stopped ? "stopped" : "running",
    agent: did?.agent ?? null,
    asks: {
      text: given("text"),
      title: given("title"),
      place: given("place")
        .split("/")
        .map((name) => name.trim())
        .filter(Boolean),
    },
    known: did?.known ?? text.startsWith("Already known: "),
    at: did?.at ?? null,
    ...answer,
    ...(tool === "forget" && !answer.chats && { ids: [given("id")].filter(Boolean) }),
  }
}

function toolOf(asked: ToolCall["arguments"]): Activity["tool"] | null {
  if (!asked) return null
  if ("query" in asked) return "recall"
  if ("text" in asked && !("id" in asked)) return "remember"
  if (!("id" in asked)) return null
  return ["text", "title", "place", "about"].some((name) => name in asked) ? "move" : "forget"
}

const idsOf = ({ notes, sessions = [] }: Did) => ({
  ids: notes.map((note) => (typeof note === "string" ? note : note.id)),
  chats: !notes.length && sessions.length > 0,
})

const OLD = /^From the user's memory: notes, then excerpts/
const CHATS = /^From past chats/m
/** Its memories stood in a part of their own. */
const OLD_NOTES = /^Notes\n(.*?)(\n\n|$(?![^]))/ms

function read(tool: Activity["tool"], text: string) {
  if (tool !== "recall") return { ids: idsIn(text).slice(0, 1), chats: false }
  const isOld = OLD.test(text)
  const ids = idsIn(isOld ? (OLD_NOTES.exec(text)?.[1] ?? "") : text.split(CHATS)[0])
  return { ids, chats: isOld && !ids.length }
}

const idsIn = (text: string) => [
  ...new Set([...text.matchAll(/(?:^|: |as )\[([0-9a-z]{6,})(?::\d+)?\]/gm)].map(([, id]) => id)),
]
