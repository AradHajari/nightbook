import { describe, expect, test } from "vitest"
import { AT_REST, type Look } from "../../src/map/look"
import { brightness, linkedTo } from "../../src/map/seen"
import { faintTree, topicId, treeOf, type Topic } from "../../src/map/tree"
import { note } from "./make"

const tree = treeOf([
  note("tide", "Projects/Harbour", { about: ["Jonas", "Shop"] }),
  note("berth", "Projects/Harbour", { about: ["Jonas"] }),
  note("mail", "Projects/Shop"),
  note("boat", "People/Jonas"),
  note("tea", "Taste"),
])
const topic = (...place: string[]) => tree.byId.get(topicId(place)) as Topic
const none = { pointed: null, below: new Set<Topic>() }
const seen = (look: Partial<Look>, around: Parameters<typeof brightness>[2] = none) => {
  const how = brightness(tree, { ...AT_REST, ...look }, around)
  return (id: string) => how(tree.byId.get(id)!)
}

describe("what is bright", () => {
  test("all of it, until something is meant", () => {
    const how = seen({})
    expect([...tree.byId.keys()].every((id) => how(id) === 1)).toBe(true)
  })

  test("an open section with the way to it, and nothing else", () => {
    const how = seen({ open: "/projects" })
    expect(["/", "/projects", "/projects/shop", "mail"].map(how)).toEqual([1, 1, 1, 1])
    expect(how("tea")).toBe(0)
  })

  test("beside rows nothing but the topics that are linked", () => {
    const how = seen(
      { open: "/projects/harbour" },
      { pointed: null, below: new Set([topic("People", "Jonas")]) },
    )
    expect(how("/people/jonas")).toBeGreaterThan(0.8)
    expect(how("/taste")).toBe(0)
  })

  test("what a search found, with the names of where it is", () => {
    const how = seen({ lit: new Set(["tide"]) })
    expect(how("tide")).toBe(1)
    expect(how("/projects/harbour")).toBeGreaterThan(0.7)
    expect(how("berth")).toBeLessThan(0.1)
    expect(how("/taste")).toBeLessThan(0.1)
  })

  test("where something can be moved to, and the memory that is on its way", () => {
    const how = seen({ moving: { id: "tide", goals: new Set(["/taste", "/projects/shop"]) } })
    expect(["/", "tide", "/taste", "/projects/shop"].map(how)).toEqual([1, 1, 1, 1])
    expect(how("mail")).toBeLessThan(0.5)
    expect(how("/projects/harbour")).toBeLessThan(0.5)
  })

  test("the memory that is read, and the one that disagrees with it", () => {
    const tree = treeOf([
      note("far", "Shop", { conflictsWith: ["near"] }),
      note("near", "Shop", { conflictsWith: ["far"] }),
      note("other", "Shop"),
    ])
    const how = brightness(tree, { ...AT_REST, open: "/shop", chosen: "far" }, none)
    expect(["far", "near"].map((id) => how(tree.byId.get(id)!))).toEqual([1, 1])
    expect(how(tree.byId.get("other")!)).toBeLessThan(1)
  })

  test("a topic under the pointer and those that share memories with it", () => {
    const how = seen({}, { pointed: topic("Projects", "Harbour"), below: new Set<Topic>() })
    expect(how("/people/jonas")).toBe(1)
    expect(how("/taste")).toBeLessThan(0.5)
  })

  test("the sections are faint as long as nothing is saved", () => {
    const empty = faintTree()
    const how = brightness(empty, AT_REST, none)
    expect(how(empty.root)).toBe(1)
    expect(how(empty.root.topics[0])).toBeLessThan(0.5)
  })
})

test("topics that share the most memories come first", () => {
  expect(
    linkedTo(topic("Projects", "Harbour"), tree.links).map(({ topic, shared }) => [topic.name, shared]),
  ).toEqual([
    ["Jonas", 2],
    ["Shop", 1],
  ])
  // Of a whole section only those outside of it.
  expect(linkedTo(topic("Projects"), tree.links).map(({ topic }) => topic.name)).toEqual(["Jonas"])
})
