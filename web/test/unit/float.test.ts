import { beforeEach, describe, expect, test } from "vitest"
import type { Activity } from "../../src/api/types"
import { Line } from "../../src/float/line"
import { isDense, readsFromRight } from "../../src/float/text"

const SECOND = 1000
let line: Line
let made = 0

const did = (more: Partial<Activity>): Activity => ({
  id: `call ${++made}`,
  at: 0,
  tool: "recall",
  agent: "codex",
  project: "tidemark",
  query: "tides",
  weak: false,
  notes: [],
  sessions: [],
  passage: null,
  ...more,
})
const saved = (note: string) => did({ tool: "remember", notes: [note] })
const found = (...notes: string[]) => did({ notes })

/** Goes on, and says which notes come now. */
const show = () => line.next()?.activities.map(({ notes }) => notes[0]) ?? null

beforeEach(() => {
  line = new Line()
})

describe("new notes", () => {
  test("that come together are shown together, and one that comes later joins them", () => {
    expect(line.add(saved("a"), 0)).toBe("next")
    line.add(saved("b"), 0)
    expect(show()).toEqual(["a", "b"])
    expect(line.add(saved("c"), 0)).toBe("more")
    expect(line.current?.activities.length).toBe(3)
    expect(show()).toBe(null)
    expect(line.add(saved("d"), 0)).toBe("next")
    expect(show()).toEqual(["d"])
  })

  test("are not shown twice", () => {
    line.add(saved("a"), 0)
    expect(line.add(saved("a"), 0)).toBe(null)
    expect(show()).toEqual(["a"])
    expect(line.add(saved("a"), 0)).toBe(null)
  })

  test("go before a lookup, which is dropped", () => {
    expect(line.add(found("old"), 0)).toBe("next")
    expect(show()).toEqual(["old"])
    expect(line.add(saved("new"), 0)).toBe("next")
    expect(show()).toEqual(["new"])
    expect(line.add(found("other"), 40 * SECOND)).toBe(null)
    expect(show()).toBe(null)
  })
})

describe("lookups", () => {
  const isShown = (activity: Activity, at: number) => {
    line.add(activity, at)
    const isOne = line.next() !== null
    line.next()
    return isOne
  }

  test("that found nothing certain are left out", () => {
    expect(isShown(found(), 0)).toBe(false)
    expect(isShown(did({ notes: ["a"], weak: true }), 0)).toBe(false)
    expect(isShown(did({ sessions: ["talk"] }), 0)).toBe(true)
  })

  test("come at most every 30 seconds, and the same one after 5 minutes", () => {
    expect(isShown(found("a"), 0)).toBe(true)
    expect(isShown(found("b"), 29 * SECOND)).toBe(false)
    expect(isShown(found("b"), 60 * SECOND)).toBe(true)
    expect(isShown(found("a"), 120 * SECOND)).toBe(false)
    expect(isShown(found("a"), 301 * SECOND)).toBe(true)
  })

  test("stop for a minute when there are many", () => {
    for (let i = 0; i < 4; i++) isShown(found(`a${i}`), i * SECOND)
    expect(isShown(found("b"), 40 * SECOND)).toBe(false)
    expect(isShown(found("c"), 64 * SECOND)).toBe(true)
  })
})

describe("text", () => {
  test("the first letter says where it begins", () => {
    expect(readsFromRight("12 — تُحفظ في tidemark")).toBe(true)
    expect(readsFromRight("tidemark تُحفظ")).toBe(false)
    expect([isDense("潮汐时间"), isDense("Tide")]).toEqual([true, false])
  })
})
