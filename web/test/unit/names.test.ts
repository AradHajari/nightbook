import { describe, expect, test } from "vitest"
import { boxAt, placeNames, touch, type Dot, type Piece, type Side, type Wish } from "../../src/map/labels"
import { range } from "./make"

const size = { w: 1000, h: 700 }
const dot = (id: string, x: number, y: number, more: Partial<Dot> = {}): Dot => ({ id, x, y, r: 4, ...more })
const wish = (dot: Dot, more: Partial<Wish> = {}): Wish => ({ dot, size: { w: 120, h: 16 }, ...more })

const place = (wishes: Wish[], { dots = [], branches = [], covered = [], last = {} }: Partial<Around> = {}) =>
  placeNames(wishes, { size, dots, branches, covered }, (id) => last[id])
type Around = {
  dots: Dot[]
  branches: Piece[]
  covered: { x: number; y: number; w: number; h: number }[]
  last: Record<string, Side>
}

describe("names", () => {
  test("never touch each other, an edge, or a dot that is not theirs", () => {
    const dots = range(160).map((i) =>
      dot(`${i}`, (i * 211) % 1000, (i * 137) % 700, { r: 2 + (i % 5), of: i % 3 ? "0" : undefined }),
    )
    const placed = place(
      dots.map((one, i) => wish(one, { size: { w: 60 + (i % 7) * 20, h: 16 } })),
      { dots },
    )
    expect(placed.size).toBeGreaterThan(15)
    const all = [...placed]
    all.forEach(([id, { box }], i) => {
      expect(box.x).toBeGreaterThanOrEqual(0)
      expect(box.x + box.w).toBeLessThanOrEqual(size.w)
      expect(box.y).toBeGreaterThanOrEqual(0)
      expect(box.y + box.h).toBeLessThanOrEqual(size.h)
      for (const [, other] of all.slice(i + 1)) expect(touch(box, other.box)).toBe(false)
      for (const other of dots) {
        if (other.id === id || other.of === id) continue
        expect(
          touch(box, { x: other.x - other.r, y: other.y - other.r, w: 2 * other.r, h: 2 * other.r }),
        ).toBe(false)
      }
    })
  })

  test("those that matter most choose first", () => {
    const [a, b] = [dot("a", 500, 300), dot("b", 770, 300)]
    const [first, second] = [
      [a, b],
      [b, a],
    ].map((all) =>
      place(
        all.map((one) => wish(one, { size: { w: 140, h: 16 }, side: one === a ? "right" : "left" })),
        { dots: [a, b] },
      ),
    )
    expect([...first.keys()]).toEqual(["a"])
    expect([...second.keys()]).toEqual(["b"])
  })

  test("stay on their side, until another one is much better", () => {
    const a = dot("a", 500, 300)
    expect(place([wish(a)], { last: { a: "below" } }).get("a")!.side).toBe("below")
    const under = range(6).map((i) => dot(`d${i}`, 460 + i * 16, 312))
    expect(place([wish(a)], { dots: under, last: { a: "below" } }).get("a")!.side).not.toBe("below")
  })

  test("do not lie on what covers the map", () => {
    const covered = [{ x: 505, y: 280, w: 200, h: 40 }]
    expect(place([wish(dot("a", 500, 300))], { covered }).get("a")!.side).toBe("left")
  })

  test("that of a memory rather stays away than on a branch, that of a topic does not", () => {
    const branches = range(80).flatMap((i) => [
      dot("x", 300 + i * 5, 294, { r: 0 }),
      dot("x", 300 + i * 5, 312, { r: 0 }),
      dot("x", 300 + i * 5, 280, { r: 0 }),
    ])
    const a = dot("a", 500, 300)
    expect(place([wish(a, { clear: true })], { branches }).size).toBe(0)
    expect(place([wish(a)], { branches }).size).toBe(1)
  })

  test("that of a section is always there, over the smallest harm", () => {
    const crowd = range(400).map((i) => dot(`${i}`, 400 + (i % 20) * 10, 200 + Math.floor(i / 20) * 10))
    const a = dot("a", 500, 300, { r: 12 })
    expect(place([wish(a)], { dots: crowd }).size).toBe(0)
    expect(place([wish(a, { must: true })], { dots: crowd }).size).toBe(1)
  })

  test("stand beside their dot, whatever its size", () => {
    for (const r of [2, 40]) {
      const a = dot("a", 500, 300, { r })
      expect(boxAt("right", a, { w: 100, h: 20 }).x).toBeGreaterThan(500 + r)
      const { x, w } = boxAt("left", a, { w: 100, h: 20 })
      expect(x + w).toBeLessThan(500 - r)
    }
  })
})
