import type { Activity, Named, Plan } from "../api/types"
import type { ToolCall } from "../host/host"

/** What an agent does with the memory in one call. */
export type Call = {
  tool: Activity["tool"]
  state: "running" | "done" | "failed" | "stopped"
  agent: string | null
  /** What the agent wants to save, in its own words. */
  asks: { text: string; title: string; place: string[]; corrects: boolean }
  /** The memories it touched, the best first. */
  notes: Named[]
  /** None of them answers it. They only probably matter. */
  near: boolean
  /** It was saved already, or forgotten. */
  known: boolean
  /** Version 0.1 looked in past chats, and found nothing else there. */
  chats: boolean
  /** What the agent wants to change, and what waits for the person. */
  plan: Plan | null
  /** When it was done, if the program said so. */
  at: number | null
}

/** Version 0.1 named the chats too. */
type Did = Omit<Activity, "notes"> & { notes: (string | Partial<Named>)[]; sessions?: string[] }

/**
 * Reads a call as an app shows it. An app that leaves out what the program adds for this card still has the text. Of that
 * only the ids are taken: another server could have written it, and its words would look like the memory's.
 */
export function readCall({ arguments: asked, result, stopped }: ToolCall): Call | null {
  // Under the former name in chats from before 0.3.
  const did = (result?._meta?.["vixi-memory/activity"] ?? result?._meta?.["nightbook/activity"]) as
    Did | undefined
  const text = result?.content?.map((part) => part.text ?? "").join("\n") ?? ""
  const given = (name: string) => (typeof asked?.[name] === "string" ? (asked[name] as string).trim() : "")
  const wanted = toolOf(asked)
  // With an id and another sentence, a memory was corrected and not moved.
  const tool = did?.tool ?? (wanted === "move" && text.startsWith("Saved as ") ? "remember" : wanted)
  if (!tool) return null
  const answer = did ? namesIn(did) : result?.isError ? { notes: [], chats: false } : read(tool, text)
  const asks = given("id")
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
      corrects: tool === "remember" && Boolean(given("replaces") || asks),
    },
    known:
      did?.known ??
      ["Already known: ", "It is forgotten already", "That was replaced already"].some((words) =>
        text.startsWith(words),
      ),
    // The text does not say which of them it was really about, so nobody can say that they were used.
    near: did ? (did.near ?? false) : tool === "recall" && answer.notes.length > 0,
    at: did?.at ?? null,
    plan: did?.plan ?? null,
    ...answer,
    // An answer that names nothing is still about the one that was asked for.
    ...(tool === "forget" && asks && !answer.chats && !answer.notes.length && { notes: [only(asks)] }),
  }
}

function toolOf(asked: ToolCall["arguments"]): Activity["tool"] | null {
  if (!asked) return null
  if ("query" in asked) return "recall"
  if (["topics", "changes", "from", "to"].some((name) => name in asked)) return "rearrange"
  if ("text" in asked && !("id" in asked)) return "remember"
  if (!("id" in asked)) return null
  return ["text", "title", "place", "about"].some((name) => name in asked) ? "move" : "forget"
}

const only = (id: string): Named => ({ id, title: "", place: [] })

function namesIn({ notes, sessions = [] }: Did) {
  const named = notes.map((note): Named => {
    if (typeof note === "string") return only(note)
    const { id, title, place } = note
    const names = Array.isArray(place) ? place.filter((name) => typeof name === "string") : []
    return { id: String(id), title: names.length && typeof title === "string" ? title : "", place: names }
  })
  return { notes: named, chats: !notes.length && sessions.length > 0 }
}

const OLD = /^From the user's memory: notes, then excerpts/
/** After the memories about it come others for the app alone, and past chats. */
const OTHERS = /^(No memory is directly about this|Others that may matter here|From past chats)/m
/** Its memories stood in a part of their own. */
const OLD_NOTES = /^Notes\n(.*?)(\n\n|$(?![^]))/ms

function read(tool: Activity["tool"], text: string) {
  // These name only what stays.
  if (tool === "forget" || tool === "rearrange") return { notes: [], chats: false }
  if (tool !== "recall") return { notes: idsIn(text).slice(0, 1).map(only), chats: false }
  const isOld = OLD.test(text)
  const ids = idsIn(isOld ? (OLD_NOTES.exec(text)?.[1] ?? "") : text.slice(0, OTHERS.exec(text)?.index))
  return { notes: ids.map(only), chats: isOld && !ids.length }
}

const idsIn = (text: string) => [
  ...new Set([...text.matchAll(/(?:^|: |as )\[([0-9a-z]{6,})(?::\d+)?\]/gm)].map(([, id]) => id)),
]
