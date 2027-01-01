import { beforeEach, describe, expect, test } from "vitest"
import type { Activity, Named, Plan } from "../../src/api/types"
import { Line } from "../../src/float/line"
import { firstInView } from "../../src/float/steps"

const SECOND = 1000
let line: Line
let made = 0

const did = (more: Partial<Activity>): Activity => ({
  id: `call ${++made}`,
  at: 0,
  tool: "recall",
  agent: "codex",
  notes: [],
  ...more,
})
const named = (id: string): Named => ({ id, title: `Title of ${id}`, place: ["Me"] })
const saved = (note: string) => did({ tool: "remember", notes: [named(note)] })
const found = (...notes: string[]) => did({ notes: notes.map(named) })

/** Goes on, and says which memories come now. */
const show = () => line.next()?.activities.map(({ notes }) => notes[0].id) ?? null

beforeEach(() => {
  line = new Line()
})

describe("a plan", () => {
  const changes = (many: number, more: Partial<Activity> = {}) =>
    did({
      ...{ tool: "move", notes: [named("a")] },
      ...{ plan: { groups: Array(many).fill({}) } as unknown as Plan, ...more },
    })
  const plan = () => changes(3, { tool: "rearrange", notes: [] })

  test("is shown by itself, and comes only once", () => {
    const one = plan()
    expect(line.add(one, 0)).toBe("next")
    expect(line.next()).toEqual({ kind: "plan", activities: [one] })
    expect(line.next()).toBe(null)
  })

  test("waits for what the person answers, and nothing takes it away", () => {
    line.add(saved("a"), 0)
    line.next()
    expect(line.add(plan(), 0)).toBe(null)
    expect(line.add(plan(), 0)).toBe(null)
    expect(line.next()?.kind).toBe("plan")
    expect(line.add(saved("b"), 0)).toBe(null)
    expect(line.add(found("c"), 0)).toBe(null)
    expect(show()).toEqual(["b"])
    expect(line.next()?.kind).toBe("plan")
  })

  test("that single changes became comes with the first of them, and not with each", () => {
    expect(line.add(changes(1), 0)).toBe("next")
    expect(line.next()?.kind).toBe("plan")
    expect(line.add(changes(2), 0)).toBe(null)
    expect(line.next()).toBe(null)
  })

  test("comes after the memory that was saved with it", () => {
    line.add(changes(1, { tool: "remember" }), 0)
    expect(line.next()?.kind).toBe("saved")
    expect(line.next()?.kind).toBe("plan")
    line.add(changes(2, { tool: "remember", notes: [named("b")] }), 0)
    expect(line.next()?.kind).toBe("saved")
    expect(line.next()).toBe(null)
  })

  test("is more than a lookup", () => {
    line.add(found("a"), 0)
    line.next()
    expect(line.add(plan(), 0)).toBe("next")
  })
})

describe("new memories", () => {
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

test("what was forgotten comes together too, after what was saved", () => {
  line.add(did({ tool: "forget", notes: [named("a")] }), 0)
  line.add(did({ tool: "forget", notes: [named("b")] }), 0)
  line.add(saved("c"), 0)
  expect(show()).toEqual(["c"])
  expect(show()).toEqual(["a", "b"])
  expect(line.current?.kind).toBe("forgotten")
})

test("one that was moved is as small a thing as a lookup", () => {
  const moved = (note: string) => did({ tool: "move", notes: [named(note)] })
  expect(line.add(moved("a"), 0)).toBe("next")
  expect(line.add(moved("b"), 0)).toBe(null)
  expect(show()).toEqual(["a"])
  expect(line.current?.kind).toBe("moved")
  expect(line.add(moved("c"), 10 * SECOND)).toBe(null)
})

test("what only may matter is no news", () => {
  expect(line.add({ ...found("a"), near: true }, 0)).toBe(null)
  expect(show()).toBe(null)
  expect(line.add(found("a"), 0)).toBe("next")
})

describe("lookups", () => {
  const isShown = (activity: Activity, at: number) => {
    line.add(activity, at)
    const isOne = line.next() !== null
    line.next()
    return isOne
  }

  test("that found nothing are left out", () => {
    expect(isShown(found(), 0)).toBe(false)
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

test("the current one of many is in view, with one before it where there is one", () => {
  const first = (at: number, of: number) => firstInView(at, of, 3)
  expect([0, 1, 2, 3, 4].map((at) => first(at, 5))).toEqual([0, 0, 1, 2, 2])
  expect([first(0, 1), first(1, 2)]).toEqual([0, 0])
})
