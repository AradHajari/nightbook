import { describe, expect, test } from "vitest"
import { backFrom, withMarks } from "../../src/marks"
import { note } from "./make"

const notes = [
  note("near", "Me", { confirmed: false, conflictsWith: ["far"] }),
  note("far", "Me", { conflictsWith: ["near"] }),
  note("other"),
]

describe("what the person does shows at once", () => {
  test("a forgotten memory goes, and nothing disagrees with it any more", () => {
    const after = withMarks(notes, [{ id: "far", field: "hidden", on: true }])
    expect(after.map(({ id }) => id)).toEqual(["near", "other"])
    expect(after[0].conflictsWith).toEqual([])
    expect(after[1]).toBe(notes[2])
  })

  test("an approved one stays where it is", () => {
    const after = withMarks(notes, [{ id: "near", field: "confirmed", on: true }])
    expect(after[0]).toMatchObject({ id: "near", confirmed: true })
  })
})

test("a choice between two memories is taken back as a whole", () => {
  expect(backFrom([{ id: "near", field: "confirmed", on: true }], ["far", "older"])).toEqual([
    { id: "near", field: "confirmed", on: false },
    { id: "far", field: "hidden", on: false },
    { id: "older", field: "hidden", on: false },
  ])
})
