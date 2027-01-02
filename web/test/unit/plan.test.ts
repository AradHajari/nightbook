import { describe, expect, test } from "vitest"
import type { Group, Seen } from "../../src/api/types"
import { EVEN, layoutOf } from "../../src/map/layout"
import { ALONE, sidesOf } from "../../src/plan/plan"
import { note } from "./make"

const seen = (id: string, place: string, more: Partial<Seen> = {}): Seen => ({
  ...{ id, title: `Title of ${id}`, text: `The sentence of ${id}`, place: place.split("/") },
  ...{ state: "shown", about: [], ...more },
})
const group = (n: number, kind: Group["kind"], more: Partial<Group> = {}): Group => ({
  ...{ n, kind, before: [], after: [], ...ALONE },
  ...more,
})
/** Harbour is called Port from now on. Two memories of it become one, and one goes to Charts. */
const notes = [
  note("a", "Projects/Harbour"),
  note("b", "Projects/Harbour"),
  note("c", "Projects/Harbour"),
  note("d", "Projects/Harbour/Charts"),
  note("e", "Projects/Harbour/Tides"),
  note("f", "Taste"),
]
const rename = group(0, "topic", { from: ["Projects", "Harbour"], to: ["Projects", "Port"], count: 2 })
const merge = group(1, "merge", {
  before: [seen("a", "Projects/Harbour"), seen("b", "Projects/Harbour")],
  after: [{ id: "new", title: "Both", text: "Both of them", place: ["Projects", "Port"], about: [] }],
})
const move = group(2, "move", {
  before: [seen("c", "Projects/Harbour")],
  after: [{ ...seen("c", "Projects/Port/Charts") }],
})
const groups = [rename, merge, move]

describe("the two maps", () => {
  const sides = (chosen: Group[], from = notes, isDone = false) => sidesOf(groups, from, isDone)(chosen)
  const places = (side: ReturnType<typeof sides>[0]) =>
    Object.fromEntries(side.tree.leaves.map(({ note }) => [note.title, note.place.join("/")]))
  /** Where everything stands on each of them, by its name. */
  const standing = ({ tree }: ReturnType<typeof sides>[0]) => {
    const all = layoutOf(tree.ground!.tree, EVEN).places
    return (id: string) => all.get(tree.ground!.seatOf(tree.byId.get(id)!))
  }

  test("show only the topics that it touches, as they are and as they would be", () => {
    const [before, after] = sides(groups)
    expect(places(before)).toMatchObject({ "Title of a": "Projects/Harbour" })
    expect(places(before)).not.toHaveProperty("Title of f")
    expect(places(after)).toEqual({
      Both: "Projects/Port",
      "Title of c": "Projects/Port/Charts",
      "Title of d": "Projects/Port/Charts",
      "Title of e": "Projects/Port/Tides",
    })
    expect([...after.changes!]).toEqual([
      ["/projects/port", false],
      ["new", false],
      ["c", false],
    ])
  })

  test("mark what is there, also one that comes back with the id it had", () => {
    const back = group(3, "add", { after: [seen("z", "Projects/Port")] })
    const all = [...groups, back]
    for (const { tree, changes } of sidesOf(all, notes, false)(all))
      for (const id of changes!.keys()) expect(tree.byId.has(id), id).toBe(true)
  })

  test("stay as they are when one of several is undone", () => {
    const [, after] = sides(groups)
    const now = [...notes.slice(0, 2), ...after.tree.leaves.map(({ note }) => note)]
    const one = now.filter(({ id }) => id !== "new")
    const left = [rename, move]
    const [before, rest] = sidesOf([rename, { ...merge, undone: true }, move], one, true)(left)
    expect(places(before)).toEqual(places(sides(groups)[0]))
    expect(rest.changes!.has("new")).toBe(false)
    for (const id of ["d", "e"]) expect(standing(rest)(id)).toEqual(standing(after)(id))
  })

  test("show what was there then, and not beside it what took its place since", () => {
    const now = [note("x", "Projects/Harbour", { replaces: [{ id: "new", text: "", made: 0 }] })]
    const since = [{ ...merge, outdated: true }]
    for (const { tree } of sidesOf(since, now, true)(since)) expect(tree.byId.has("x")).toBe(false)
  })

  test("show what goes with something else, and that it goes", () => {
    const also = [{ ...seen("f", "Taste", { state: "approved" }), goes: true }]
    const all = [rename, { ...merge, also }]
    const [before, after] = sidesOf(all, notes, false)(all)
    expect(before.changes!.get("f")).toBe(true)
    expect(before.tree.byId.has("f")).toBe(true)
    expect(after.tree.byId.has("f")).toBe(false)
  })

  test("leave everything where it is that does not change", () => {
    for (const chosen of [groups, [rename], []]) {
      const [before, after] = sides(chosen)
      const [was, is] = [standing(before), standing(after)]
      for (const id of ["d", "e"]) expect(is(id)).toEqual(was(id))
      const topic = chosen.length ? "/projects/port" : "/projects/harbour"
      expect(is(topic)).toEqual(was("/projects/harbour"))
      expect(is(`${topic}/charts`)).toEqual(was("/projects/harbour/charts"))
    }
    const [was, is] = sides(groups).map(standing)
    // What becomes of a memory stands where that one was, and what moves goes.
    expect(is("new")).toEqual(was("a"))
    expect(is("c")).not.toEqual(was("c"))
  })

  test("do not put a topic on one that is there already", () => {
    const both = [...notes, note("g", "Projects/Port")]
    const [before] = sides(groups, both)
    const was = standing(before)
    expect(was("/projects/port")).not.toEqual(was("/projects/harbour"))
  })

  test("are the same again when it is done", () => {
    const [, after] = sides(groups)
    const done = after.tree.leaves.map(({ note }) => note)
    const [before, now] = sides(groups, done, true)
    expect(places(before)).toEqual(places(sides(groups)[0]))
    expect(places(now)).toEqual(places(after))
  })
})
