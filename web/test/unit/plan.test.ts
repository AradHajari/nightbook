import { describe, expect, test } from "vitest"
import type { Group, Plan, Seen } from "../../src/api/types"
import { EVEN, layoutOf } from "../../src/map/layout"
import { aboutSaid, inOrder, leaning, needed, nowOf, sumOf } from "../../src/plan/now"
import { lookOf, namesWith, sidesOf } from "../../src/plan/plan"
import { differing, woven } from "../../src/plan/words"
import { note } from "./make"

const seen = (id: string, place: string, more: Partial<Seen> = {}): Seen => ({
  ...{ id, title: `Title of ${id}`, text: `The sentence of ${id}`, place: place.split("/") },
  ...{ state: "shown", about: [], ...more },
})
const group = (n: number, kind: Group["kind"], more: Partial<Group> = {}): Group => ({
  ...{ n, kind, before: [], after: [], also: [], with: [], outdated: false },
  ...more,
})
/** What a plan of these does, without those that the person turned off. */
const now = (groups: Group[], out: number[] = [], more: Partial<Plan & { rest: string[][] }> = {}) =>
  nowOf(
    {
      ...{ id: "p", agent: "claude", at: 0, why: null, state: "waiting", next: null, mark: "m", groups },
      // Of these nothing is read: they would not know what the person turned off.
      counts: {} as Plan["counts"],
      ...more,
    },
    new Set(out),
  )
/** The same in the words of the line below the title. */
const sum = (...asked: Parameters<typeof now>) => sumOf(now(...asked)).map(({ text }) => text)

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

/** Some of one kind, in topics of their own. */
const some = (kind: Group["kind"], count: number, before = 1, after = 1, first = 10) =>
  Array.from({ length: count }, (_, i) =>
    group(first + i, kind, {
      before: Array.from({ length: before }, (_, k) => seen(`${first + i} ${k}`, "Me")),
      after: Array.from({ length: after }, (_, k) => seen(`${first + i} ${k} next`, "Work")),
    }),
  )

describe("what a plan does, in words", () => {
  test("is how many become how many, and what is not zero", () => {
    expect(sum([...some("merge", 1, 3), ...some("forget", 2, 1, 0, 20)])).toEqual([
      "5 memories become 1",
      "3 merged",
      "2 go",
    ])
    expect(sum(some("forget", 1, 1, 0))).toEqual(["1 memory goes"])
    expect(sum(some("add", 2, 0))).toEqual(["2 new memories"])
    expect(sum(some("split", 1, 1, 3))).toEqual(["1 memory becomes 3", "1 split"])
    expect(sum(some("reword", 1))).toEqual(["1 memory reworded"])
    expect(sum(some("move", 1200))).toEqual(["1,200 memories moved"])
    expect(sum([{ ...rename, count: 0 }])).toEqual(["Only names change"])
  })

  test("has the name of what is in it, if the agent said nothing", () => {
    expect(now(groups, [], { why: "Port, not Harbour" }).title).toBe("Port, not Harbour")
    expect(now(groups).title).toBe("Port and 2 more")
    expect(now([merge]).title).toBe("Both")
    expect(now([]).title).toBe("All of this was erased")
    // What cannot be done any more is not what it is about.
    expect(now([rename, { ...merge, outdated: true }]).title).toBe("Port")
  })

  test("do not count what the person leaves out", () => {
    expect(sum(groups)).toEqual(["5 memories become 4", "2 merged", "3 moved"])
    expect(sum([move])).toEqual(["1 memory moved"])
    const named = group(3, "move", { before: [seen("f", "Taste")], after: [seen("g", "Taste")] })
    expect(sum([named])).toEqual(["1 memory renamed"])
    expect(sum(groups, [0, 1, 2])).toEqual(["Nothing changes"])
  })

  test("count what is left out with its topic, and say so beside the topic too", () => {
    // Both are still in the topic that gets its other name.
    expect(sum(groups, [1])).toEqual(["5 memories moved"])
    const { groups: shown, left } = now(groups, [1])
    expect(shown[0].count).toBe(4)
    expect(left).toBe(1)
    // A topic in it that keeps its name goes along too.
    const charts = group(4, "topic", {
      ...{ from: ["Projects", "Harbour", "Charts"], to: ["Projects", "Port", "Maps"], count: 3 },
    })
    expect(now([rename, charts], [4]).groups[0].count).toBe(5)
  })

  test("never count what cannot be done any more, and nobody has left that out", () => {
    const old = { ...merge, outdated: true }
    // One of both is gone, and the other one goes along with its topic.
    const { groups: shown, left, counts } = now([rename, old, move], [], { rest: [["Projects", "Harbour"]] })
    expect(shown[0].count).toBe(3)
    expect(counts).toMatchObject({ before: 4, after: 4, merge: 0, move: 4 })
    expect(left).toBe(0)
  })

  test("count what goes with something else like all that goes, and each memory once", () => {
    const also = [
      { ...seen("x", "Taste", { state: "approved" }), goes: true },
      { ...seen("y", "Taste"), goes: false },
    ]
    expect(sum([{ ...merge, also }])).toEqual(["4 memories become 2", "2 merged", "1 goes"])
    const again = { ...some("forget", 1, 1, 0)[0], also }
    expect(sum([{ ...merge, also }, again])).toEqual(["5 memories become 2", "2 merged", "2 go"])
    expect(sum([{ ...rename, also: [{ ...seen("y", "Taste"), goes: false }] }])).toEqual(["2 memories moved"])
  })

  test("call it by its name when a memory is only about something else too", () => {
    const old = seen("f", "Taste", { about: ["Harbour"] })
    const about = group(3, "move", { before: [old], after: [{ ...old, about: ["Harbour", "Rules"] }] })
    expect(lookOf(about)).toBe("about")
    expect(sum([about])).toEqual(["1 memory with other topics"])
  })
})

