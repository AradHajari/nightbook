import { describe, expect, test } from "vitest"
import type { Group, Plan, Seen } from "../../src/api/types"
import { ALONE } from "../../src/plan/plan"
import {
  becameOf,
  headOf,
  leafOfOne,
  oneOf,
  rowsOf,
  rowsOfPlan,
  savedPlan,
  staysOf,
  undoable,
} from "../../src/plan/plain"

const seen = (title: string, place: string, more: Partial<Seen> = {}): Seen => ({
  ...{ id: title, title, text: `${title}, in a sentence.`, place: place.split("/") },
  ...{ state: "shown", about: [], ...more },
})
const group = (kind: Group["kind"], before: Seen[], after: Seen[], more: Partial<Group> = {}): Group => ({
  ...{ n: 0, kind, before, after, ...ALONE, ...more },
})
const plan = (groups: Group[], before = 1, after = 1, more: Partial<Plan> = {}): Plan => ({
  ...{ id: "p", agent: "claude", at: 0, why: null, state: "applied", mark: "m" },
  ...{ counts: { before, after }, groups, ...more },
})
const boat = seen("The boat is at berth 14", "People/Jonas")
const tide = seen("Tides come from SMHI", "Projects/Harbour")
const both = seen("Jonas and the tides", "Projects/Harbour")
const moved = group("move", [boat], [{ ...boat, place: ["People", "Jonas", "Boat"] }])
const head = (...asked: Parameters<typeof plan>) => headOf(plan(...asked), "Claude")
/** Each row in one line of text. */
const said = (...groups: Group[]) =>
  rowsOf(groups).map(({ title, line, place }) => [title, [line, place.join(" › ")].join(" ").trim()])

describe("the line on top", () => {
  test("says what was done with the only one", () => {
    expect(head([group("add", [], [boat])], 0, 1)).toBe("Claude saved a memory")
    expect(head([group("reword", [boat], [{ ...boat, text: "Berth 15." }])])).toBe("Claude changed a memory")
    expect(head([group("move", [boat], [{ ...boat, title: "Berth 14" }])])).toBe("Claude changed a memory")
    expect(head([moved])).toBe("Claude moved a memory")
    expect(head([group("forget", [boat], [])], 1, 0)).toBe("Claude removed a memory")
  })

  test("counts more of them, and says how many they became only if they are fewer", () => {
    const merge = group("merge", [boat, tide], [both])
    const many = group("merge", Array(1200).fill(boat), [both])
    expect(head([merge], 2, 1)).toBe("Claude changed 2 memories")
    expect(head([many], 1200, 1)).toBe("Claude changed 1,200 memories")
    expect(head([group("split", [both], [boat, tide])], 1, 2)).toBe("Claude changed a memory")
    const [add, forget] = [group("add", [], [boat]), group("forget", [tide], [])]
    expect(head([add, add], 0, 2)).toBe("Claude saved 2 memories")
    expect(head([forget, forget], 2, 0)).toBe("Claude removed 2 memories")
    // The new ones count too, and with them "4 became 5" would say nothing.
    expect(head([moved, moved, moved, moved, add], 4, 5)).toBe("Claude changed 5 memories")
    expect(becameOf(plan([moved, forget, forget, add], 3, 2))).toBe("")
    expect(becameOf(plan([group("split", [both], [boat, tide])], 1, 2))).toBe("")
    expect(becameOf(plan([merge], 1200, 32))).toBe("1,200 became 32")
    expect(becameOf(plan([merge], 5, 5))).toBe("")
    expect(becameOf(plan([merge], 5, 0))).toBe("")
  })
})

