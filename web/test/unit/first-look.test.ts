import { beforeAll, describe, expect, test, vi } from "vitest"
import { madeUpMemory } from "../../mock/memory"
import { onScreen, wholeOf } from "../../src/map/camera"
import { inkFor } from "../../src/map/ink"
import { layoutOf } from "../../src/map/layout"
import { AT_REST } from "../../src/map/look"
import { newSpot, type Scene, type Spot } from "../../src/map/scene"
import { treeOf } from "../../src/map/tree"
import { note } from "./make"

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

/** The whole map of the made-up person in a window, as it comes up. */
function firstLook(w: number, h: number) {
  const notes = madeUpMemory().notes.map(({ id, place, made }) => note(id, place?.join("/"), { made }))
  const tree = treeOf(notes)
  const { places } = layoutOf(tree)
  const size = { w, h }
  const bar = { x: 14, y: 14, h: 38 }
  const free = { x: 0, y: 66, w, h: h - 66 }
  const byId = new Map<string, Spot>()
  for (const node of [...tree.topics, ...tree.leaves])
    byId.set(
      node.id,
      newSpot(node, node.up ? byId.get(node.up.id)! : null, [90, 90, 90], places.get(node.id)!),
    )
  const camera = wholeOf([...places.values()], free, size)
  const scene: Scene = {
    ...{ tree, spots: [...byId.values()], byId, look: AT_REST, open: null, rows: null, grown: 1, stem: 0 },
    ...{ linked: [], ink: inkFor("dark", "#08080e"), size, camera, aimed: camera, named: 2, pointed: null },
    ...{ rests: false, isByKeys: false, isStill: false },
    covered: [
      { ...bar, w: 300 },
      { ...bar, x: w - 228, w: 214 },
      { x: 14, y: h - 150, w: 34, h: 136 },
    ],
  }
  nameAll(scene, true)
  return { scene, on: (id: string) => onScreen(camera, size, places.get(id)!) }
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

      const crossed = topics.flatMap(({ id, name }) =>
        scene.spots.flatMap((other) => {
          // Its own branch leads to the name, and those of its memories begin there.
          if (!other.up || other.id === id || (other.node.kind === "leaf" && other.up.id === id)) return []
          const [from, to] = [on(other.up.id), on(other.id)]
          const steps = Math.ceil(Math.hypot(to.x - from.x, to.y - from.y))
          const isOn = Array.from({ length: steps + 1 }, (_, i) => i / steps).some((part) => {
            const [x, y] = [from.x + (to.x - from.x) * part, from.y + (to.y - from.y) * part]
            return x > name!.x && x < name!.x + name!.w && y > name!.y && y < name!.y + name!.h
          })
          return isOn ? [`${id} on the branch to ${other.id}`] : []
        }),
      )
      expect(crossed).toEqual([])
    },
  )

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
