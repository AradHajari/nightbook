import { describe, expect, test } from "vitest"
import { boxOf, centred, fit, glide, onMap, onScreen, panned, zoomed } from "../../src/map/camera"

const size = { w: 1200, h: 800 }
const free = { x: 0, y: 60, w: 850, h: 740 }
const edge = { w: 20, h: 20 }

describe("the camera", () => {
  test("shows everything in the part that nothing covers", () => {
    const box = boxOf([
      { x: -500, y: -400 },
      { x: 500, y: 300 },
    ])
    const camera = fit(box, free, size, edge)
    const from = onScreen(camera, size, { x: -500, y: -400 })
    const to = onScreen(camera, size, { x: 500, y: 300 })
    expect(from.x).toBeGreaterThanOrEqual(19.99)
    expect(from.y).toBeGreaterThanOrEqual(79.99)
    expect(to.x).toBeLessThanOrEqual(830.01)
    expect(to.y).toBeLessThanOrEqual(780.01)
  })

  test("does not blow a tiny map up", () => {
    expect(fit(boxOf([{ x: 0, y: 0 }]), free, size, edge).k).toBeLessThan(1.5)
  })

  test("zooming keeps what is under the pointer", () => {
    const camera = { x: 40, y: -30, k: 0.8 }
    const at = { x: 900, y: 200 }
    const [before, after] = [camera, zoomed(camera, 1.7, size, at)].map((one) => onMap(one, size, at))
    expect(after.x).toBeCloseTo(before.x)
    expect(after.y).toBeCloseTo(before.y)
  })

  test("a point comes to the middle of what is free, and dragging takes the map along", () => {
    const camera = centred({ x: 7, y: 9 }, free, size, 1.2)
    expect(onScreen(camera, size, { x: 7, y: 9 })).toEqual({ x: 425, y: 430 })
    expect(onScreen(panned(camera, 30, -10), size, { x: 7, y: 9 }).x).toBeCloseTo(455)
  })

  test("a flight ends exactly where it should", () => {
    const [from, to] = [
      { x: 0, y: 0, k: 0.3 },
      { x: 100, y: 50, k: 1.2 },
    ]
    expect(glide(from, to, 0).k).toBeCloseTo(0.3)
    expect(glide(from, to, 0.5).k).toBeCloseTo(0.6)
    expect(glide(from, to, 1)).toBe(to)
  })
})