describe("a row", () => {
  test("says in a few words what became of it", () => {
    expect(said(group("merge", [boat, tide], [both]))).toEqual([[both.title, "One memory instead of two"]])
    expect(said(group("merge", [boat, tide, both], [both]))[0][1]).toBe("One memory instead of three")
    expect(said(group("split", [both], [boat, tide]))).toEqual([[both.title, "Two memories instead of one"]])
    expect(said(group("split", [both], Array(12).fill(boat)))[0][1]).toBe("12 memories instead of one")
    const other = { ...boat, text: "Berth 15." }
    expect(said(group("reword", [boat], [other]))[0][1]).toBe("Changed")
    expect(said(group("reword", [boat], [{ ...other, title: "Berth 15" }]))).toEqual([
      ["Berth 15", `Was called “${boat.title}”`],
    ])
    expect(said(moved)).toEqual([[boat.title, "Now under Boat"]])
    expect(said(group("move", [boat], [{ ...boat, place: ["Work"] }]))[0][1]).toBe("Now under Work")
    expect(said(group("move", [boat], [{ ...boat, title: "Berth 14" }]))).toEqual([
      [boat.title, "Now called Berth 14"],
    ])
    expect(said(group("move", [boat], [{ ...boat, about: ["Tides"] }]))[0][1]).toBe("Also about Tides")
    expect(said(group("move", [{ ...boat, about: ["Tides"] }], [boat]))[0][1]).toBe("No longer about Tides")
    expect(said(group("forget", [boat], []))[0][1]).toBe("Removed")
    expect(said(group("add", [], [boat]))[0][1]).toBe("New in Jonas")
  })

  test("names a topic that has another name or another place", () => {
    const topic = (from: string, to: string) =>
      said(group("topic", [], [], { from: from.split("/"), to: to.split("/") }))
    expect(topic("Projects/Harbour", "Projects/Port")).toEqual([["Harbour", "Now called Port"]])
    expect(topic("Projects/Harbour", "Work/Harbour")).toEqual([["Harbour", "Now under Work"]])
  })

  test("is there for what goes along too", () => {
    const also = [
      { ...tide, goes: true },
      { ...both, about: ["Port"], goes: false },
    ]
    const rows = rowsOf([group("merge", [boat, boat], [boat], { also })])
    expect(rows.map(({ line, isGone }) => [line, isGone])).toEqual([
      ["One memory instead of two", false],
      ["Removed", true],
      ["Now about Port", false],
    ])
    expect(new Set(rows.map(({ key }) => key)).size).toBe(3)
  })

  test("keeps long titles, those from the right, and two that are the same", () => {
    const long = seen("A very long title ".repeat(20).trim(), "Me")
    const right = seen("הסירה של יונתן", "Me")
    const rows = said(...[long, right, boat, boat].map((one, n) => group("forget", [one], [], { n })))
    expect(rows.map(([title]) => title)).toEqual([long.title, right.title, boat.title, boat.title])
  })

  test("is open from the start where something comes with every answer from now on", () => {
    const into = { ...boat, place: ["Me", "Must know"] }
    const isOpen = (one: Group) => rowsOf([one])[0].isOpen
    expect(isOpen(group("move", [boat], [into]))).toBe(true)
    expect(isOpen(group("reword", [into], [{ ...into, text: "Other." }]))).toBe(true)
    expect(isOpen(group("move", [into], [boat]))).toBe(false)
    expect(isOpen(moved)).toBe(false)
    // The same words are not said twice.
    expect(rowsOf([group("move", [boat], [into])])[0]).toMatchObject({ old: [], now: [{ text: boat.text }] })
    expect(said(group("move", [boat], [into]))[0][1]).toBe("Now in Must know")
    expect(said(group("merge", [boat, tide], [into]))[0][1]).toBe("Now in Must know")
    expect(said(group("add", [], [into]))[0][1]).toBe("New in Must know")
    // It is the first one, wherever the agent had it.
    const rows = rowsOfPlan(plan([moved, moved, { ...group("add", [], [into]), n: 7 }]))
    expect(rows.map(({ n }) => n)).toEqual([7, 0, 0])
  })

  test("has inside what its one line does not say", () => {
    const inside = (one: Group) => {
      const [{ old, now }] = rowsOf([one])
      return { old, now }
    }
    const work = { ...boat, title: "Berth 15", place: ["Work"] }
    expect(inside(group("move", [boat], [work]))).toEqual({
      old: [{ title: boat.title, place: boat.place }],
      now: [{ place: ["Work"], text: boat.text }],
    })
    expect(inside(group("reword", [boat], [{ ...boat, text: "Berth 15.", place: ["Work"] }]))).toEqual({
      old: [{ place: boat.place, text: boat.text }],
      now: [{ place: ["Work"], text: "Berth 15." }],
    })
    expect(inside(moved)).toEqual({ old: [], now: [{ text: boat.text }] })
    const parts = [
      { ...boat, title: "Visa cards", text: "Takes Visa." },
      { ...both, text: both.title },
    ]
    expect(inside(group("split", [boat], parts))).toEqual({
      old: [{ text: boat.text }],
      // A title that is the sentence is there once.
      now: [
        { title: "Visa cards", text: "Takes Visa." },
        { place: both.place, text: both.title },
      ],
    })
    const topic = { from: ["Projects", "Harbour"], to: ["Work", "Port"] }
    expect(inside(group("topic", [], [], topic))).toEqual({
      old: [{ place: topic.from }],
      now: [{ place: topic.to }],
    })
  })
})

