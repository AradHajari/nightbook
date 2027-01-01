import { expect, test } from "vitest"
import { rowsOf } from "../../src/list/list"
import { treeOf } from "../../src/map/tree"
import { besides, toCheck } from "../../src/panel/check"
import type { Leaf } from "../../src/map/tree"
import { note } from "./make"

const ids = (rows: ReturnType<typeof rowsOf>) => rows.map(({ node }) => node.id)

test("the list has what is open, topics before memories, and says where each stands", () => {
  const tree = treeOf([
    note("weak", "Projects/Harbour", { strength: 0.1 }),
    note("strong", "Projects/Harbour", { strength: 0.9 }),
    note("deep", "Projects/Harbour/Tides"),
  ])
  expect(ids(rowsOf(tree, new Set()))).toEqual(["/projects"])
  expect(ids(rowsOf(tree, new Set(["/projects/harbour"])))).toEqual(["/projects"])
  const rows = rowsOf(tree, new Set(["/projects", "/projects/harbour"]))
  expect(ids(rows)).toEqual(["/projects", "/projects/harbour", "/projects/harbour/tides", "strong", "weak"])
  expect(rows[4]).toMatchObject({ level: 3, nth: 3, of: 3, isOpen: false })
})

test("those to check come topic by topic, one for all that disagree, and one yes can settle a whole topic", () => {
  const open = { confirmed: false }
  const tree = treeOf([
    note("a", "Projects/Shop", open),
    note("b", "Me", open),
    note("c", "Projects/Shop", open),
    note("sure", "Projects/Shop"),
    note("left", "Projects/Shop", { ...open, conflictsWith: ["right"] }),
    note("right", "Projects/Shop", { conflictsWith: ["left"] }),
    note("by itself", "Me", { confirmed: false, accepted: true }),
  ])
  expect(toCheck(tree).map(({ id }) => id)).toEqual(["b", "a", "c", "left"])
  expect(besides(tree.byId.get("a") as Leaf).map(({ id }) => id)).toEqual(["c"])
})
