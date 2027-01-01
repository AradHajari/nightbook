import { describe, expect, test } from "vitest"
import { excerpt, findNotes, matchWords, wordsOf } from "../../src/search/words"
import { note } from "./make"

const matched = (text: string, query: string) =>
  matchWords(text, wordsOf(query))?.map(([from, to]) => text.slice(from, to)) ?? null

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

  test("a word in the title counts most, then one in the names around it, and a whole word more than a part", () => {
    const some = [
      note("said", "Me", { title: "Best at noon", text: "Swims at high tide." }),
      note("part", "Me", { title: "Tidemark is the app" }),
      note("place", "Projects/Tide tables", { title: "Loads them at night" }),
      note("title", "Me", { title: "The tide turns at six" }),
      note("not", "Me", { title: "Uses pnpm" }),
    ]
    expect(findNotes(some, wordsOf("tide")).map(({ note }) => note.id)).toEqual([
      "title",
      "part",
      "place",
      "said",
    ])
  })

  test("each word may be somewhere else: one in the title, one in the topic", () => {
    const some = [
      note("a", "Projects/Harbour", { title: "Colours are calm" }),
      note("b", "Me", { title: "Calm" }),
    ]
    expect(findNotes(some, wordsOf("harbour calm")).map(({ note }) => note.id)).toEqual(["a"])
  })

  test("what is used more comes first among equals, and then what is newer", () => {
    const some = [
      note("old", "Me", { title: "Tea", made: 1 }),
      note("new", "Me", { title: "Tea", made: 2 }),
      note("strong", "Me", { title: "Tea", made: 0, strength: 0.9 }),
    ]
    expect(findNotes(some, ["tea"]).map(({ note }) => note.id)).toEqual(["strong", "new", "old"])
  })

  test("knows where the words are, also in a sentence with the signs of Markdown", () => {
    const text = "- Runs `just release` on **hotfixes**, see [the list](https://example.com)"
    const [found] = findNotes([note("n", "Me", { title: "Hotfix rules", text })], wordsOf("hotfix"))
    const seen = "Runs just release on hotfixes, see [the list](https://example.com)"
    expect(found.title).toEqual([[0, 6]])
    expect(found.text.map(([from, to]) => seen.slice(from, to))).toEqual(["hotfix"])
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
