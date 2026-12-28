import { describe, expect, test } from "vitest"
import { apart, fit, onMap, onScreen, reveal, together, zoom } from "../../src/sky/camera"

const [width, height] = [1200, 800]
const free = { x: 350, y: 0, w: 850, h: 800 }

describe("camera", () => {
  test("fitting puts everything into the part that nothing covers", () => {
    const camera = fit({ x: -500, y: -400, w: 1000, h: 800 }, free, width, height)
    const [left, top] = onScreen(camera, width, height, -500, -400)
    const [right, bottom] = onScreen(camera, width, height, 500, 400)
    expect(left).toBeGreaterThanOrEqual(350 - 0.01)
    expect(right).toBeLessThanOrEqual(1200.01)
    expect(top).toBeGreaterThanOrEqual(-0.01)
    expect(bottom).toBeLessThanOrEqual(800.01)
  })

  test.each([1.6, 0.8])("a map fills a room that is %d times as high for its width", (tall) => {
    const camera = fit({ x: -500, y: -200, w: 1000, h: 400 }, { ...free, h: 340 * tall }, width, height)
    const [, top] = onScreen(camera, width, height, 0, -200)
    const [, bottom] = onScreen(camera, width, height, 0, 200)
    expect(bottom - top).toBeCloseTo(340 * tall)
  })

  test("a tiny map is not blown up", () => {
    expect(fit({ x: 0, y: 0, w: 10, h: 10 }, free, width, height).scale).toBeLessThan(1.5)
  })

  test("zooming keeps the point under the pointer", () => {
    const camera = { x: 40, y: -30, scale: 0.8, tall: 1.3, apart: 0 }
    const before = onMap(camera, width, height, 900, 200)
    const after = onMap(zoom(camera, 1.7, width, height, 900, 200), width, height, 900, 200)
    expect(after[0]).toBeCloseTo(before[0])
    expect(after[1]).toBeCloseTo(before[1])
  })

  test("what is in view already does not move the map", () => {
    const camera = { x: 0, y: 0, scale: 1, tall: 1, apart: 0 }
    expect(reveal(camera, { x: 0, y: 0, w: 50, h: 50 }, free, width, height)).toEqual(camera)
    const moved = reveal(camera, { x: -500, y: 0, w: 50, h: 50 }, free, width, height)
    expect(onScreen(moved, width, height, -500, 0)[0]).toBeCloseTo(350)
    expect(moved.y).toBe(0)
  })

  test.each([300, 900, 3000])("in the first view a note is 70 px from its star, on a map %d wide", (w) => {
    const camera = fit({ x: 0, y: 0, w, h: w / 2 }, free, width, height)
    const home = { x: 100, y: 100 }
    const pixels = (at: { x: number; y: number }) => {
      const [[ax, ay], [bx, by]] = [home, at].map(({ x, y }) => onScreen(camera, width, height, x, y))
      return Math.hypot(ax - bx, ay - by)
    }
    for (const [x, y] of [
      [101, 100],
      [100, 60],
      [140, 130],
    ]) {
      for (const turn of [0, 1, Math.PI]) {
        expect(pixels(apart(camera, home, { x, y }, turn))).toBeGreaterThanOrEqual(69.9)
      }
    }
    const far = { x: 100 + 400 / camera.scale, y: 100 }
    expect(pixels(apart(camera, home, far))).toBeLessThan(405)
  })

  test("a note that is dragged is under the pointer, but not nearer to its star than all the others", () => {
    const camera = { x: 0, y: 0, scale: 1, tall: 1.4, apart: 70 }
    const [home, pointer] = [
      { x: 10, y: 20 },
      { x: 90, y: -60 },
    ]
    const there = apart(camera, home, together(camera, home, pointer))
    expect(there.x).toBeCloseTo(pointer.x)
    expect(there.y).toBeCloseTo(pointer.y)
    const near = apart(camera, home, together(camera, home, { x: 12, y: 20 }))
    expect(near.x).toBeCloseTo(80)
  })
})
