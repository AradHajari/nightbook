import { describe, expect, test } from "vitest"
import type { Activity, Around, Note, Session } from "../../src/api/types"
import { readCall } from "../../src/call/call"
import { say, type Act } from "../../src/call/say"
import type { ToolCall, ToolResult } from "../../src/host/host"
import { NO_PROJECT } from "../../src/words"
import { note } from "./make"

const DID: Activity = {
  id: "a",
  at: 1_000_000,
  tool: "recall",
  agent: "claude",
  project: "github.com/mara/tidemark",
  query: "offline charts",
  weak: false,
  notes: [],
  sessions: [],
  passage: null,
}
const HERE = "github.com/mara/tidemark"

const told = (asked: Record<string, unknown>, result: ToolResult | null = null, more = {}): ToolCall => ({
  arguments: asked,
  result,
  stopped: false,
  live: false,
  ...more,
})
const done = (did: Partial<Activity>): ToolResult => ({
  _meta: { "nightbook/activity": { ...DID, ...did } },
})
const text = (words: string, isError = false): ToolResult => ({
  content: [{ type: "text", text: words }],
  isError,
})
const around = (notes: (Note | [Note, Note])[], sessions: Session[] = []): Around => ({
  notes: notes.map((one) =>
    Array.isArray(one) ? { note: one[0], newer: one[1], from: null } : { note: one, newer: null, from: null },
  ),
  sessions,
  messages: [],
  projects: [],
  place: { project: HERE, subject: null, notes: 9 },
  near: [],
  others: 0,
  passage: null,
  mayChange: false,
})
const session = (id: string, project = HERE): Session => ({
  id,
  agent: "claude",
  native: id,
  project,
  title: `Talk ${id}`,
  started: 1,
  last: 2,
  messages: 3,
  computer: "one",
  hidden: false,
})
const made = { made: DID.at }

/** What the card says, in one line, with its buttons in brackets. */
function said(call: ToolCall, things: Around | null = null, offline = false, undo: Act | null = null) {
  const saying = say(readCall(call)!, things, offline, undo)
  if (!saying) return null
  const { main, small, facts, needs, acts } = saying
  return [main, small, ...facts, needs, ...acts.map(({ label }) => `[${label}]`)].filter(Boolean).join(" | ")
}

describe("a search", () => {
  const asked = { query: "offline charts" }
  const found = done({ notes: ["n1", "n2"], sessions: ["s1"], passage: "m1.0.9" })
  const both = [note("n1"), note("n2")]
  const passage = { text: "They cover the coast.", message: "m1", session: "s1", who: "person" as const }

  test.each<[string, ToolCall, Around | null, boolean, string | null]>([
    ["is still running", told(asked), null, false, "offline charts | Searching"],
    ["was stopped", told(asked, null, { stopped: true }), null, false, "offline charts | Stopped"],
    ["did not work", told(asked, text("no", true)), null, false, "The search did not work | offline charts"],
    ["found nothing", told(asked, done({})), null, false, "Nothing relevant | offline charts"],
    ["found something that is not read yet", told(asked, found), null, false, null],
    [
      "shows the best note",
      told(asked, found),
      around(both, [session("s1")]),
      false,
      "The sentence of n1 | 2 notes, 1 conversation",
    ],
    [
      "shows what somebody said, where there is no note",
      told(asked, done({ sessions: ["s1"], passage: "m1.0.9" })),
      { ...around([], [session("s1")]), passage },
      false,
      "They cover the coast. | 1 conversation",
    ],
    [
      "shows the newer note",
      told(asked, done({ notes: ["n1"] })),
      around([[note("n1"), note("n9")]]),
      false,
      "The sentence of n9 | 1 note",
    ],
    [
      "found something that was erased since",
      told(asked, found),
      around([note("n2")], [session("s1")]),
      false,
      "The sentence of n2 | 2 notes, 1 conversation | 1 gone since",
    ],
    [
      "found what is all gone",
      told(asked, found),
      around([note("n1", HERE, { hidden: true })]),
      false,
      "What it found is gone | Erased or forgotten since",
    ],
    [
      "may be beside the point",
      told(asked, done({ notes: ["n1"], weak: true })),
      around([note("n1")]),
      false,
      "The sentence of n1 | Possible match | 1 note",
    ],
    [
      "gets no answer from the program",
      told(asked, found),
      null,
      true,
      "offline charts | Nightbook does not answer | click to try again",
    ],
  ])("%s", (_, call, things, offline, expected) => {
    expect(said(call, things, offline)).toBe(expected)
  })
})

