import { describe, expect, test } from "vitest"
import { crosses, distance, overlap } from "../../src/sky/boxes"
import {
  hasLine,
  leader,
  placeLabels,
  type Around,
  type Dot,
  type Place,
  type Wish,
} from "../../src/sky/labels"
import { balance, isCut, isLikeAnother, readsFromRight, wrap } from "../../src/sky/names"
import { seeded } from "../../src/sky/seeded"
import { nameOf } from "../../src/words"
import { range } from "./make"

const wish = (id: string, x: number, y: number, more: Partial<Wish> = {}): Wish => ({
  id,
  x,
  y,
  r: 4,
  w: 120,
  h: 16,
  kind: "calm" as const,
  ...more,
})
const around = (more: Partial<Around> = {}): Around => ({
  dots: [],
  threads: [],
  controls: [],
  area: { x: 0, y: 0, w: 900, h: 600 },
  before: new Map(),
  most: 110,
  missed: new Map(),
  isMoving: false,
  isSame: false,
  ...more,
})
const dotOf = ({ id, x, y, r, kind }: Wish): Dot => ({
  id,
  x,
  y,
  r,
  kept: ["large", "chosen"].includes(kind),
})
const wall = (kept: boolean) =>
  range(60 * 40).map((i) => ({ id: `d${i}`, x: (i % 60) * 15, y: Math.floor(i / 60) * 15, r: 3, kept }))