describe("the only memory", () => {
  const only = (one: Group) => leafOfOne(one)

  test("is one that nothing went along with", () => {
    expect(oneOf(plan([moved]))).toBe(moved)
    expect(oneOf(plan([moved, moved]))).toBeNull()
    expect(oneOf(plan([group("merge", [boat, tide], [both])]))).toBeNull()
    expect(oneOf(plan([{ ...moved, also: [{ ...tide, goes: true }] }]))).toBeNull()
  })

  test("says where it was, and what it said before", () => {
    expect(only(moved)).toMatchObject({ below: { text: "Was in", place: ["Jonas"] }, text: null, old: null })
    const again = { ...boat, title: "Berth 14", place: ["Work"] }
    expect(only(group("move", [boat], [again])).below).toMatchObject({
      text: `Was called “${boat.title}”, in`,
      place: ["People", "Jonas"],
    })
    const other = group("reword", [boat], [{ ...boat, text: "Berth 15." }])
    expect(only(other)).toMatchObject({ text: "Berth 15.", old: boat.text, below: null })
    expect(only(group("forget", [boat], []))).toMatchObject({ gone: true, text: null })
    // The old sentence is enough, and where it was is only there if that is another place.
    const both = group("reword", [boat], [{ ...boat, title: "Berth 15", text: "Berth 15." }])
    expect(only(both)).toMatchObject({ old: boat.text, text: null, below: null })
    const moves = group("reword", [boat], [{ ...boat, title: "15", text: "Berth 15.", place: ["Work"] }])
    expect(only(moves)).toMatchObject({ old: boat.text, below: { text: "Was in" } })
  })

  test("is a new one too, which has no plan of its own", () => {
    const saved = savedPlan({ id: "n1", title: "Berth 14", place: ["Me"] }, "Berth 14 it is.", "codex", 5)
    expect(headOf(saved, "Codex")).toBe("Codex saved a memory")
    expect(only(oneOf(saved)!)).toMatchObject({ title: "Berth 14", text: "Berth 14 it is." })
  })
})

test("only what nobody changed since can be undone", () => {
  const old = { ...moved, outdated: true }
  expect(undoable(plan([old, moved, { ...moved, undone: true }]))).toEqual([moved])
  expect(undoable(plan([moved], 1, 1, { state: "undone" }))).toEqual([])
})

test("what was undone says so, and what was changed since too", () => {
  const groups = [moved, { ...group("forget", [tide], []), undone: true }]
  const lines = (state: Plan["state"]) => rowsOfPlan(plan(groups, 2, 1, { state })).map(({ line }) => line)
  expect(lines("applied")).toEqual(["Now under", "Undone"])
  expect(lines("undone")).toEqual(["Undone", "Undone"])
  // Before the press and after it.
  const [stays, goes] = [{ ...moved, outdated: true }, group("forget", [tide], [])]
  const before = plan([stays, goes])
  const after = plan([stays, { ...goes, undone: true }], 2, 1, { state: "undone" })
  expect(rowsOfPlan(before).map(({ line }) => line)).toEqual(["Changed since, stays", "Removed"])
  expect(rowsOfPlan(after).map(({ line }) => line)).toEqual(["Changed since, stays", "Undone"])
  expect(staysOf(before)).toBe("Some of it was changed since, and that stays.")
  expect(staysOf(after)).toBe("What was changed since stays.")
  expect(staysOf(plan([stays]))).toBe("It was changed since, and that stays.")
  expect(staysOf(plan([goes]))).toBeNull()
})
