import { describe, expect, test } from "vitest"
import { madeUpMemory, memoryOf } from "../../mock/memory"
import type { Note } from "../../src/api/types"
import { EVEN, HIGH, layoutOf, WIDE, type Places, type Point } from "../../src/map/layout"
import { treeOf, type Node, type Topic, type Tree } from "../../src/map/tree"
import { anyMap, many, note, range } from "./make"

/** The made-up memories of the tests in the browser, as far as the map needs them. */
const mara = (count?: number) =>
  (count ? memoryOf(count) : madeUpMemory()).notes.map(({ id, place, made }) =>
    note(id, place?.join("/"), { made }),
  )

const MEMORIES: [string, Note[]][] = [
  ...[1, 12, 60, 137, 300, 1000].map((count): [string, Note[]] => [`${count} memories`, many(count)]),
  ["the made-up memory", mara()],
  ...[30, 137, 400, 1000].map((count): [string, Note[]] => [`a made-up memory of ${count}`, mara(count)]),
]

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

/** Whether two lines cross, and do not only touch. */
function cross(a: Point, b: Point, c: Point, d: Point) {
  const side = (p: Point, q: Point, to: Point) => {
    const by = ((q.x - p.x) * (to.y - p.y) - (q.y - p.y) * (to.x - p.x)) / Math.hypot(q.x - p.x, q.y - p.y)
    return Math.abs(by) < 0.01 ? 0 : Math.sign(by)
  }
  return side(a, b, c) * side(a, b, d) < 0 && side(c, d, a) * side(c, d, b) < 0
}

/** The branches that cross each other. */
function crossings({ topics, leaves }: Tree, places: Places) {
  const all = [...topics, ...leaves].flatMap(({ id, up }) =>
    up ? { id, from: places.get(up.id)!, to: places.get(id)! } : [],
  )
  return all.flatMap((one, i) =>
    all.slice(i + 1).flatMap((other) => {
      return cross(one.from, one.to, other.from, other.to) ? `${one.id} and ${other.id}` : []
    }),
  )
}

/** The topics, sections and memories through whose dots the branch of a topic runs. */
function runsThrough({ topics, leaves }: Tree, places: Places) {
  return topics.flatMap(({ id, up }) => {
    if (!up) return []
    const [from, to] = [places.get(up.id)!, places.get(id)!]
    const far = Math.hypot(to.x - from.x, to.y - from.y)
    return [...topics, ...leaves].flatMap((node) => {
      if (node.id === id || node === up) return []
      const { x, y } = places.get(node.id)!
      const along = ((x - from.x) * (to.x - from.x) + (y - from.y) * (to.y - from.y)) / far
      const aside = Math.abs((x - from.x) * (to.y - from.y) - (y - from.y) * (to.x - from.x)) / far
      return along > 0 && along < far && aside < 5 ? `${id} through ${node.id}` : []
    })
  })
}

describe("the layout", () => {
  test.each(MEMORIES)("%s: no branch crosses another one, or runs through a dot", (_, notes) => {
    const tree = treeOf(notes)
    const places = placesOf(tree)
    expect(crossings(tree, places)).toEqual([])
    for (const wide of [WIDE, EVEN, HIGH]) expect(runsThrough(tree, placesOf(tree, wide))).toEqual([])
  })

  test.each(MEMORIES)("%s: each section has its own sector, at its own side", (_, notes) => {
    const tree = treeOf(notes)
    const { sectors, places } = layoutOf(tree, 1)
    const SIDES: Record<string, number> = { projects: 0, me: 128, "how i work": 180, taste: 232, people: 270 }
    const turnOf = (node: Node) => {
      const { x, y } = places.get(node.id)!
      return Math.atan2(y, x)
    }
    /** Between two directions, never more than half a circle. */
    const apart = (a: number, b: number) => Math.abs(Math.atan2(Math.sin(a - b), Math.cos(a - b)))
    for (const section of tree.root.topics) {
      const { turn, half } = sectors.get(section.id)!
      const side = SIDES[section.name.toLowerCase()]
      if (side !== undefined) expect(apart(turn, (side / 180) * Math.PI)).toBeLessThan(0.6)
      for (const other of sectors.values())
        if (other.turn !== turn) expect(apart(turn, other.turn)).toBeGreaterThan(half + other.half - 1e-6)
      const inside = (topic: Topic): Node[] => [topic, ...topic.leaves, ...topic.topics.flatMap(inside)]
      for (const node of inside(section)) expect(apart(turnOf(node), turn)).toBeLessThan(half)
    }
  })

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
    // Only when the room of a topic is too small for one more, its section has to make some.
    expect(counts.filter((n) => n === 0).length).toBeGreaterThanOrEqual(26)
    expect(counts.filter((n) => n > before.size / 4).length).toBeLessThanOrEqual(3)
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
    expect(Math.abs(wide / high / (WIDE / HIGH) - 1)).toBeLessThan(0.15)
  })

  test("on a large map the sections stand farther from the person", () => {
    const [few, all] = [100, 5000].map((count) => placesOf(treeOf(many(count))))
    expect(far(all, "/", "/projects")).toBeGreaterThan(2 * far(few, "/", "/projects"))
  })

  /** How far the farthest thing is from the person, on a map that is not drawn out to the sides. */
  const reach = (tree: Tree, wide: number) =>
    Math.max(
      ...[...placesOf(tree, wide).values()].map(({ x, y }) =>
        Math.hypot(x / Math.sqrt(wide), y * Math.sqrt(wide)),
      ),
    )

  test("no map is larger than what is on it needs, so all of it can be read", () => {
    const large = range(40).flatMap((seed) => {
      const tree = treeOf(anyMap(seed))
      const needed = 250 + 60 * Math.sqrt(tree.leaves.length + tree.topics.length)
      return [WIDE, EVEN, HIGH].flatMap((wide) => {
        const far = reach(tree, wide)
        return far < 2 * needed ? [] : `map ${seed}: ${Math.round(far)}, needed are ${Math.round(needed)}`
      })
    })
    expect(large).toEqual([])
  }, 60_000)

  test("one memory right in a narrow section does not send its topics far away", () => {
    const topics = range(21).map((i) => note(`t${i}`, `How I work/Topic ${i % 7}`))
    const others = ["Projects", "Work", "Me", "Taste", "People", "Devices & tools"].flatMap((section) =>
      range(10).map((i) => note(`${section} ${i}`, `${section}/Topic ${i % 2}`)),
    )
    const notes = [...topics, ...others]
    const [without, withIt] = [notes, [...notes, note("one", "How I work")]].map((all) =>
      reach(treeOf(all), EVEN),
    )
    expect(withIt).toBeLessThan(2 * without)
  })

  // To look for a smaller map takes time when it is that large: 105 ms on a MacBook Air M3, 125 on a computer of GitHub.
  // A map of 150 memories takes 10.
  test("1,000 memories are laid out in under a fifth of a second", () => {
    const tree = treeOf(many(1000))
    placesOf(tree)
    // What else the computer does can only make one slower, so the best of them says how long it takes.
    const times = range(5).map(() => {
      const start = performance.now()
      placesOf(tree)
      return performance.now() - start
    })
    expect(Math.min(...times)).toBeLessThan(200)
  })
})