describe("what a memory is also about", () => {
  const said = (kind: Group["kind"], before: string[], after: string[], chosen: Group[] = []) => {
    const [old, next] = [seen("f", "Taste", { about: before }), { ...seen("f", "Taste"), about: after }]
    return aboutSaid(group(3, kind, { before: [old], after: [next] }), namesWith(chosen))
  }

  test("is said where it is another one", () => {
    expect(said("move", [], ["Rules"])).toBe("Also about Rules")
    expect(said("move", ["Rules"], [])).toBe("No longer about Rules")
    expect(said("move", ["Rules"], ["Port"])).toBe("Also about Port, no longer about Rules")
    expect(said("move", ["Rules"], ["rules"])).toBeNull()
  })

  test("is not said where only its topic has another name", () => {
    expect(said("move", ["Harbour"], ["Port"], [rename])).toBeNull()
  })

  test("is not lost in a merge of two that are about other things", () => {
    expect(said("merge", ["Rules"], [])).toBeNull()
  })
})

describe("a card has room", () => {
  const said = (text: string) =>
    group(1, "reword", { before: [seen("a", "Me")], after: [{ ...seen("a", "Me"), text }] })
  const fits = (groups: Group[], out: number[] = []) => now(groups, out).isSmall

  test("for a few changes, and for all that is new in them", () => {
    expect(fits(groups)).toBe(true)
    expect(fits(some("move", 4))).toBe(true)
    expect(fits(some("move", 5))).toBe(false)
    expect(fits([said("The wind is in knots.")])).toBe(true)
    expect(fits([said("The wind is in knots. ".repeat(30))])).toBe(false)
  })

  test("only for what would be done now", () => {
    const all = some("move", 5)
    expect(fits(all, [all[0].n])).toBe(true)
    expect(fits([{ ...all[0], outdated: true }, ...all.slice(1)])).toBe(true)
  })

  test("not for many that change with it", () => {
    const also = Array.from({ length: 9 }, (_, i) => ({ ...seen(`${i}`, "Me"), goes: false }))
    expect(fits([{ ...rename, also }])).toBe(false)
  })
})

describe("groups", () => {
  test("go only with what they need, and that takes them along when it is left out", () => {
    expect(needed(groups, 2).sort()).toEqual([0, 2])
    expect(leaning(groups, 0).sort()).toEqual([0, 1, 2])
    expect(leaning(groups, 1)).toEqual([1])
  })

  test("that were changed since cannot be done, nor what needs them", () => {
    expect([...now([rename, { ...merge, outdated: true }, move]).can]).toEqual([0, 2])
    expect([...now([{ ...rename, outdated: true }, merge, move]).can]).toEqual([])
  })

  test("are only done where they were", () => {
    const old = [rename, { ...merge, outdated: true }, move]
    const done = (state: Plan["state"]) => now(old, [], { state }).chosen.map(({ n }) => n)
    expect(done("undone")).toEqual([0, 2])
    expect(done("outdated")).toEqual([])
    expect(done("applied")).toEqual([0, 1, 2])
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
    expect([...after.changes!]).toEqual([
      ["/projects/port", "topic"],
      ["plan 1 0", "merge"],
      ["c", "move"],
    ])
  })

  test("mark what is there, also one that comes back with the id it had", () => {
    const back = group(3, "add", { after: [seen("z", "Projects/Port")] })
    const all = [...groups, back]
    for (const { tree, changes } of sidesOf({ state: "waiting", groups: all }, notes)(all))
      for (const id of changes!.keys()) expect(tree.byId.has(id), id).toBe(true)
  })

  test("show what goes with something else, and that it goes", () => {
    const also = [{ ...seen("f", "Taste", { state: "approved" }), goes: true }]
    const all = [rename, { ...merge, also }]
    const [before, after] = sidesOf({ state: "waiting", groups: all }, notes)(all)
    expect(before.changes!.get("f")).toBe("forget")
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
    differing(old, next).map((pieces) => pieces.flatMap(([text, mark]) => (mark ? [text] : [])))

  test("are marked where they are few", () => {
    const old = "Noor looks at each new screen of Tidemark."
    const next = "Noor looks at each new screen of Seamark."
    expect(marked(old, next)).toEqual([["Tidemark"], ["Seamark"]])
    const [before, after] = differing(old, next)
    expect(before.map(([text]) => text).join("")).toBe(old)
    expect(after.map(([text]) => text).join("")).toBe(next)
  })

  test("stand beside each other where there is room for one sentence only", () => {
    const pieces = woven(
      "Do not deploy the shop or the app on Fridays.",
      "Do deploy the shop or the app on Mondays.",
    )
    expect(pieces).toEqual([
      ["Do ", null],
      ["not", "old"],
      [" deploy the shop or the app on ", null],
      ["Fridays", "old"],
      [" ", null],
      ["Mondays", "new"],
      [".", null],
    ])
    expect(woven("The wind is in metres per second.", "Knots, or as you like.")).toBeNull()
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
