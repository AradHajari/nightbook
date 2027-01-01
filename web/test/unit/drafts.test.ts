import { describe, expect, test } from "vitest"
import { treeOf } from "../../src/map/tree"
import { changeOf, draftOf, onNewer } from "../../src/panel/drafts"
import { note } from "./make"

const began = note("a", "Taste/Wind > 10", { title: "Likes wind", about: ["Sailing"] })
// Somebody else put it elsewhere and gave it another title while the person wrote.
const now = { ...began, title: "Loves wind", place: ["Me", "Weather"], about: ["Kites"], changed: "2" }
const tree = treeOf([now, note("b", "Projects/Harbour")])
const draft = draftOf(began)

describe("an edit", () => {
  test("has only what the person changed, compared with what they saw when they began", () => {
    expect(changeOf(draft, began, tree)).toEqual({})
    expect(changeOf({ ...draft, title: " Likes strong wind " }, began, tree)).toEqual({
      title: "Likes strong wind",
    })
    expect(changeOf({ ...draft, text: "Another one", about: [] }, began, tree)).toEqual({
      text: "Another one",
      about: [],
    })
  })

  test("leaves a place whole that nobody touched, whatever signs are in its names", () => {
    const odd = note("c", "Taste", { place: ["Taste", "Wind / water"] })
    expect(changeOf({ ...draftOf(odd), title: "New" }, odd, tree)).toEqual({ title: "New" })
    expect(changeOf({ ...draft, place: "projects / harbour" }, began, tree)).toEqual({
      place: ["Projects", "Harbour"],
    })
    expect(changeOf({ ...draft, place: "taste / Wind > 10" }, began, treeOf([began]))).toEqual({})
  })

  test("goes on from the newer one, with what was typed, if somebody else was faster", () => {
    const next = onNewer({ ...draft, title: "Likes strong wind" }, began, now)
    expect(next).toMatchObject({ title: "Likes strong wind", place: "Me › Weather", about: ["Kites"] })
    expect(next).toMatchObject({ from: now, isNewer: true })
    expect(changeOf(next, now, tree)).toEqual({ title: "Likes strong wind" })
  })
})
