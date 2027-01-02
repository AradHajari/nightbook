import { describe, expect, test } from "vitest"
import {
  boxAt,
  isCut,
  placeNames,
  touch,
  type Dot,
  type Piece,
  type Side,
  type Wish,
} from "../../src/map/labels"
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

  test("rather stay away than on a branch of another one, but for that of a section", () => {
    const a = dot("a", 500, 300)
    /** Level ones, all over the map. */
    const through = (id: string, of?: string): Piece[] =>
      range(70).map((i) => ({ id, of, r: 0, from: { x: 0, y: i * 10 }, to: { x: 1000, y: i * 10 } }))
    expect(place([wish(a)], { branches: through("x") }).size).toBe(0)
    expect(place([wish(a, { must: true })], { branches: through("x") }).size).toBe(1)
    // Its own branch, and those of what is in it, go out from there.
    expect(place([wish(a)], { branches: through("a") }).size).toBe(1)
    expect(place([wish(a)], { branches: through("x", "a") }).size).toBe(1)
    expect(place([wish(a, { clear: true })], { branches: through("x", "a") }).size).toBe(0)
  })

  test("those that found no room choose first the next time", () => {
    // Only the left side of b is free, where a would stand too.
    const [a, b] = [dot("a", 400, 300), dot("b", 590, 300)]
    const covered = [{ x: 596, y: 0, w: 400, h: 700 }]
    const [above, below] = [270, 324].map((y) => ({ x: 440, y, w: 200, h: 6 }))
    const placed = place([wish(a), wish(b)], { dots: [a, b], covered: [...covered, above, below] })
    expect(placed.get("b")!.side).toBe("left")
    expect(placed.get("a")!.side).not.toBe("right")
  })

  test("a branch goes through a name, or beside it", () => {
    const box = { x: 100, y: 100, w: 80, h: 16 }
    const isOn = (ax: number, ay: number, bx: number, by: number) =>
      isCut(box, { from: { x: ax, y: ay }, to: { x: bx, y: by } }, 0)
    expect(isOn(0, 108, 300, 108)).toBe(true)
    expect(isOn(90, 90, 110, 130)).toBe(true)
    expect(isOn(140, 105, 142, 106)).toBe(true)
    expect(isOn(0, 90, 300, 90)).toBe(false)
    expect(isOn(90, 110, 99, 300)).toBe(false)
    expect(isOn(90, 105, 105, 90)).toBe(false)
  })

  test("on a map of changes never lie on a dot, not even on one of their own topic", () => {
    const a = dot("a", 500, 300)
    const own = range(70).map((i) =>
      dot(`${i}`, 300 + (i % 10) * 40, 240 + Math.floor(i / 10) * 20, { of: "a" }),
    )
    expect(place([wish(a)], { dots: own }).size).toBe(1)
    expect(place([wish(a, { alone: true })], { dots: own }).size).toBe(0)
  })

  test("that of a section is always there, over the smallest harm", () => {
    const crowd = range(400).map((i) => dot(`${i}`, 400 + (i % 20) * 10, 200 + Math.floor(i / 20) * 10))
    const a = dot("a", 500, 300, { r: 12 })
    expect(place([wish(a)], { dots: crowd }).size).toBe(0)
    expect(place([wish(a, { must: true })], { dots: crowd }).size).toBe(1)
  })

  test("what has to be seen goes farther away, rather than over what the map is about now or over a topic", () => {
    const a = dot("a", 500, 300)
    const around = (r: number, more: Partial<Dot>) =>
      range(24).map((i) => {
        const turn = (i / 24) * 2 * Math.PI
        return dot(`${i}`, 500 + r * Math.cos(turn), 300 + r * Math.sin(turn), more)
      })
    for (const dots of [around(22, { of: "a", isMeant: true }), around(22, { isHub: true })]) {
      expect(place([wish(a)], { dots }).size).toBe(0)
      const { box } = place([wish(a, { must: true })], { dots }).get("a")!
      for (const { x, y, r } of dots)
        expect(touch(box, { x: x - r, y: y - r, w: 2 * r, h: 2 * r })).toBe(false)
    }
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
