import { describe, expect, test } from "vitest"
import { HIGH, layoutOf, WIDE, type Places } from "../../src/map/layout"
import { treeOf, type Tree } from "../../src/map/tree"
import { many, note } from "./make"

const placesOf = (tree: Tree, wide = WIDE) => layoutOf(tree, wide).places

const far = (places: Places, a: string, b: string) => {
  const [p, q] = [places.get(a)!, places.get(b)!]
  return Math.hypot(p.x - q.x, p.y - q.y)
}

/** Those of the old ones that stand somewhere else now, measured from the person. */
const moved = (before: Places, after: Places) =>
  [...before].filter(([id, { x, y }]) => Math.hypot(after.get(id)!.x - x, after.get(id)!.y - y) > 1)

/** The shortest way between any two dots. */
function closest(tree: Tree, places: Places) {
  const all = [...places.values()].sort((a, b) => a.x - b.x)
  let least = Infinity
  all.forEach((one, i) => {
    for (let j = i + 1; j < all.length && all[j].x - one.x < least; j++) {
      least = Math.min(least, Math.hypot(all[j].x - one.x, all[j].y - one.y))
    }
  })
  expect(all).toHaveLength(tree.topics.length + tree.leaves.length)
  return least
}

describe("the layout", () => {
  test.each([1, 12, 137, 1000, 3000])("%d memories: no dot lies on another one", (count) => {
    const tree = treeOf(many(count))
    expect(closest(tree, placesOf(tree))).toBeGreaterThan(9)
  })

  test("is the same every time, in whatever order the memories come", () => {
    const notes = many(200)
    expect(placesOf(treeOf(notes))).toEqual(placesOf(treeOf([...notes].reverse())))
  })

  test("one more memory in a topic hardly ever moves anything else", () => {
    const notes = many(300)
    const before = placesOf(treeOf(notes))
    const counts = notes.slice(0, 40).map(({ place }, i) => {
      const after = placesOf(treeOf([...notes, note(`more ${i}`, place.join("/"))]))
      return moved(before, after).length
    })
    // Only when the room of a topic is too small for one more, the map has to make some, mostly just around it.
    expect(counts.filter((n) => n === 0).length).toBeGreaterThanOrEqual(28)
    expect(counts.filter((n) => n > before.size / 5).length).toBeLessThanOrEqual(4)
  })

  test("a new topic takes a free place, and leaves the others where they are", () => {
    const notes = many(300)
    const before = placesOf(treeOf(notes))
    const after = placesOf(treeOf([...notes, note("new", "Projects/Something new")]))
    const elsewhere = moved(before, after).map(([id]) => id)
    expect(elsewhere.filter((id) => id.startsWith("/projects/"))).toEqual([])
  })

  test("on a map that somebody looks at, only the section moves that got something new", () => {
    const notes = many(120)
    const tasteOf = new Set(notes.filter(({ place }) => place[0] === "Taste").map(({ id }) => id))
    let now = layoutOf(treeOf(notes))
    for (let i = 0; i < 40; i++) {
      const before = now
      const id = `more ${i}`
      notes.push(note(id, `Taste/New ${i % 8}`))
      tasteOf.add(id)
      now = layoutOf(treeOf(notes), WIDE, before)
      const others = moved(before.places, now.places).filter(
        ([id]) => !id.startsWith("/taste") && !tasteOf.has(id),
      )
      expect(others).toEqual([])
    }
  })

  test("the known sections stand at their sides", () => {
    const places = placesOf(treeOf(many(100)))
    expect(places.get("/projects")!.x).toBeGreaterThan(100)
    expect(places.get("/how i work")!.x).toBeLessThan(-100)
    expect(places.get("/people")!.y).toBeLessThan(0)
  })

  test("a high window has a high map", () => {
    const tree = treeOf(many(200))
    const size = (places: Places) => {
      const all = [...places.values()]
      const long = (list: number[]) => Math.max(...list) - Math.min(...list)
      return long(all.map(({ x }) => x)) / long(all.map(({ y }) => y))
    }
    const [wide, high] = [WIDE, HIGH].map((shape) => size(placesOf(tree, shape)))
    expect(wide / high).toBeCloseTo(WIDE / HIGH)
  })

  test("on a large map the sections stand farther from the person", () => {
    const [few, all] = [100, 5000].map((count) => placesOf(treeOf(many(count))))
    expect(far(all, "/", "/projects")).toBeGreaterThan(2 * far(few, "/", "/projects"))
  })

  test("1,000 memories are laid out in under 100 ms", () => {
    const tree = treeOf(many(1000))
    placesOf(tree)
    const times = [0, 1, 2].map(() => {
      const start = performance.now()
      placesOf(tree)
      return performance.now() - start
    })
    expect(Math.min(...times)).toBeLessThan(100)
  })
})
