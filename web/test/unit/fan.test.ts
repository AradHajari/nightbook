import { describe, expect, test } from "vitest"
import type { Around, Note, Session } from "../../src/api/types"
import { firstInView } from "../../src/fan/fan"
import { placeOf } from "../../src/fan/steps"
import { fanOf } from "../../src/fan/fan-of"
import { NO_PROJECT } from "../../src/words"
import { note, range } from "./make"

const HERE = "github.com/mara/tidemark"
const talk = (id: string, project = HERE): Session => ({
  id,
  agent: "claude",
  native: id,
  project,
  title: `Talk ${id}`,
  started: Date.now(),
  last: 2,
  messages: 3,
  computer: "one",
  hidden: false,
})
const around = (notes: Note[], sessions: Session[] = [], more: Partial<Around> = {}): Around => ({
  notes: notes.map((one) => ({ note: one, newer: null, from: null })),
  sessions,
  messages: [],
  projects: [],
  place: { project: HERE, subject: null, notes: 16 },
  near: [],
  others: more.near?.length ?? 0,
  passage: null,
  mayChange: false,
  ...more,
})
const starsOf = (things: Around) => fanOf(things).stars
const names = (things: Around) => starsOf(things).map((star) => star.name)
const nameIn = (id: string) => (id.startsWith("Talk") ? id : `Sentence of ${id}`)

describe("the names around what a call touched", () => {
  test("a saved note is the first, then the conversation it came from and the notes beside it", () => {
    const saved = around([note("n", HERE)], [], { near: range(3).map((i) => note(`near ${i}`, HERE)) })
    saved.notes[0].from = talk("one")
    const fan = fanOf(saved)
    expect(fan).toMatchObject({ hub: "tidemark", count: "16 notes", of: 5 })
    expect(names(saved)).toEqual(["n", "Talk one", ...range(3).map((i) => `near ${i}`)].map(nameIn))
    expect(fan.stars.map((star) => star.lit)).toEqual([true, false, false, false, false])
    expect(fan.stars[1].after).toBe("today")
  })

  test("everything that was found is there, the best first, and nothing is only counted", () => {
    const talks = range(5).map((i) => talk(`${i}`))
    const passage = { text: "Yes.", message: "m", session: "3", who: "person" } as const
    const found = around([note("a", HERE), note("b", HERE)], talks, { near: [note("near", HERE)], passage })
    expect(starsOf(found).map((star) => star.id)).toEqual(["a", "b", "3", "0", "1", "2", "4", "near"])
    expect(fanOf(found).of).toBe(8)
  })

  test("of a large project it says how many there are before all are read", () => {
    const some = around([note("a", HERE)], [], {
      near: range(12).map((i) => note(`${i}`, HERE)),
      others: 137,
    })
    expect([starsOf(some).length, fanOf(some).of]).toEqual([13, 138])
  })

  test("nothing stands there twice", () => {
    const [found, one] = [note("a", HERE), talk("one")]
    const things = around([found], [one], { near: [found, note("b", HERE)] })
    things.notes[0].from = one
    expect(starsOf(things).map((star) => star.id)).toEqual(["a", "one", "b"])
  })

  test("what belongs elsewhere says where, and has no line", () => {
    const found = around([note("a", HERE), note("b"), note("c", "github.com/mara/kettle")])
    expect(starsOf(found).map(({ after, away }) => [after, away])).toEqual([
      [null, false],
      ["everywhere", true],
      ["kettle", true],
    ])
  })

  test("what belongs elsewhere and is about this place hangs on it, as on the map", () => {
    const [star] = starsOf(around([note("a", null, { about: ["Tidemark"] })]))
    expect([star.after, star.away]).toEqual(["everywhere", false])
  })

  test("what holds everywhere belongs to the person", () => {
    expect(
      fanOf(around([note("a")], [], { place: { project: null, subject: null, notes: 1 } })),
    ).toMatchObject({
      hub: "You",
      count: "1 note",
    })
    expect(
      fanOf(around([], [talk("one")], { place: { project: HERE, subject: null, notes: 0 } })).count,
    ).toBeNull()
  })

  test("a note of the other chats says so beside what it is about", () => {
    const place = { project: null, subject: "Mia", notes: 3 }
    const near = [note("b", HERE), note("c")]
    const things = around([note("a", NO_PROJECT)], [], { place, near })
    const fan = fanOf(things)
    expect(fan).toMatchObject({ hub: "Mia", count: "3 notes" })
    expect(starsOf(things).map(({ after, away }) => [after, away])).toEqual([
      ["Other chats", false],
      ["tidemark", false],
      [null, false],
    ])
    expect(JSON.stringify(fan)).not.toContain(NO_PROJECT)
  })

  test("the other chats are a place of their own, and not the person", () => {
    const place = { project: NO_PROJECT, subject: null, notes: 2 }
    const things = around([note("a", NO_PROJECT), note("b")], [talk("one", NO_PROJECT)], { place })
    expect(fanOf(things).hub).toBe("Other chats")
    expect(starsOf(things).map(({ after, away }) => [after, away])).toEqual([
      [null, false],
      ["everywhere", true],
      ["today", false],
    ])
  })

  test("a conversation without words has a name too", () => {
    const [star] = starsOf(around([], [{ ...talk("one"), title: "" }]))
    expect([star.name, star.whole]).toEqual(Array(2).fill("A conversation without words"))
  })

  test("what waits for the person shows it, and what was forgotten keeps its place", () => {
    const stars = starsOf(around([note("a", HERE, { confirmed: false, hidden: true }), note("b", HERE)]))
    expect(stars.map(({ waits, gone }) => [waits, gone])).toEqual([
      [true, true],
      [false, false],
    ])
  })
})

test("the one before the current one and those after it stay in view", () => {
  expect(range(6).map((at) => firstInView(at, 6, 4))).toEqual([0, 0, 1, 2, 2, 2])
  expect(range(3).map((at) => firstInView(at, 3, 4))).toEqual([0, 0, 0])
})

test("it counts what the agent touched, and then what lies around that", () => {
  const near = range(3).map((i) => note(`${i}`, HERE))
  const places = (...found: Note[]) => {
    const fan = fanOf(around(found, [], { near }))
    return fan.stars.map((_, at) => placeOf(fan, at))
  }
  const nearby = ["1 of 3 nearby", "2 of 3 nearby", "3 of 3 nearby"]
  expect(places(note("a"), note("b"))).toEqual(["1 of 2 found", "2 of 2 found", ...nearby])
  expect(places(note("a"))).toEqual(["3 nearby", ...nearby])
})
