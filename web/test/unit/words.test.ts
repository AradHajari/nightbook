import { describe, expect, test } from "vitest"
import { blocks } from "../../src/details/prose"
import { toReview } from "../../src/list/review"
import { readRoute, writeRoute, type Route } from "../../src/route"
import {
  ago,
  alike,
  count,
  day,
  holds,
  join,
  short,
  silence,
  silences,
  size,
  titleOf,
  titles,
  unmarked,
  nameOf,
  within,
} from "../../src/words"
import { note } from "./make"

const now = new Date(2026, 11, 27, 9).getTime()
const HOUR = 3_600_000

describe("words", () => {
  test("days are said as people say them", () => {
    expect(day(now - HOUR, now)).toBe("today")
    expect(day(now - 10 * HOUR, now)).toBe("yesterday")
    expect(day(new Date(2026, 2, 3).getTime(), now)).toBe("3 March")
    expect(day(new Date(2025, 2, 3).getTime(), now)).toBe("3 March 2025")
    expect(ago(now - 5 * 60_000, now)).toBe("5 minutes ago")
    expect(ago(now, now)).toBe("just now")
  })

  test("a computer is only spoken of when it has been silent for days", () => {
    expect(silence(now - 47 * HOUR, now)).toBeNull()
    expect(silence(now - 72 * HOUR, now)).toBe("Not heard from since 24 December")
    const [pro, air, mini] = ["Pro", "Air", "Mini"].map((name) => ({ name, you: name === "Pro", seen: now }))
    const silent = (one: typeof pro) => ({ ...one, seen: now - 72 * HOUR })
    expect(silences([silent(pro), air, mini], now)).toBeNull()
    expect(silences([pro, silent(air), mini], now)).toBe("Nothing from Air since 24 Dec")
    expect(silences([pro, silent(air), silent(mini)], now)).toBe("Nothing from 2 of them for days")
  })

  test("numbers and lists", () => {
    expect(count(1, "note")).toBe("1 note")
    expect(count(1204, "note")).toBe("1,204 notes")
    expect(join(["Claude Code", "Codex", "Pi"])).toBe("Claude Code, Codex and Pi")
    expect(short("The app opens on the last harbour, not on a map", 24)).toBe("The app opens on the…")
  })

  test("no bytes are none, some are at least one kilobyte, and no words are a title too", () => {
    expect(titleOf({ title: "" })).toBe("A conversation without words")
    expect(titleOf({ title: "# Run `just release`" })).toBe("Run just release")
    expect([0, 1, 1500, 325_044_860].map(size)).toEqual(["0 KB", "1 KB", "2 KB", "325 MB"])
  })

  test("a note is one sentence without the signs of Markdown", () => {
    expect(unmarked("Runs `just release` before **tagging** a build.")).toBe(
      "Runs just release before tagging a build.",
    )
    expect(unmarked("- Skip `just release` on **hotfixes**\n- Tell Jonas.\n* Then go")).toBe(
      "Skip just release on hotfixes; Tell Jonas. Then go",
    )
    expect(unmarked("Uses snake_case * and 3 * 4 - 2")).toBe("Uses snake_case * and 3 * 4 - 2")
  })

  // The same as in src/api.rs.
  test.each([
    ["## A **heading**: `x`", "A heading: x"],
    ["- **Use `pnpm i` here**, not npm", "Use pnpm i here, not npm"],
    ["这是**重点**内容", "这是重点内容"],
    ["Retries take 2**10 seconds.", "Retries take 2**10 seconds."],
    ["`2**10` and `a**b`", "2**10 and a**b"],
    ["All of src/**/*.rs and **/*.ts", "All of src/**/*.rs and **/*.ts"],
    ["f(**options) and **not closed", "f(**options) and **not closed"],
    ["#1 is a ` b", "#1 is a ` b"],
    ["#include <stdio.h>", "#include <stdio.h>"],
    ["**", ""],
  ])("only signs around words are taken out: %s", (text, bare) => expect(unmarked(text)).toBe(bare))

  test("a heading below the first line has no signs either", () => {
    expect(unmarked("## Release\nFirst this.\n### Then\nThat, in C#.")).toBe(
      "Release\nFirst this.\nThen\nThat, in C#.",
    )
  })

  test("what is in a project is said without empty parts", () => {
    expect(holds(2, 1)).toBe("2 notes, 1 conversation")
    expect(holds(0, 3)).toBe("3 conversations")
    expect(holds(1, 0)).toBe("1 note")
    expect(holds(0, 0)).toBe("Nothing in it")
  })

  test("two projects with the same short name say whose they are", () => {
    const title = titles([{ name: "github.com/a/site" }, { name: "github.com/b/site" }, { name: "scratch" }])
    expect(title("github.com/a/site")).toBe("a/site")
    expect(title("scratch")).toBe("scratch")
  })
})

