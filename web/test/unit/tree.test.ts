import { describe, expect, test } from "vitest"
import { SECTIONS } from "../../src/map/colours"
import { aboutOf, faintTree, isIn, pathTo, topicId, treeOf, type Leaf, type Topic } from "../../src/map/tree"
import { note } from "./make"

const topic = (tree: ReturnType<typeof treeOf>, ...place: string[]) => tree.byId.get(topicId(place)) as Topic
const leaf = (tree: ReturnType<typeof treeOf>, id: string) => tree.byId.get(id) as Leaf

describe("the tree", () => {
  test("topics exist because something is in them, and count all of it", () => {
    const tree = treeOf([note("a", "Projects/Harbour/Tides"), note("b", "Projects/Harbour"), note("c", "Me")])
    expect(tree.root.count).toBe(3)
    expect(topic(tree, "Projects").count).toBe(2)
    expect(topic(tree, "Projects").leaves).toEqual([])
    expect(topic(tree, "Projects", "Harbour").leaves.map(({ id }) => id)).toEqual(["b"])
    expect(tree.topics.map(({ name }) => name)).toEqual(["You", "Me", "Projects", "Harbour", "Tides"])
  })

  test("the same name in other letters is the same topic, called as the first one was", () => {
    const tree = treeOf([note("a", "Projects/Harbour"), note("b", "projects/harbour")])
    expect(topic(tree, "PROJECTS", "Harbour ").count).toBe(2)
    expect(tree.root.topics.map(({ name }) => name)).toEqual(["Projects"])
  })

  test("known sections stand in their order, own ones after them, and what is unsorted last", () => {
    const tree = treeOf(["Unsorted", "Garden", "Projects", "Me"].map((name) => note(name, name)))
    expect(tree.root.topics.map(({ name }) => name)).toEqual(["Me", "Projects", "Garden", "Unsorted"])
  })

  test("an edited memory stays as old as the first one it replaced", () => {
    const old = note("old", "Me", { made: 1 })
    const tree = treeOf([note("b", "Me", { made: 5 }), note("new", "Me", { made: 9, replaces: [old] })])
    expect(topic(tree, "Me").leaves.map(({ id }) => id)).toEqual(["new", "b"])
  })

  test("the way to a memory begins at its section", () => {
    const tree = treeOf([note("a", "Projects/Harbour")])
    expect(pathTo(leaf(tree, "a")).map(({ id }) => id)).toEqual(["/projects", "/projects/harbour", "a"])
    expect(isIn(leaf(tree, "a"), topic(tree, "Projects"))).toBe(true)
    expect(isIn(topic(tree, "Projects"), topic(tree, "Projects", "Harbour"))).toBe(false)
  })

  test("without memories there are the sections, and nothing in them", () => {
    const tree = faintTree()
    expect(tree.root.topics.map(({ name }) => name)).toEqual(SECTIONS)
    expect(tree.root.count).toBe(0)
  })
})

describe("what a memory is also about", () => {
  test("leads to the topic with that name, but never to its own", () => {
    const tree = treeOf([
      note("a", "Projects/Harbour", { about: ["jonas", "Harbour", "Rust"] }),
      note("b", "People/Jonas"),
    ])
    expect(aboutOf(leaf(tree, "a"), tree.topics).map(({ name, topic }) => [name, topic?.id])).toEqual([
      ["Jonas", "/people/jonas"],
      ["Rust", undefined],
    ])
    expect(tree.links).toMatchObject([
      { from: { id: "/people/jonas" }, to: { id: "/projects/harbour" }, shared: 1 },
    ])
  })

  test("means the nearest of several topics with the same name", () => {
    const tree = treeOf([
      note("a", "Projects/Shop/Emails", { about: ["Testing"] }),
      note("b", "Projects/Shop/Testing"),
      ...["c", "d", "e"].map((id) => note(id, "How I work/Testing")),
    ])
    expect(aboutOf(leaf(tree, "a"), tree.topics)[0].topic?.id).toBe("/projects/shop/testing")
  })
})
