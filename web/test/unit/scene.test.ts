import { describe, expect, test } from "vitest"
import type { Note } from "../../src/api/types"
import { newSpot, spotsBefore, type Spot } from "../../src/map/scene"
import { treeOf } from "../../src/map/tree"
import { note } from "./make"

/** The dots of these memories, each at a place of its own. */
function spotsOf(notes: Note[]) {
  const { topics, leaves } = treeOf(notes)
  const spots = new Map<string, Spot>()
  for (const node of [...topics, ...leaves])
    spots.set(
      node.id,
      newSpot(node, spots.get(node.up?.id ?? "") ?? null, [0, 0, 0], { x: spots.size, y: 0 }),
    )
  return spots
}
const over = ({ id, text, made }: Note) => [{ id, text, made }]

describe("a memory that replaces another one", () => {
  const [old, other] = [note("old", "Taste/Cooking"), note("other", "Taste/Cooking")]
  const next = note("next", "Taste/Cooking", { replaces: over(old) })

  test("takes over its dot, and gives it back", () => {
    const before = spotsOf([old, other])
    const now = spotsBefore(before, treeOf([other, next]))
    expect(now.get("next")).toBe(before.get("old"))
    expect(now.get("other")).toBe(before.get("other"))
    const after = spotsOf([other, next])
    expect(spotsBefore(after, treeOf([old, other])).get("old")).toBe(after.get("next"))
  })

  test("grows anew in another topic, and beside one that is still there", () => {
    const before = spotsOf([old, other])
    const elsewhere = { ...next, place: ["Me"] }
    expect(spotsBefore(before, treeOf([other, elsewhere])).has("next")).toBe(false)
    expect(spotsBefore(before, treeOf([old, other, next])).has("next")).toBe(false)
  })

  test("is the only one that does", () => {
    const before = spotsOf([old, other])
    const now = spotsBefore(before, treeOf([other, next, { ...next, id: "twin" }]))
    expect([now.has("next"), now.has("twin")].filter(Boolean)).toHaveLength(1)
  })
})
