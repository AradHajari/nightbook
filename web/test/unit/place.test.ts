import { describe, expect, test } from "vitest"
import { asWritten, heightOf, mayGoTo, placesFor, readPlace } from "../../src/panel/place"
import { topicId, treeOf, type Topic } from "../../src/map/tree"
import { note } from "./make"

const tree = treeOf([
  note("a", "Projects/Harbour/Tides"),
  note("b", "Projects/Shop"),
  note("c", "People/Jonas"),
  note("d", "Unsorted"),
])
const at = (...place: string[]) => tree.byId.get(topicId(place)) as Topic
const ids = (text: string, here = ["Projects", "Shop"], room = 3, topic: Topic | null = null) =>
  placesFor(text, tree, { here, room, topic }).map(({ text, isNew }) => (isNew ? `new: ${text}` : text))

describe("where something can go", () => {
  test("a place is read with either sign between the names, and never deeper than three", () => {
    expect(readPlace("Projects / Harbour")).toEqual(["Projects", "Harbour"])
    expect(readPlace("Projects › Harbour / Tides/Deep")).toEqual(["Projects", "Harbour", "Tides"])
    expect(readPlace("Projects › Wind > 10")).toEqual(["Projects", "Wind > 10"])
    expect(readPlace(" / ")).toEqual([])
  })

  test("names that exist are written as they are", () => {
    expect(asWritten(["projects", "HARBOUR", "New"], tree)).toEqual(["Projects", "Harbour", "New"])
    expect(asWritten(["taste"], tree)).toEqual(["Taste"])
    expect(asWritten(["garden"], tree)).toEqual(["garden"])
  })

  test("everything but where it is, and what is unsorted", () => {
    const all = ids("")
    expect(all).toContain("Projects › Harbour")
    expect(all).not.toContain("Projects › Shop")
    expect(all.join()).not.toContain("Unsorted")
  })

  test("a few letters find a topic, by its own name first", () => {
    expect(ids("harb").slice(0, 2)).toEqual(["Projects › Harbour", "Projects › Harbour › Tides"])
    expect(ids("jon")[0]).toBe("People › Jonas")
  })

  test("a new name is offered beside it, and as a section of its own", () => {
    expect(ids("Garden")).toEqual(["new: Projects › Garden", "new: Garden"])
    expect(ids("people/Elin")).toEqual(["new: People › Elin"])
    expect(ids("Projects/Harbour")).toEqual(["Projects › Harbour", "Projects › Harbour › Tides"])
  })

  test("what every answer brings is always offered, and its name alone means it", () => {
    for (const text of ["", "must", "Must know", "me / must know"])
      expect(ids(text)[0], text).toBe("Me › Must know")
    for (const text of ["must KNOW", "me / must know"]) expect(ids(text)).toEqual(["Me › Must know"])
    expect(asWritten(["must know"], tree)).toEqual(["Me", "Must know"])
    expect(ids("must know", ["Me", "Must know"])).toEqual([])
  })

  test("a topic with topics in it does not go too deep", () => {
    expect(heightOf(at("Projects", "Harbour"))).toBe(2)
    expect(ids("", ["Projects"], 1).every((name) => !name.includes("›"))).toBe(true)
    expect(ids("People/Elin", ["Projects"], 1)).toEqual([])
  })

  test("its own name is no place for it, and neither is one that is too deep", () => {
    const shop = at("Projects", "Shop")
    for (const text of ["Shop", "shop", "Garden/Shop"]) expect(ids(text, ["Projects"], 2, shop)).toEqual([])
    expect(ids("Garden", ["Projects"], 2, shop)).toEqual(["new: Projects › Garden", "new: Garden"])
    expect(ids("Garden/Trees/Old", ["Projects"], 2, shop)).toEqual([])
    expect(ids("Garden/Trees/Old")).toEqual(["new: Garden › Trees › Old"])
    expect(ids("Garden/Trees/Old/Oaks")).toEqual([])
  })

  test("a topic does not go into itself, whether it is chosen or written", () => {
    const shop = at("Projects", "Shop")
    expect(ids("Projects/Shop", ["Projects"], 2, shop)).toEqual([])
    const going = { here: ["Projects"], room: 2, topic: shop }
    const may = (...place: string[]) => mayGoTo(place, going)
    expect([may("Projects", "Shop"), may("Projects", "Shop", "Tills"), may("Unsorted")]).toEqual([
      false,
      false,
      false,
    ])
    expect([may("Projects", "Harbour"), may("Taste"), may("Projects", "Shopping")]).toEqual([
      true,
      true,
      true,
    ])
  })
})
