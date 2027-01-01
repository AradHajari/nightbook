import { describe, expect, test } from "vitest"
import type { Group, Plan, Seen } from "../../src/api/types"
import { EVEN, layoutOf } from "../../src/map/layout"
import { countsWith, inOrder, leaning, needed, possible, sidesOf, sumOf, titleOf } from "../../src/plan/plan"
import { differing } from "../../src/plan/words"
import { note } from "./make"

const seen = (id: string, place: string, more: Partial<Seen> = {}): Seen => ({
  ...{ id, title: `Title of ${id}`, text: `The sentence of ${id}`, place: place.split("/") },
  ...{ state: "shown", about: [], ...more },
})
const group = (n: number, kind: Group["kind"], more: Partial<Group> = {}): Group => ({
  ...{ n, kind, before: [], after: [], with: [], outdated: false },
  ...more,
})
const NONE = {
  before: 0,
  after: 0,
  merged: 0,
  reworded: 0,
  moved: 0,
  renamed: 0,
  split: 0,
  forgotten: 0,
  added: 0,
}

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
  after: [{ title: "Both", text: "Both of them", place: ["Projects", "Port"], about: [] }],
  with: [0],
})
const move = group(2, "move", {
  before: [seen("c", "Projects/Harbour")],
  after: [{ ...seen("c", "Projects/Port/Charts") }],
  with: [0],
})
const groups = [rename, merge, move]
const counts = { ...NONE, before: 5, after: 4, merged: 2, moved: 3 }

describe("what a plan does, in words", () => {
  test("is how many become how many, and what is not zero", () => {
    const words = (more: Partial<Plan["counts"]>) => sumOf({ ...NONE, ...more }).map(({ text }) => text)
    expect(words({ before: 12, after: 7, merged: 3, forgotten: 2 })).toEqual([
      "12 memories become 7",
      "3 merged",
      "2 go",
    ])
    expect(words({ before: 1, after: 0, forgotten: 1 })).toEqual(["1 memory goes"])
    expect(words({ before: 0, after: 2, added: 2 })).toEqual(["2 new memories"])
    expect(words({ before: 1, after: 3, split: 1 })).toEqual(["1 memory becomes 3", "1 split"])
    expect(words({ before: 1, after: 1, reworded: 1 })).toEqual(["1 memory reworded"])
    expect(words({ before: 1200, after: 1200, moved: 1200 })).toEqual(["1,200 memories moved"])
    expect(words({ before: 20, after: 20 })).toEqual(["Only names change"])
  })

  test("has the name of what is in it, if the agent said nothing", () => {
    expect(titleOf({ why: "Port, not Harbour", groups })).toBe("Port, not Harbour")
    expect(titleOf({ why: null, groups })).toBe("Port and 2 more")
    expect(titleOf({ why: null, groups: [merge] })).toBe("Both")
    expect(titleOf({ why: null, groups: [] })).toBe("All of this was erased")
  })

  test("do not count what the person leaves out", () => {
    expect(countsWith(groups, groups)).toEqual(counts)
    expect(countsWith(groups, [move])).toEqual({ ...NONE, before: 1, after: 1, moved: 1 })
    const named = group(3, "move", { before: [seen("f", "Taste")], after: [seen("g", "Taste")] })
    expect(countsWith([named], [named])).toEqual({ ...NONE, before: 1, after: 1, renamed: 1 })
    // Both are still in the topic that gets its other name.
    expect(countsWith(groups, [rename, move])).toEqual({ ...NONE, before: 5, after: 5, moved: 5 })
  })
})

describe("groups", () => {
  test("go only with what they need, and that takes them along when it is left out", () => {
    expect(needed(groups, 2).sort()).toEqual([0, 2])
    expect(leaning(groups, 0).sort()).toEqual([0, 1, 2])
    expect(leaning(groups, 1)).toEqual([1])
  })

  test("that were changed since cannot be done, nor what needs them", () => {
    expect([...possible([rename, { ...merge, outdated: true }, move])]).toEqual([0, 2])
    expect([...possible([{ ...rename, outdated: true }, merge, move])]).toEqual([])
  })

  test("stand with new names first, then what the person approved, then what is lost or said anew", () => {
    const add = group(3, "add", { after: [seen("x", "Me")] })
    const forget = group(4, "forget", { before: [seen("y", "Me")] })
    const approved = group(5, "merge", { before: [seen("z", "Me", { state: "approved" })] })
    const { first, moves } = inOrder([add, move, merge, forget, approved, rename])
    expect(first.map(({ n }) => n)).toEqual([0, 5, 4, 1, 3])
    expect(moves).toEqual([move])
  })
})

describe("the two maps", () => {
  const sides = (chosen: Group[], from = notes, state: Plan["state"] = "waiting") =>
    sidesOf({ state, groups }, from)(chosen)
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
    expect([...after.changes]).toEqual([
      ["/projects/port", "topic"],
      ["plan 1 0", "merge"],
      ["c", "move"],
    ])
  })

  test("mark what is there, also one that comes back with the id it had", () => {
    const back = group(3, "add", { after: [seen("z", "Projects/Port")] })
    const all = [...groups, back]
    for (const { tree, changes } of sidesOf({ state: "waiting", groups: all }, notes)(all))
      for (const id of changes.keys()) expect(tree.byId.has(id), id).toBe(true)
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
    expect(is("plan 1 0")).toEqual(was("a"))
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
    const done = after.tree.leaves.map(({ note }) => ({
      ...note,
      id: note.title === "Both" ? "new" : note.id,
    }))
    const [before, now] = sides(groups, done, "applied")
    expect(places(before)).toEqual(places(sides(groups)[0]))
    expect(places(now)).toEqual(places(after))
  })
})

describe("words that changed", () => {
  const marked = (old: string, next: string) =>
    differing(old, next).map((pieces) => pieces.flatMap(([text, isOther]) => (isOther ? [text] : [])))

  test("are marked where they are few", () => {
    const old = "Noor looks at each new screen of Tidemark."
    const next = "Noor looks at each new screen of Seamark."
    expect(marked(old, next)).toEqual([["Tidemark"], ["Seamark"]])
    const [before, after] = differing(old, next)
    expect(before.map(([text]) => text).join("")).toBe(old)
    expect(after.map(([text]) => text).join("")).toBe(next)
  })

  test("are not where most of the sentence is another one", () => {
    expect(
      marked(
        "The wind is in metres per second. Knots are a setting.",
        "The wind is in knots, or as you like.",
      ),
    ).toEqual([[], []])
    expect(marked("", "Something")).toEqual([[], []])
  })

  test("are found between words without spaces too", () => {
    expect(
      marked("港の地図は青い。いつも大きい。", "港の地図は赤い。いつも大きい。").flat().length,
    ).toBeGreaterThan(0)
  })
})