test("names that begin alike know from where on they differ", () => {
  const rest = (...names: string[]) => alike(names).map((shared, i) => names[i].slice(shared))
  expect(rest("Charts cover the coast", "Pnpm everywhere", "Charts cover 25 km")).toEqual([
    "the coast",
    "Pnpm everywhere",
    "25 km",
  ])
  // Not in the middle of a word, but anywhere in Chinese.
  expect(rest("Version 3 ships", "Versions are tagged")).toEqual(["Version 3 ships", "Versions are tagged"])
  expect(rest("离线海图覆盖港口", "离线海图覆盖海岸")).toEqual(["港口", "海岸"])
  // One that is the beginning of another has nothing else to show.
  expect(rest("Uses pnpm", "Uses pnpm 10")).toEqual(["Uses pnpm", " 10"])
  expect(rest("The same", "The same")).toEqual(["The same", "The same"])
})

test("an address leads back to the same place", () => {
  const routes: Route[] = [
    { page: "home" },
    { page: "settings", at: null },
    { page: "settings", at: "computers" },
    { page: "project", id: "github.com/a/b" },
    { page: "note", id: "n1" },
    { page: "session", id: "s1", message: null },
    { page: "session", id: "s1", message: "m1" },
  ]
  for (const route of routes) expect(readRoute(writeRoute(route))).toEqual(route)
  expect(readRoute("#/nowhere/1")).toEqual({ page: "home" })
  expect(readRoute("#/note/%E0%A4%A")).toEqual({ page: "note", id: "%E0%A4%A" })
})

test("a message is cut into text, lists and code", () => {
  expect(blocks("One\ntwo\n\n- a\n- b\n\n```ts\nlet x\n\nx++\n```\nEnd")).toEqual([
    { kind: "text", lines: ["One", "two"] },
    { kind: "list", lines: ["- a", "- b"] },
    { kind: "code", lines: ["let x", "", "x++"] },
    { kind: "text", lines: ["End"] },
  ])
})

test("notes that disagree are reviewed together, and only once", () => {
  const notes = [
    note("a", null, { conflictsWith: ["b"] }),
    note("b", null, { conflictsWith: ["a"], confirmed: false }),
    note("c", null, { confirmed: false }),
    note("d"),
  ]
  const { pairs, single } = toReview(notes)
  expect(pairs.map((pair) => pair.map((one) => one.id))).toEqual([["b", "a"]])
  expect(single.map((one) => one.id)).toEqual(["c"])
})

test.each([
  ["Uses pnpm in every project.", "Pnpm in every project"],
  ["For the map, charts are drawn with WebGL.", "Charts are drawn with WebGL"],
  ["Prefers the “calm” theme (dark) at night.", "Calm theme at night"],
  ["Is ok", "Is ok"],
  ["Uses https://example.test/a for the map.", "https://example.test/a for the map"],
  ["Has src/map.ts open often.", "src/map.ts open often"],
  ["使用无线网络下载。", "使用无线网络下载"],
])("the note %j is called %j", (sentence, name) => {
  expect(nameOf(sentence)).toBe(name)
})

test("when something comes", () => {
  const minutes = (n: number) => within(n * 60_000, 0)
  expect([-1, 0.5, 5, 59, 61, 125].map(minutes)).toEqual([
    "in a moment",
    "in a moment",
    "in 5 minutes",
    "in 59 minutes",
    "in 1 hour",
    "in 2 hours",
  ])
})