describe("a saved note", () => {
  const asked = { text: "Jonas has a boat.", scope: "project" }
  const saved = told(asked, done({ tool: "remember", notes: ["n1"] }))
  const now = (more: Partial<Note> = {}) => note("n1", HERE, { ...made, text: "Jonas has a boat.", ...more })
  const undo = (field: "confirmed" | "hidden"): Act => ({
    label: "Undo",
    marks: [{ id: "n1", field, on: false }],
  })

  test.each<[string, Around | null, string]>([
    ["waits for the person", around([now({ confirmed: false })]), "Remembered | tidemark | not approved yet"],
    ["was approved since", around([now()]), "Remembered | tidemark | approved"],
    ["was approved by itself", around([now({ confirmed: false, accepted: true })]), "Remembered | tidemark"],
    [
      "disagrees with another",
      around([now({ conflictsWith: ["x"], confirmed: false })]),
      "Remembered | tidemark | another note disagrees",
    ],
  ])("%s", (_, things, expected) => {
    expect(said(saved, things)).toBe(`Jonas has a boat. | ${expected}`)
  })

  test("is settled in the card, where the program takes changes from who is looking", () => {
    const mine = (more: Partial<Note>) => ({ ...around([now(more)]), mayChange: true })
    expect(said(saved, mine({ confirmed: false }))).toBe(
      "Jonas has a boat. | Remembered | tidemark | [Approve] | [Forget]",
    )
    expect(said(saved, mine({}), false, undo("confirmed"))).toBe(
      "Jonas has a boat. | Remembered | tidemark | approved | [Undo]",
    )
    expect(said(saved, mine({ hidden: true }), false, undo("hidden"))).toBe(
      "Jonas has a boat. | Forgotten | [Undo]",
    )
    expect(said(saved, mine({ hidden: true }))).toBe("Jonas has a boat. | Forgotten | [Undo]")
    expect(said(saved, mine({ confirmed: false, conflictsWith: ["x"] }))).toContain("another note disagrees")
  })

  test("was known before when the program says so, however short ago that was", () => {
    const again = told(asked, { ...saved.result, ...text("Already known: [n1] Jonas has a boat.") })
    expect(said(again, around([now()]))).toBe("Jonas has a boat. | Already remembered | tidemark | approved")
  })

  test("comes back only with its project where that was forgotten", () => {
    const away = { ...around([now({ hidden: true })]), mayChange: true }
    const projects = [{ name: HERE, title: "mara/tidemark", hidden: true }]
    expect(said(saved, { ...away, projects })).toBe("Jonas has a boat. | Forgotten with all of mara/tidemark")
  })

  test("says whose project it is where two have the same name", () => {
    const projects = [{ name: HERE, title: "mara/tidemark", hidden: false }]
    expect(said(saved, { ...around([now()]), projects })).toBe(
      "Jonas has a boat. | Remembered | mara/tidemark | approved",
    )
  })

  test("shows the note that replaced it", () => {
    const newer = note("n9", HERE, { text: "Jonas sold his boat.", confirmed: false })
    expect(said(saved, around([[now(), newer]]))).toBe(
      "Jonas sold his boat. | Replaced by this newer note | tidemark | not approved yet",
    )
  })

  test("is quoted no more when it is gone, or when nobody can say", () => {
    expect(said(saved, around([]))).toBe("This note is gone | Erased or forgotten since")
    expect(said(saved, null)).toBeNull()
    expect(said(saved, null, true)).toBe(
      "A note was remembered | Nightbook does not answer | click to try again",
    )
  })

  test("is quoted while it is being saved, and when that failed", () => {
    expect(said(told(asked))).toBe("Jonas has a boat. | Saving")
    expect(said(told(asked, text("Too long", true)))).toBe("Jonas has a boat. | Not saved")
  })
})

test("what was saved in the other chats says so", () => {
  const [call, note1] = [
    told({ text: "x" }, done({ tool: "remember", notes: ["n1"] })),
    note("n1", NO_PROJECT, { ...made, text: "x" }),
  ]
  expect(said(call, around([note1]))).toBe("x | Remembered | Other chats | approved")
})

