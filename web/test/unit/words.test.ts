import { describe, expect, test } from "vitest"
import { readRoute, writeRoute, type Route } from "../../src/route"
import {
  ago,
  count,
  day,
  isOwnTitle,
  join,
  onDay,
  short,
  silence,
  size,
  titleOf,
  titles,
  unmarked,
  wayOf,
  within,
} from "../../src/words"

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
    expect(onDay(now - HOUR, now)).toBe("today")
    expect(onDay(new Date(2026, 2, 3).getTime(), now)).toBe("on 3 March")
  })

  test("a computer is only spoken of when it has been silent for days", () => {
    expect(silence(now - 47 * HOUR, now)).toBeNull()
    expect(silence(now - 72 * HOUR, now)).toBe("Not heard from since 24 December")
  })

  test("numbers and lists", () => {
    expect(count(1, "note")).toBe("1 note")
    expect(count(1204, "memory", "memories")).toBe("1,204 memories")
    expect(wayOf(["Projects", "Harbour"])).toBe("Projects › Harbour")
    expect(join(["Claude Code", "Codex", "Pi"])).toBe("Claude Code, Codex and Pi")
    expect(short("The app opens on the last harbour, not on a map", 24)).toBe("The app opens on the…")
  })

  test("no bytes are none, some are at least one kilobyte, and no words are a title too", () => {
    expect(titleOf({ title: "" })).toBe("A chat without words")
    expect(titleOf({ title: "# Run `just release`" })).toBe("Run just release")
    expect([0, 1, 1500, 325_044_860].map(size)).toEqual(["0 KB", "1 KB", "2 KB", "325 MB"])
  })

  test("a sentence that is its own title is not said twice, with its full stop or without", () => {
    const title = "Offline charts cover 10 kilometres"
    for (const [name, text] of [
      [title, title],
      [title, `${title}.`],
      [`${title}.`, title],
      [`${title}.`, `${title}.`],
    ])
      expect(isOwnTitle({ title: name, text })).toBe(true)
    expect(isOwnTitle({ title, text: `${title} around a harbour.` })).toBe(false)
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

  test("two projects with the same short name say whose they are", () => {
    const title = titles([{ name: "github.com/a/site" }, { name: "github.com/b/site" }, { name: "scratch" }])
    expect(title("github.com/a/site")).toBe("a/site")
    expect(title("scratch")).toBe("scratch")
  })
})

test("an address leads back to the same place", () => {
  const routes: Route[] = [
    { page: "home" },
    { page: "settings", at: null },
    { page: "settings", at: "computers" },
    { page: "note", id: "n1" },
    { page: "topic", place: ["Devices & tools", "Mac mini / 2", "日記"] },
    { page: "way", known: null },
    { page: "chats" },
    { page: "plan", id: "p1" },
    { page: "checkpoints" },
    { page: "checkpoint", id: "c1" },
  ]
  for (const route of routes) expect(readRoute(writeRoute(route))).toEqual(route)
  expect(readRoute("#/nowhere/1")).toEqual({ page: "home" })
  expect(readRoute("#/note/%E0%A4%A")).toEqual({ page: "note", id: "%E0%A4%A" })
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