describe("names on the map", () => {
  test.each(range(12))("random map %i: no name hides something, and each stands at its own star", (n) => {
    const random = seeded(`map ${n}`)
    const large = range(3 + (n % 9)).map((i) =>
      wish(`L${i}`, random() * 900, random() * 600, {
        r: 6 + random() * 8,
        w: 60 + random() * 110,
        kind: "large",
      }),
    )
    const small = range(20 * (n + 1)).map((i) =>
      wish(`s${i}`, random() * 900, random() * 600, { w: 90 + random() * 78, h: random() < 0.5 ? 16 : 32 }),
    )
    const threads = small.map((one, i) => {
      const to = large[i % large.length]
      return { from: one.id, to: to.id, ax: one.x, ay: one.y, bx: to.x, by: to.y }
    })
    const controls = [{ x: 850, y: 480, w: 40, h: 110 }]
    const chosen = wish("chosen", random() * 900, random() * 600, { kind: "chosen" })
    const waiting = range(5).map((i) =>
      wish(`w${i}`, 60 + random() * 780, 40 + random() * 520, { kind: "waits", h: 32 }),
    )
    const kept = [chosen, ...waiting, ...large]
    const wishes = [...kept, ...small]
    const labels = placeLabels(wishes, around({ dots: wishes.map(dotOf), threads, controls }))

    // A note that waits and has no name does not glow, and may lie under one.
    const seen = kept.filter(({ id, kind }) => kind !== "waits" || labels.some((label) => label.id === id))
    for (const { id } of [chosen, ...large]) expect(labels.some((label) => label.id === id)).toBe(true)

    labels.forEach((label, i) => {
      const own = wishes.find(({ id }) => id === label.id)!
      expect(label.x >= 0 && label.y >= 0 && label.x + label.w <= 900 && label.y + label.h <= 600).toBe(true)
      expect(overlap(label, controls[0])).toBe(false)
      for (const other of labels.slice(i + 1)) expect(overlap(label, other)).toBe(false)
      const toOwn = distance(label, own.x, own.y) - own.r
      for (const star of own.kind === "calm" ? wishes : seen) {
        if (star.id === own.id) continue
        const far = distance(label, star.x, star.y) - star.r
        expect(far).toBeGreaterThan(own.kind === "calm" || !label.farther ? toOwn : 0)
      }
      const line = hasLine(label) && leader(own, label)
      for (const other of labels) if (line && other !== label) expect(crosses(line, other)).toBe(false)
      for (const { id, x, y } of seen) {
        if (line && id !== own.id) expect(crosses(line, { x: x - 3, y: y - 3, w: 6, h: 6 })).toBe(false)
      }
      if (own.kind === "calm") for (const thread of threads) expect(crosses(thread, label)).toBe(false)
    })
  })

  test("the first ones get their place first, and a name keeps its side", () => {
    const [one, two] = placeLabels([wish("first", 300, 300), wish("second", 280, 300)], around())
    expect(one).toMatchObject({ id: "first", side: "right" })
    expect(two.side).not.toBe("right")
    const before = new Map([["a", { side: "left" as const, farther: 22, over: 0, form: 0 }]])
    const [label] = placeLabels([wish("a", 300, 300)], around({ before }))
    expect(label).toMatchObject({ side: "left", farther: 0 })
  })

  test("in a crowd no name is nearer to another named star than to its own, and all stay when one is chosen", () => {
    for (const seed of range(12)) {
      const random = seeded(`crowd ${seed}`)
      const wishes = range(40).map((i) =>
        wish(`${i}`, 20 + random() * 560, 20 + random() * 360, {
          kind: "waits",
          shorter: [{ w: 50, h: 16 }],
        }),
      )
      const all = around({ area: { x: 0, y: 0, w: 600, h: 400 }, dots: wishes.map(dotOf) })
      const labels = placeLabels(wishes, all)
      const named = wishes.filter(({ id }) => labels.some((label) => label.id === id))
      for (const label of labels) {
        const far = ({ x, y }: Wish) => distance(label, x, y)
        const own = far(wishes[Number(label.id)])
        const nearer = named.filter((star) => star.id !== label.id && far(star) < own)
        expect(nearer, `${seed}: ${label.id}`).toEqual([])
      }

      const before = new Map(labels.map((label): [string, Place] => [label.id, label]))
      const [first, ...others] = wishes
      const chosen: Wish = { ...first, kind: "chosen" }
      const again = placeLabels([chosen, ...others], { ...all, before, missed: new Map(), isSame: true })
      expect(again.filter(({ id }) => before.has(id))).toEqual(expect.arrayContaining(labels))
    }
  })

  test("while the map moves, a name keeps its place until something is in the way", () => {
    const before = new Map([["a", { side: "left" as const, farther: 22, over: 0, form: 0 }]])
    const place = (more: Partial<Around>) =>
      placeLabels([wish("a", 300, 300)], around({ before, isMoving: true, ...more }))[0]
    expect(place({})).toMatchObject({ side: "left", farther: 22 })
    const dot = { id: "b", x: 200, y: 300, r: 4, kept: true }
    expect(place({ dots: [dot] })).toMatchObject({ side: "right", farther: 0 })
  })

  test("a large star that would have no name chooses before the others", () => {
    // The first one may stand anywhere, and the second one only where the first one wants to be.
    const wishes = [
      wish("free", 300, 300, { kind: "large" }),
      wish("tight", 460, 300, { kind: "large", w: 130 }),
    ]
    const area = { x: 100, y: 280, w: 400, h: 40 }
    const labels = placeLabels(wishes, around({ area, dots: wishes.map(dotOf) }))
    expect(labels.map(({ id, side }) => `${id} ${side}`).sort()).toEqual(["free left", "tight left"])
  })

  test("a large star in a crowd of waiting notes has its name, and they stand around it", () => {
    const random = seeded("crowd")
    const large = wish("large", 450, 300, { kind: "large", r: 10, w: 90 })
    const waiting = range(24).map((i) => {
      const [angle, far] = [(i / 24) * Math.PI * 2, 45 + random() * 110]
      const [x, y] = [450 + Math.cos(angle) * far, 300 + Math.sin(angle) * far]
      return wish(`w${i}`, x, y, { kind: "waits", h: 32, shorter: [{ w: 60, h: 16 }] })
    })
    const wishes = [...waiting, large]
    const labels = placeLabels(wishes, around({ dots: wishes.map(dotOf) }))
    expect(
      distance(
        labels.find(({ id }) => id === "large")!,
        large.x,
        large.y,
      ),
    ).toBeLessThan(40)
    expect(labels.length).toBeGreaterThan(14)
    labels.forEach((one, i) =>
      labels
        .slice(i + 1)
        .forEach((other) => expect(overlap(one, other), `${one.id} ${other.id}`).toBe(false)),
    )
  })

  test("pointing at a star moves only the names that are in its way", () => {
    const wishes = range(12).map((i) =>
      wish(`s${i}`, 60 + (i % 4) * 200, 100 + (i % 3) * 14, { kind: "waits" }),
    )
    const alone = wish("alone", 450, 500, { kind: "waits" })
    const dots = [...wishes, alone].map(dotOf)
    // Not where it would stand if it chose again.
    const place: Place = { side: "left", farther: 30, over: 0, form: 0 }
    const same = { dots, before: new Map([["alone", place]]), isSame: true }
    const labels = placeLabels([...wishes, alone], around(same))
    expect(labels.find(({ id }) => id === "alone")).toMatchObject(place)

    const before = new Map(labels.map((label): [string, Place] => [label.id, label]))
    const pointed = { ...wishes[5], kind: "chosen" as const, r: 9 }
    const others = [...wishes, alone].filter(({ id }) => id !== pointed.id)
    const after = placeLabels([pointed, ...others], around({ ...same, before }))
    const moved = labels.filter(({ id, x, y }) => {
      const now = after.find((label) => label.id === id)
      return id !== pointed.id && (now?.x !== x || now.y !== y)
    })
    expect(moved.length).toBeLessThan(2)
  })

  test("at the edge a name goes to the other side", () => {
    expect(placeLabels([wish("a", 880, 300)], around())[0].side).toBe("left")
  })

  test("in a crowd only what has to have a name has one, and never over a star that is kept", () => {
    const at = (kind: Wish["kind"], kept: boolean) =>
      placeLabels([wish("a", 307, 307, { kind })], around({ dots: wall(kept) }))
    expect(at("calm", false)).toHaveLength(0)
    for (const kind of ["large", "waits", "chosen"] as const) {
      expect(at(kind, false)).toHaveLength(1)
      expect(at(kind, true)).toHaveLength(0)
    }
  })

  test("a note that waits has its whole name at the end of a line before it is shortened", () => {
    const [star, large] = [
      wish("waits", 300, 300, { kind: "waits" }),
      wish("large", 306, 340, { kind: "large" }),
    ]
    const waits = { ...star, shorter: [{ w: 40, h: 16 }] }
    const place = (area: Around["area"]) =>
      placeLabels([waits], around({ dots: [waits, large].map(dotOf), area }))[0]
    expect(place({ x: 240, y: 200, w: 130, h: 200 })).toMatchObject({ form: 0, w: 120 })
    expect(place({ x: 250, y: 200, w: 100, h: 200 })).toMatchObject({ form: 1, w: 40 })
  })

  test("at the edge a name moves in until it has room", () => {
    const [label] = placeLabels(
      [wish("a", 850, 300)],
      around({ controls: [{ x: 700, y: 290, w: 130, h: 20 }] }),
    )
    expect(label).toMatchObject({ side: "below", x: 780 })
  })

  test("the chosen one has a name farther away, at the end of a line", () => {
    const ring = range(7).map((i): Dot => {
      const angle = (i / 7) * Math.PI * 2
      return {
        id: `d${i}`,
        x: 300 + Math.cos(angle) * 22,
        y: 300 + Math.sin(angle) * 22,
        r: 3,
        kept: true,
      }
    })
    expect(placeLabels([wish("a", 300, 300)], around({ dots: ring }))).toHaveLength(0)
    const [label] = placeLabels([wish("a", 300, 300, { kind: "chosen" })], around({ dots: ring }))
    expect(label.farther).toBeGreaterThan(0)
  })

  test("the name of a note may stand at the end of a short line, but never nearer to another star", () => {
    const star = wish("note", 400, 300)
    const beside = [284, 300, 316].map((y) => wish(`beside ${y}`, 384, y))
    const thread = { from: "a", to: "b", ax: 415, ay: 200, bx: 415, by: 400 }
    const [label] = placeLabels([star], around({ dots: [star, ...beside].map(dotOf), threads: [thread] }))
    expect(label).toMatchObject({ farther: expect.any(Number), over: 0 })
    for (const { x, y } of beside) {
      expect(distance(label, x, y)).toBeGreaterThan(distance(label, star.x, star.y))
    }
    expect(crosses(thread, label)).toBe(false)
  })

  test("no name stands far from its star, and one of a note goes before that of a large star", () => {
    const large = wish("project", 190, 52, { kind: "large", r: 7, w: 60, h: 18 })
    const spots = [
      [236, 36],
      [129, 68],
      [105, 46],
      [190, 90],
    ]
    const notes = spots.map(([x, y], i) => wish(`note ${i}`, x, y, { kind: "waits", w: 110, h: 32 }))
    const dots = [large, ...notes].map(dotOf)
    const labels = placeLabels([large, ...notes], around({ dots, area: { x: 0, y: 0, w: 260, h: 120 } }))
    expect(labels.map(({ id }) => id)).toContain("project")
    expect(labels.length).toBeLessThan(5)
    for (const label of labels) {
      const { x, y, r } = [large, ...notes].find(({ id }) => id === label.id)!
      expect(distance(label, x, y) - r).toBeLessThanOrEqual(28)
    }
  })

  test("a note that lies under the name of a large star has no name, and does not glow", () => {
    const large = wish("project", 150, 60, { kind: "large", r: 7, w: 90, h: 18 })
    const under = wish("under", 190, 60, { kind: "waits" })
    // There is room on the right only.
    const area = { x: 140, y: 45, w: 130, h: 30 }
    const labels = placeLabels([large, under], around({ dots: [large, under].map(dotOf), area }))
    expect(labels.map(({ id }) => id)).toEqual(["project"])
  })

  test("in a crowd of lines a name keeps off the one between two notes that disagree", () => {
    const star = wish("note", 400, 300, { kind: "waits" })
    const pair = { from: "note", to: "twin", ax: 410, ay: 300, bx: 640, by: 300, isPair: true }
    const crowd = range(120).map((i) => ({ from: "a", to: "b", ax: 0, ay: i * 5, bx: 900, by: i * 5 }))
    const [label] = placeLabels([star], around({ dots: [dotOf(star)], threads: [pair, ...crowd] }))
    expect(crosses(pair, label)).toBe(false)
  })

  test("large stars come first, and the notes only fill what is left", () => {
    const notes = range(30).map((i) => wish(`s${i}`, 80 + (i % 6) * 150, 40 + Math.floor(i / 6) * 100))
    const large = range(3).map((i) => wish(`L${i}`, 150 + i * 150, 90, { kind: "large" }))
    const all = [...large, ...notes]
    const labels = placeLabels(all, around({ dots: all.map(dotOf), most: 10 }))
    expect(labels).toHaveLength(10)
    expect(labels.slice(0, 3).map(({ id }) => id)).toEqual(["L0", "L1", "L2"])
  })
})

