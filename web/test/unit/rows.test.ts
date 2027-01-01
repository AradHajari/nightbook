import { describe, expect, test } from "vitest"
import { isFolded, placeRows, rowsOf } from "../../src/map/rows"
import { topicId, treeOf, type Node, type Topic } from "../../src/map/tree"
import { note, range } from "./make"

/** Names of a hundred pixels, or of so many. */
const measure =
  (width = 100) =>
  (_: Node, room: number) => ({
    lines: width <= room ? ["One"] : ["One", "Two"],
    width: Math.min(width, room),
  })
const free = { w: 1000, h: 800 }
const tree = treeOf([
  ...range(20).map((i) => note(`n${i}`, "Projects/Harbour", { strength: i / 20 })),
  note("deep", "Projects/Harbour/Tides"),
  note("jonas", "People/Jonas"),
])
const topic = (...place: string[]) => tree.byId.get(topicId(place)) as Topic
const harbour = topic("Projects", "Harbour")

describe("an open topic", () => {
  test("has its topics first and then the memories that matter most, on both sides", () => {
    const { rows, isBoth } = rowsOf(harbour, [], free, measure())
    expect(isBoth).toBe(true)
    expect([...rows].filter(([, { side }]) => side === 1).map(([id]) => id)[0]).toBe(
      topicId(["Projects", "Harbour", "Tides"]),
    )
    expect([...rows].filter(([, { side }]) => side === -1).map(([id]) => id)[0]).toBe("n19")
    expect(rows.size).toBe(21)
  })

  test("keeps its rows as they were when a memory counts more than before", () => {
    const rank = new Map(harbour.leaves.map(({ id, note }) => [id, note.strength]))
    const order = (ranks?: Map<string, number>) =>
      [...rowsOf(harbour, [], free, measure(), ranks && (({ id }) => ranks.get(id)!)).rows.keys()].join()
    expect(order(rank)).toBe(order())
    expect(order(new Map([...rank, ["n3", 2]]))).not.toBe(order())
  })

  test("no two rows on one side touch, also when names have two lines", () => {
    const { rows } = rowsOf(harbour, [], free, measure(900))
    for (const side of [1, -1]) {
      const own = [...rows.values()].filter((row) => row.side === side)
      own.slice(1).forEach((row, i) => {
        expect(row.y - own[i].y).toBeGreaterThanOrEqual(9 * (row.lines.length + own[i].lines.length) + 8)
      })
    }
  })

  test("stands in one column where there is no room for two", () => {
    const { rows, isBoth, box } = rowsOf(harbour, [topic("People", "Jonas")], { w: 360, h: 700 }, measure())
    expect(isBoth).toBe(false)
    expect([...rows.values()].every(({ side }) => side === 1)).toBe(true)
    expect(box.w).toBeLessThanOrEqual(360)
  })

  test("has the way back above it and linked topics below it, and all of that is in its box", () => {
    const shown = rowsOf(harbour, [topic("People", "Jonas")], free, measure())
    expect([...shown.above.keys()]).toEqual(["/projects", "/"])
    expect([...shown.below.keys()]).toEqual(["/people/jonas"])
    const { x, y, w, h } = shown.box
    for (const point of [...shown.rows.values(), ...shown.above.values(), ...shown.below.values()]) {
      expect(point.x).toBeGreaterThanOrEqual(x)
      expect(point.x).toBeLessThanOrEqual(x + w)
      expect(point.y).toBeGreaterThanOrEqual(y)
      expect(point.y).toBeLessThanOrEqual(y + h)
    }
  })

  test("folds what is in its topics into their rows", () => {
    const shown = rowsOf(harbour, [], free, measure())
    const home = new Map([...tree.byId.keys()].map((id) => [id, { x: 0, y: 0 }]))
    const places = placeRows(shown, harbour, { x: 300, y: 50 }, home)
    expect(places.get("deep")).toEqual(places.get(topicId(["Projects", "Harbour", "Tides"])))
    expect(isFolded(tree.byId.get("deep")!, harbour)).toBe(true)
    expect(isFolded(tree.byId.get("n1")!, harbour)).toBe(false)
    expect(places.get("jonas")).toEqual({ x: 0, y: 0 })
  })

  test("a section opens the same way, with its topics in rows", () => {
    const { rows, above } = rowsOf(topic("Projects"), [], free, measure())
    expect([...rows.keys()]).toEqual(["/projects/harbour"])
    expect([...above.keys()]).toEqual(["/"])
  })

  test("its branches bend beside its own name, and not under it", () => {
    const { rows, stem } = rowsOf(harbour, [], free, measure())
    expect(stem).toBeGreaterThan(50)
    for (const { x } of rows.values()) expect(Math.abs(x)).toBeGreaterThan(stem)
  })
})