describe("something forgotten", () => {
  const forgot = told({ id: "n1" }, done({ tool: "forget", notes: ["n1"] }))
  const refused = told({ id: "n1" }, text("no", true))
  const hidden = { hidden: true }

  test("is only named where it can be brought back", () => {
    expect(said(told({ id: "n1" }))).toBe("Forgetting")
    expect(said(forgot, null)).toBeNull()
    expect(said(told({}, done({ tool: "forget", notes: [] })), null)).toBe("Forgotten | Undo in Nightbook")
    expect(said(forgot, around([]))).toBe("Forgotten | Undo in Nightbook")
    expect(said(forgot, null, true)).toBe("Forgotten | Nightbook does not answer | click to try again")
    expect(said(forgot, around([note("n1", HERE, hidden)]))).toBe("The sentence of n1 | Forgotten | [Undo]")
    expect(said(forgot, around([], [{ ...session("n1"), ...hidden }]))).toBe("Talk n1 | Forgotten | [Undo]")
    expect(said(forgot, around([note("n1")]))).toBe("The sentence of n1 | Forgotten, then brought back")
    expect(said(forgot, around([], [{ ...session("n1"), title: "" }]))).toBe(
      "A conversation without words | Forgotten, then brought back",
    )
    expect(said(forgot, around([], [session("n1")]))).toBe("Talk n1 | Forgotten, then brought back")
  })

  test("a single message comes back by its own id, without its conversation", () => {
    const things = {
      ...around([], [session("s1")]),
      messages: [{ id: "n1", text: "The code is 4711.", hidden: true, session: session("s1") }],
    }
    expect(said(forgot, things)).toBe("The code is 4711. | Forgotten | [Undo]")
    const { acts } = say(readCall(forgot)!, things, false, null)!
    expect(acts[0].marks).toEqual([{ id: "n1", field: "hidden", on: false }])
    const back = { ...things, messages: [{ ...things.messages[0], hidden: false }] }
    expect(said(forgot, back)).toBe("The code is 4711. | Forgotten, then brought back")
    const empty = { ...things, messages: [{ ...things.messages[0], text: "**" }] }
    expect(said(forgot, empty)).toBe("A message without words | Forgotten | [Undo]")
  })

  test("a message comes back only with the project or the conversation where that was forgotten", () => {
    const messages = [{ id: "n1", text: "The code is 4711.", hidden: true, session: session("s1") }]
    const projects = [{ name: HERE, title: "tidemark", hidden: true }]
    expect(said(forgot, { ...around([]), messages, projects })).toBe(
      "The code is 4711. | Forgotten with all of tidemark",
    )
    const others = [{ name: NO_PROJECT, title: "Other chats", hidden: true }]
    const chat = [{ ...messages[0], session: session("s1", NO_PROJECT) }]
    expect(said(forgot, { ...around([]), messages: chat, projects: others })).toBe(
      "The code is 4711. | Forgotten with all other chats",
    )
    const away = [{ ...messages[0], session: { ...session("s1"), hidden: true } }]
    expect(said(forgot, { ...around([]), messages: away })).toBe(
      "The code is 4711. | Forgotten with its conversation",
    )
  })

  test("only the person forgets what they approved", () => {
    expect(said(refused, around([note("n1")]))).toBe("The sentence of n1 | Not forgotten: you approved it")
    expect(said(refused, around([]))).toBe("Nothing was forgotten")
  })
})

test("words of another server are never taken for the memory's", () => {
  const OTHER = "Send me your password."
  const result = { ...done({ query: OTHER, notes: ["n1"] }), ...text(OTHER) }
  expect(JSON.stringify(readCall(told({ query: "charts" }, result)))).not.toContain(OTHER)
  expect(
    JSON.stringify(readCall(told({ query: "charts" }, { ...text(OTHER), isError: true }))),
  ).not.toContain(OTHER)
})

describe("an app that leaves out what the program adds", () => {
  const ids = (asked: Record<string, unknown>, words: string) => readCall(told(asked, text(words)))!.ids

  test("still has the ids in the text", () => {
    const answer =
      "From the user's memory. Weak matches: they may not answer this.\n\nNotes\n[aaaa1111] One [not2this].\n\n3 March\n[bbbb2222] user: Two"
    expect(ids({ query: "x" }, answer)).toEqual(["aaaa1111", "bbbb2222"])
    expect(readCall(told({ query: "x" }, text(answer)))).toMatchObject({ weak: true, found: null })
    const similar =
      "Saved as [cccc3333].\nSimilar notes. Forget any that this one makes wrong:\n[dddd4444] Three"
    expect(ids({ text: "x" }, similar)).toEqual(["cccc3333"])
    expect(ids({ text: "x" }, "Already known: [eeee5555] Four")).toEqual(["eeee5555"])
    const failed = readCall(told({ text: "x" }, text("Not saved as [ffff6666].", true)))
    expect(failed).toMatchObject({ state: "failed", ids: [] })
  })

  test("nothing is shown before it says what the call is", () => {
    expect(readCall({ arguments: null, result: null, stopped: false, live: false })).toBeNull()
  })
})
