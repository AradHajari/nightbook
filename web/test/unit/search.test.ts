import { describe, expect, test } from "vitest"
import type { Hit } from "../../src/api/types"
import { excerpt, findNotes, findProjects, marksInNote, matchWords, wordsOf } from "../../src/search/words"
import { note, project } from "./make"

const matched = (text: string, query: string) =>
  matchWords(text, wordsOf(query))?.map(([from, to]) => text.slice(from, to)) ?? null

const hit = (more: Partial<Hit>): Hit => ({
  kind: "message",
  id: "1",
  text: "",
  marks: [],
  session: null,
  note: null,
  who: "person",
  at: 0,
  project: null,
  ...more,
})

describe("search", () => {
  test("finds the beginnings of words, in any order", () => {
    expect(matched("Offline charts cover 25 kilometres", "char off")).toEqual(["Off", "char"])
    expect(matched("Offline charts", "line")).toBeNull()
    expect(matched("Offline charts", "offline boats")).toBeNull()
  })

  test("finds letters with accents by plain ones, and marks the right place", () => {
    expect(matched("The ferry to Hållö leaves", "hallo")).toEqual(["Hållö"])
    expect(matched("🌙 Größe in Zentimetern", "gro")).toEqual(["Grö"])
  })

  test("finds Chinese and Japanese inside a sentence, also one character", () => {
    expect(matched("我每天用咖啡店的网络工作", "咖啡")).toEqual(["咖啡"])
    expect(matched("我每天用咖啡店的网络工作", "店")).toEqual(["店"])
    expect(matched("毎朝ガラスを拭く", "ガラス")).toEqual(["ガラス"])
    expect(matched("毎朝ガラスを拭く", "カラス")).toBeNull()
    expect(matched("Uses pnpm在每个项目", "每个 pnpm")).toEqual(["pnpm", "每个"])
  })

  test("finds Arabic with and without vowel signs, and Korean while it is written", () => {
    expect(matched("يُفَضِّلُ القَهْوَةَ في الصباح", "القهوة")).toEqual(["القَهْوَةَ"])
    expect(matched("يفضل القهوة في الصباح", "القَهْوَة")).toEqual(["القهوة"])
    expect(matched("كتـــاب جديد", "كتاب")).toEqual(["كتـــاب"])
    expect(matched("커피를 좋아한다", "커")).toEqual(["커"])
    expect(matched("커피를 좋아한다", "좋아하")).toEqual(["좋아한"])
  })

  test("the notes that have the whole word come first, and then the newest", () => {
    const notes = [
      note("part", null, { text: "Tidemark is the app", made: 3 }),
      note("old", null, { text: "The tide turns at six", made: 1 }),
      note("new", null, { text: "High tide at noon", made: 2 }),
      note("hidden", null, { text: "tide", made: 4, hidden: true }),
    ]
    const found = findNotes(notes, wordsOf("tide"))
    expect(found.map(({ note }) => note.id)).toEqual(["new", "old", "part"])
  })

  test("finds projects by the name on the screen, not by where they are kept", () => {
    const projects = [
      project("github.com/mara/tidemark"),
      project("github.com/mara/old", 1, { hidden: true }),
    ]
    const title = (name: string) => name.split("/").at(-1)!
    expect(findProjects(projects, title, wordsOf("tide"))).toHaveLength(1)
    expect(findProjects(projects, title, wordsOf("github"))).toHaveLength(0)
    expect(findProjects(projects, title, wordsOf("old"))).toHaveLength(0)
    expect(findProjects(projects, title, wordsOf(" "))).toHaveLength(0)
  })

  test("knows where the words are in the whole note", () => {
    const text = "Uses pnpm in every project, never npm"
    const whole = note("n", null, { text })
    const found = hit({ kind: "note", note: whole, text: `…${text.slice(10)}`, marks: [[25, 28]] })
    expect(marksInNote(whole, found).map(([from, to]) => text.slice(from, to))).toEqual(["npm"])
    expect(marksInNote(whole, { ...found, text: "an older text" })).toEqual([])
  })

  test("knows it too when the note is written in Markdown, which the program leaves out", () => {
    const text = "- Runs `just release` on **hotfixes**, see [the list](https://example.com)"
    const whole = note("n", null, { text })
    const seen = "Runs just release on hotfixes, see [the list](https://example.com)"
    const marksOf = (text: string, word: string) => {
      const from = text.indexOf(word)
      return marksInNote(whole, hit({ kind: "note", note: whole, text, marks: [[from, from + word.length]] }))
    }
    const shown = "Runs just release on hotfixes, see"
    expect(marksOf(shown, "release").map(([from, to]) => seen.slice(from, to))).toEqual(["release"])
    expect(marksOf(shown, "hotfixes").map(([from, to]) => seen.slice(from, to))).toEqual(["hotfixes"])
    const [typed] = findNotes([whole], wordsOf("hotfix"))
    expect(typed.marks.map(([from, to]) => seen.slice(from, to))).toEqual(["hotfix"])
  })

  test("a long text begins shortly before the words", () => {
    const text = `${"The kettle whistles while the harbour wakes. ".repeat(5)}The anchor watch rings.`
    const shown = excerpt(text, matchWords(text, ["anchor"])!)
    expect(shown.text).toMatch(/^…[a-zT][^…]{0,40}anchor watch rings\.$/)
    expect(shown.marks.map(([from, to]) => shown.text.slice(from, to))).toEqual(["anchor"])
    expect(excerpt(text, [[4, 10]]).text).toBe(text)
  })

  test("a piece of a message begins with a whole word", () => {
    const shown = excerpt("…ething about the tide curve", [[18, 22]])
    expect(shown.text).toBe("…about the tide curve")
    expect(shown.marks.map(([from, to]) => shown.text.slice(from, to))).toEqual(["tide"])
    expect(excerpt("…The tide curve", []).text).toBe("…The tide curve")
    expect(excerpt("…ide curve", [[1, 4]]).text).toBe("…ide curve")
  })

  test("a message that begins with a small letter loses nothing", () => {
    const text = "use pnpm for the tide curve"
    expect(excerpt(text, [[17, 21]])).toEqual({ text, marks: [[17, 21]] })
  })
})
