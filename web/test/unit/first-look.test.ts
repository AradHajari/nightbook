import { beforeAll, describe, expect, test, vi } from "vitest"
import { madeUpMemory, memoryOf } from "../../mock/memory"
import { onScreen, centred, wholeOf, type Box } from "../../src/map/camera"
import { inkFor } from "../../src/map/ink"
import { EVEN, HIGH, layoutOf, OPEN, WIDE, type Point } from "../../src/map/layout"
import { touch } from "../../src/map/labels"
import { AT_REST } from "../../src/map/look"
import { newSpot, radiusOf, type Scene, type Spot } from "../../src/map/scene"
import { treeOf, type Topic } from "../../src/map/tree"
import { sidesOf, type Side } from "../../src/plan/plan"
import { anyMap, crowded, note, range } from "./make"

/** How wide the letters of Inter Tight are, in hundredths of their size. */
const LETTERS = Object.entries({
  22: " ijlI",
  35: "frt-",
  38: "1",
  51: "svxyzkaceFJL7",
  58: "bdghnopqu2E5",
  62: "0346889BPRST&KXZ",
  69: "ADHNUVYCG",
  74: "OQ",
  80: "w",
  87: "mM",
  97: "W",
}).flatMap(([width, letters]) => [...letters].map((letter): [string, number] => [letter, Number(width)]))

/** There is no canvas here to measure a name on. */
function paint() {
  const wide = new Map(LETTERS)
  return {
    font: "",
    measureText(text: string) {
      const size = Number(/([\d.]+)px/.exec(this.font)![1])
      return { width: ([...text].reduce((sum, one) => sum + (wide.get(one) ?? 60), 0) * size) / 100 }
    },
  }
}

let nameAll: (typeof import("../../src/map/names"))["nameAll"]
beforeAll(async () => {
  vi.stubGlobal("document", { createElement: () => ({ getContext: paint }) })
  ;({ nameAll } = await import("../../src/map/names"))
  return () => vi.unstubAllGlobals()
})

const mara = (memory = madeUpMemory()) =>
  memory.notes.map(({ id, place, made }) => note(id, place?.join("/"), { made }))

/** A whole map in a window, as it comes up: that of the made-up person, or another one. */
function firstLook(w: number, h: number, notes = mara()) {
  const tree = treeOf(notes)
  const { places } = layoutOf(tree, wideOf(w, h))
  const bar = { x: 14, y: 14, h: 38 }
  return look(w, h, { tree, changes: null }, places, [
    { ...bar, w: 300 },
    { ...bar, x: w - 228, w: 214 },
  ])
}

const wideOf = (w: number, h: number) => (w < h * 0.65 ? HIGH : w < h * 1.1 ? EVEN : WIDE)

/** The map of a plan as it comes up, before or after. */
function lookAtPlan(w: number, h: number, { tree, changes }: Side, topic?: Topic) {
  const ground = tree.ground!
  const { places } = layoutOf(ground.tree, wideOf(w, h), undefined, OPEN)
  for (const node of [...tree.topics, ...tree.leaves]) places.set(node.id, places.get(ground.seatOf(node))!)
  return look(w, h, { tree, changes }, places, [{ x: w / 2 - 97, y: 14, w: 194, h: 40 }], topic)
}

/** `topic`: somebody went so near that it fills the map. */
function look(
  w: number,
  h: number,
  { tree, changes }: Side,
  places: Map<string, Point>,
  bars: Box[],
  topic?: Topic,
) {
  const size = { w, h }
  const free = { x: 0, y: 66, w, h: h - 66 }
  const byId = new Map<string, Spot>()
  for (const node of [...tree.topics, ...tree.leaves])
    byId.set(
      node.id,
      newSpot(node, node.up ? byId.get(node.up.id)! : null, [90, 90, 90], places.get(node.id)!),
    )
  const at = topic && places.get(topic.id)
  const camera = at ? centred(at, free, size, 2) : wholeOf([...places.values()], free, size)
  const scene: Scene = {
    ...{
      tree,
      spots: [...byId.values()],
      byId,
      look: { ...AT_REST, changes },
      open: null,
      rows: null,
      grown: 1,
      stem: 0,
    },
    ...{ linked: [], ink: inkFor("dark", "#08080e"), size, camera, aimed: camera, named: 1.4, pointed: null },
    ...{ rests: false, isByKeys: false, isStill: false },
    covered: [...bars, { x: 14, y: h - 150, w: 34, h: 136 }],
  }
  nameAll(scene, true)
  return { scene, on: (id: string) => onScreen(camera, size, places.get(id)!) }
}

/** Whether the branch to `id` goes through a name. */
function isUnder({ name }: Spot, { id, up }: Spot, on: (id: string) => { x: number; y: number }) {
  const [from, to] = [on(up!.id), on(id)]
  const steps = Math.ceil(Math.hypot(to.x - from.x, to.y - from.y))
  return Array.from({ length: steps + 1 }, (_, i) => i / steps).some((part) => {
    const [x, y] = [from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part]
    return x > name!.x && x < name!.x + name!.w && y > name!.y && y < name!.y + name!.h
  })
}

const SIZES = [
  [1440, 900],
  [1280, 800],
  [1470, 801],
  [1100, 700],
]

