import { describe, expect, test } from "vitest"
import { branchesOf, leafOf } from "../../src/branch/branch-of"
import { taper } from "../../src/branch/taper"
import { note } from "./make"

describe("a branch", () => {
  const outline = taper({ x: 7, y: 9 }, { x: 21, y: 80 }, 3, 1)
  const points = outline
    .slice(1, -1)
    .split("L")
    .map((point) => point.split(" ").map(Number))
  const middle = (one: number[], other: number[]) => one.map((n, i) => (n + other[i]) / 2)

  test("begins and ends in the middle of its dots, and gets thinner", () => {
    const half = points.length / 2
    expect(middle(points[0], points.at(-1)!)).toEqual([7, 9])
    expect(middle(points[half - 1], points[half])).toEqual([21, 80])
    const wide = (i: number) => {
      const [[x, y], [u, v]] = [points[i], points.at(-1 - i)!]
      return Math.hypot(x - u, y - v)
    }
    expect([wide(0), wide(half - 1)]).toEqual([expect.closeTo(3), expect.closeTo(1)])
  })

  test("has a shape also where both dots are one", () => {
    expect(taper({ x: 5, y: 5 }, { x: 5, y: 5 }, 3, 1)).not.toContain("NaN")
  })
})

describe("the branches of some memories", () => {
  const leaves = (...notes: Parameters<typeof note>[]) => notes.map((one) => leafOf(note(...one)))

  test("are one for each topic, in the order of the best memory of each", () => {
    const branches = branchesOf(
      leaves(["a", "Projects/Harbour"], ["b", "People/Jonas"], ["c", "projects/harbour "]),
    )
    expect(branches.map(({ place, leaves }) => [place.at(-1), ...leaves.map(({ id }) => id)])).toEqual([
      ["Harbour", "a", "c"],
      ["Jonas", "b"],
    ])
  })

  test("have up to four neighbours of the same topic", () => {
    const near = ["b", "c", "d", "e", "f"].map((id) => note(id, "Projects/Harbour"))
    const [{ near: shown }] = branchesOf(leaves(["a", "Projects/Harbour"]), [note("x", "Projects"), ...near])
    expect(shown.map(({ id }) => id)).toEqual(["b", "c", "d", "e"])
  })
})

describe("a memory at the tip", () => {
  test("says its sentence only when that says more than the title", () => {
    expect(leafOf(note("a", "Me", { title: "Lives in Bergen", text: "lives in Bergen." })).text).toBeNull()
    expect(leafOf(note("a")).text).toBe("The sentence of a")
  })

  test("begins with its sentence where the title is only the start of it", () => {
    const old = note("a", "Unsorted", { title: "Prefers short…", text: "Prefers short answers." })
    expect(leafOf(old)).toMatchObject({ isStart: true, text: "Prefers short answers." })
    expect(leafOf(note("a")).isStart).toBe(false)
  })

  test("shows no marks of Markdown", () => {
    const marked = note("a", "Me", { title: "**Bold** words", text: "- Skip `just release`" })
    expect(leafOf(marked)).toMatchObject({ title: "Bold words", text: "Skip just release" })
  })

  test("waits until somebody or the time said yes", () => {
    const waits = (more: object) => leafOf(note("a", "Me", { confirmed: false, ...more })).waits
    expect([waits({}), waits({ accepted: true }), waits({ confirmed: true })]).toEqual([true, false, false])
  })
})
