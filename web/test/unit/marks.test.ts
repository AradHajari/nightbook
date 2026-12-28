import { describe, expect, test } from "vitest"
import { backFrom, without, withMarks } from "../../src/marks"
import { note, project } from "./make"

const memory = {
  projects: [project("tide"), project("shop")],
  notes: [
    note("near", "tide", { confirmed: false, conflictsWith: ["far"] }),
    note("far", "tide", { conflictsWith: ["near"] }),
    note("square", "shop"),
    note("anywhere"),
  ],
}
const ids = ({ notes }: typeof memory) => notes.map((one) => one.id)

describe("what the person does shows at once", () => {
  test("a forgotten note goes, and nothing disagrees with it any more", () => {
    const after = withMarks(memory, [{ id: "far", field: "hidden", on: true }])
    expect(ids(after)).toEqual(["near", "square", "anywhere"])
    expect(after.notes[0].conflictsWith).toEqual([])
  })

  test("a forgotten project goes with its notes, and stays in the list of projects to come back", () => {
    const after = withMarks(memory, [{ id: "id of tide", field: "hidden", on: true }])
    expect(ids(after)).toEqual(["square", "anywhere"])
    expect(after.projects.map((one) => one.hidden)).toEqual([true, false])
    expect(withMarks(after, [{ id: "id of tide", field: "hidden", on: false }]).projects[0].hidden).toBe(
      false,
    )
  })

  test("an approved note stays where it is", () => {
    const after = withMarks(memory, [{ id: "near", field: "confirmed", on: true }])
    expect(after.notes[0]).toMatchObject({ id: "near", confirmed: true })
  })

  test("what is erased leaves no trace", () => {
    expect(without(memory, "id of tide")).toMatchObject({ projects: [{ name: "shop" }] })
    expect(ids(without(memory, "id of tide"))).toEqual(["square", "anywhere"])
    expect(without(memory, "far").notes[0].conflictsWith).toEqual([])
  })
})

describe("undo", () => {
  test("a choice between two notes is taken back as a whole", () => {
    expect(backFrom([{ id: "near", field: "confirmed", on: true }], ["far", "older"])).toEqual([
      { id: "near", field: "confirmed", on: false },
      { id: "far", field: "hidden", on: false },
      { id: "older", field: "hidden", on: false },
    ])
  })
})
