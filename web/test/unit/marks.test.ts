import { describe, expect, test } from "vitest"
import { asBefore, backFrom, withMarks } from "../../src/marks"
import type { Mark } from "../../src/api/types"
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

test("what was forgotten is there again as it was, and the others as they are", () => {
  const marks = backFrom({ changed: [{ id: "near", field: "hidden", on: true }], hid: ["far"] })
  const other = { ...notes[2], title: "Another title" }
  expect(asBefore([other], notes, marks)).toEqual([other, notes[0], notes[1]])
})

test("a choice between two memories is taken back as a whole", () => {
  const changed: Mark[] = [{ id: "near", field: "confirmed", on: true }]
  const back: Mark[] = [
    { id: "near", field: "confirmed", on: false },
    { id: "far", field: "hidden", on: false },
    { id: "older", field: "hidden", on: false },
  ]
  expect(backFrom({ changed, hid: ["far", "older"] })).toEqual(back)
  // Once is enough for one that is in both.
  const far: Mark = { id: "far", field: "hidden", on: true }
  expect(backFrom({ changed: [...changed, far], hid: ["far", "older"] })).toEqual(back)
})
