import { describe, expect, test } from "vitest"
import { next, pick, REACH } from "../../src/map/picking"

const target = (id: string, x: number, y: number, name: { x: number; w: number } | null = null) => ({
  id,
  x,
  y,
  r: 4,
  name: name && { ...name, y: y - 8, h: 16 },
})

describe("what is meant", () => {
  const all = [target("a", 100, 100, { x: 112, w: 80 }), target("b", 130, 122), target("c", 400, 100)]

  test("a dot or its name, and the name wins over a dot nearby", () => {
    expect(pick(all, { x: 97, y: 101 })).toBe("a")
    expect(pick(all, { x: 180, y: 100 })).toBe("a")
    expect(pick(all, { x: 130, y: 111 })).toBe("a")
    expect(pick(all, { x: 131, y: 124 })).toBe("b")
  })

  test("nothing far away, but a finger reaches farther than a mouse", () => {
    expect(pick(all, { x: 418, y: 100 })).toBeNull()
    expect(pick(all, { x: 418, y: 100 }, REACH.coarse)).toBe("c")
  })
})

test("an arrow key goes to the nearest one in its direction", () => {
  const at = { id: "me", x: 0, y: 0 }
  const all = [at, { id: "near", x: 40, y: 50 }, { id: "ahead", x: 90, y: 5 }, { id: "behind", x: -10, y: 0 }]
  expect(next(all, at, "ArrowRight")?.id).toBe("ahead")
  expect(next(all, at, "ArrowDown")?.id).toBe("near")
  expect(next(all, at, "ArrowLeft")?.id).toBe("behind")
  expect(next(all, at, "ArrowUp")).toBeNull()
})