describe("how a name is written", () => {
  /** Every letter is as wide as every other. */
  const width = (text: string) => [...text].length

  test("a name takes two lines before it is cut, after a word that can end it", () => {
    expect(wrap("Offline charts cover the whole coast, in lower detail", 26, 2, width)).toEqual([
      "Offline charts cover the",
      "whole coast, in lower…",
    ])
    expect(wrap("Commit messages are one plain sentence of the", 100, 2, width)).toHaveLength(1)
    const [line] = wrap("Heights are stored in the centimetres of old", 26, 1, width)
    expect(line).toBe("Heights are stored…")
  })

  test("two lines are about as long as each other", () => {
    expect(balance("See a failing test before a bug fix", 32, 2, width)).toEqual([
      "See a failing test",
      "before a bug fix",
    ])
  })

  test("a name that ends before it differs from another one leaves out its middle, and keeps its subject", () => {
    const name = "Offline charts cover the whole coast, in lower detail"
    const shared = "Offline charts cover ".length
    expect(balance(name, 28, 1, width, shared)).toEqual(["Offline charts… the whole…"])
    // Where that has no room, what it is about says more than how it differs from another.
    expect(balance(name, 21, 1, width, shared)).toEqual(["Offline charts cover…"])
    expect(balance(name, 9, 1, width, shared)).toEqual(["Offline…"])
    expect(balance(name, 34, 1, width, shared)).toEqual(["Offline charts cover the whole…"])
    expect(balance(name, 90, 1, width, shared)).toEqual([name])
    const long = "Offline charts of the northern harbours cover ".length
    const [line] = balance("Offline charts of the northern harbours cover the coast", 28, 1, width, long)
    expect(line).toBe("Offline charts… the coast")
    expect(isLikeAnother(["Offline charts… whole…"], long)).toBe(false)
    expect(isLikeAnother(["Offline charts of…"], long)).toBe(true)
  })

  test("a word that is too long, Chinese and Arabic are cut too", () => {
    expect(wrap("a".repeat(90), 20, 2, width)).toEqual([`${"a".repeat(19)}…`])
    const chinese = wrap("离线海图覆盖港口周围二十五公里，并且只在连接无线网络时下载", 10, 2, width)
    expect(chinese).toHaveLength(2)
    expect(isCut(chinese)).toBe(true)
    for (const line of chinese) expect(width(line)).toBeLessThanOrEqual(10)
    expect(readsFromRight("تُحفظ الخرائط على الجهاز")).toBe(true)
    expect(readsFromRight("“Uses pnpm”")).toBe(false)
  })

  test("a name leaves out how most sentences begin, signs and brackets", () => {
    expect(nameOf("Wants the interface text in British English (never American).")).toBe(
      "Interface text in British English",
    )
    expect(nameOf('Calls it "the board".')).toBe("Calls it the board")
  })
})