describe("the whole map at first sight", () => {
  test.each(SIZES)(
    "%d × %d: every section and topic has its name, and none lies on a branch of another",
    (w, h) => {
      const { scene, on } = firstLook(w, h)
      const topics = scene.spots.filter(({ node }) => node.kind === "topic" && node.up)
      expect(topics.filter(({ name }) => !name).map(({ id }) => id)).toEqual([])

      const crossed = topics.flatMap((spot) =>
        scene.spots.flatMap((other) => {
          // Its own branch leads to the name, and those of what is in it begin there.
          if (!other.up || other === spot || other.up === spot) return []
          return isUnder(spot, other, on) ? [`${spot.id} on the branch to ${other.id}`] : []
        }),
      )
      expect(crossed).toEqual([])
    },
  )

  test("on a phone hardly any section has its name on the branch of another one", () => {
    const { scene, on } = firstLook(390, 844)
    const sections = scene.spots.filter(({ node }) => node.kind === "topic" && node.depth === 1)
    const crossed = sections.flatMap((spot) =>
      sections.filter((other) => other !== spot && isUnder(spot, other, on)).map(({ id }) => [spot.id, id]),
    )
    expect(crossed.length).toBeLessThan(2)
  })

  test("where not all have room, those with the most in them have their names", () => {
    const { scene } = firstLook(1100, 700, mara(memoryOf(1000)))
    const topics = scene.spots.filter(({ node }) => node.kind === "topic" && node.up)
    const large = topics.filter(({ node }) => (node as Topic).topics.length)
    expect(topics.some(({ name }) => !name)).toBe(true)
    expect(large.length).toBeGreaterThan(12)
    expect(large.filter(({ name }) => !name).map(({ id }) => id)).toEqual([])
  })

  test("however odd a map is, its sections have their names, and no name lies on another one", () => {
    const [nameless, onEachOther]: [string[], string[]] = [[], []]
    for (const seed of range(40))
      for (const [w, h] of [
        [1440, 900],
        [820, 834],
        [390, 844],
      ]) {
        const { spots } = firstLook(w, h, anyMap(seed)).scene
        const named = spots.filter(({ name }) => name)
        for (const { id, node, name } of spots)
          if (node.kind === "topic" && node.depth === 1 && !name) nameless.push(`${id} on ${seed} at ${w}`)
        named.forEach((one, i) => {
          const others = named.slice(i + 1).filter((other) => touch(one.name!, other.name!))
          onEachOther.push(...others.map(({ id }) => `${one.id} and ${id} on ${seed} at ${w}`))
        })
      }
    expect(onEachOther).toEqual([])
    expect(nameless).toEqual([])
  }, 60_000)

  test.each(SIZES)("%d × %d: the margin is the same on all sides that the map reaches", (w, h) => {
    const { scene, on } = firstLook(w, h)
    const all = scene.spots.map(({ id }) => on(id))
    const [xs, ys] = [all.map(({ x }) => x), all.map(({ y }) => y)]
    const [left, right] = [Math.min(...xs), w - Math.max(...xs)]
    const [top, bottom] = [Math.min(...ys) - 66, h - Math.max(...ys)]
    expect(left).toBeCloseTo(right)
    expect(top).toBeCloseTo(bottom)
    expect(Math.min(left, top)).toBeGreaterThan(50)
  })
})

describe("the crowded map of a plan from near", () => {
  // The last one is a phone. There a few find no room, until somebody goes nearer still.
  test.each([
    [820, 900, 0],
    [594, 720, 0],
    [360, 434, 0.08],
  ])("%d × %d: what changes in a topic has its name", (w, h, most) => {
    const [all, nameless]: [string[], string[]] = [[], []]
    for (const seed of range(8)) {
      const { notes, groups } = crowded(seed)
      for (const side of sidesOf(groups, notes, false)(groups))
        for (const topic of side.tree.topics) {
          const changed = side.tree.leaves.filter(({ id, up }) => up === topic && side.changes!.has(id))
          if (!changed.length) continue
          const { scene, on } = lookAtPlan(w, h, side, topic)
          for (const { id } of changed) {
            const { x, y } = on(id)
            if (x < 30 || y < 80 || x > w - 30 || y > h - 30) continue
            all.push(id)
            if (!scene.byId.get(id)!.name) nameless.push(`${id} in ${seed}`)
          }
        }
    }
    expect(nameless.length, String(nameless)).toBeLessThanOrEqual(most * all.length)
  })
})

describe("the crowded map of a plan at first sight", () => {
  // As wide as it is beside the list, in windows of 1440 × 900 and 1100 × 720.
  test.each([
    [820, 900],
    [594, 720],
  ])("%d × %d: every topic has its name, and no name lies on what changes", (w, h) => {
    const [nameless, under, hidden]: [string[], string[], string[]] = [[], [], []]
    for (const seed of range(40)) {
      const { notes, groups } = crowded(seed)
      sidesOf(
        groups,
        notes,
        false,
      )(groups).forEach((side, i) => {
        const at = `in ${seed}, ${i ? "after" : "before"}`
        const { scene, on } = lookAtPlan(w, h, side)
        const named = scene.spots.filter(({ name }) => name)
        for (const { id, node, name } of scene.spots) {
          const isTopic = node.kind === "topic"
          if (isTopic && node.up && !name) nameless.push(`${id} ${at}`)
          if (!side.changes!.has(id) && !isTopic) continue
          const [{ x, y }, r] = [on(id), radiusOf(node, scene.aimed.k)]
          const isOn = ({ x: left, y: top, w, h }: Box) =>
            Math.hypot(Math.max(left - x, 0, x - left - w), Math.max(top - y, 0, y - top - h)) < r
          for (const other of named)
            if (other.id !== id && isOn(other.name!))
              (isTopic ? hidden : under).push(`${id} under ${other.id} ${at}`)
        }
      })
    }
    expect(nameless).toEqual([])
    expect(under).toEqual([])
    // The dot of another topic is under a name only where there is no other place for it: hardly ever, on 80 maps.
    expect(hidden.length).toBeLessThan(3)
  })
})
