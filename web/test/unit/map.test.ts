import { describe, expect, test } from "vitest"
import { hugeMemory } from "../../mock/memory"
import type { Memory } from "../../src/api/types"
import { step } from "../../src/sky/forces"
import { gather, roomFor } from "../../src/sky/gather"
import { graphOf, subjectId, talkOf, YOU, type Graph } from "../../src/sky/graph"
import { bodiesOf, place, type Place, type Places } from "../../src/sky/places"
import { readPlaces, writePlaces } from "../../src/sky/remember"
import { NO_PROJECT } from "../../src/words"
import { note, project, range } from "./make"

const NOW = 2_000_000
const names = (graph: Graph) => graph.large.map((star) => star.name)
const far = ([ax, ay]: Place, [bx, by]: Place) => Math.hypot(ax - bx, ay - by)
/** A large memory as the window gets it. */
const huge = () => ({ projects: [project("github.com/maralind/tidemark", 142)], notes: madeUp(1900) })
const madeUp = (more: number) =>
  hugeMemory(more).notes.map((one) => note(one.id, one.project, { text: one.text, about: one.about }))

/** Milliseconds of the processor, which stay the same while the computer is busy with something else. */
function costOf(work: () => void) {
  const before = process.cpuUsage()
  work()
  const { user, system } = process.cpuUsage(before)
  return (user + system) / 1000
}

describe("what the map shows", () => {
  test("a project is always a star, and a subject is one from three notes on", () => {
    const graph = graphOf({
      projects: [project("shop"), project("quiet")],
      notes: [
        ...range(3).map((i) => note(`a${i}`, "shop", { about: ["Jonas"] })),
        ...range(2).map((i) => note(`b${i}`, "shop", { about: ["boats"] })),
      ],
    })
    expect(names(graph).sort()).toEqual(["Jonas", "quiet", "shop"])
    expect(graph.large.find((star) => star.name === "Jonas")).toMatchObject({ kind: "subject", notes: 3 })
  })

  test("the same name is the same star, however it is written, and the usual spelling is shown", () => {
    const about = ["T3 Code", "t3 code", " T3 Code "]
    const graph = graphOf({
      projects: [],
      notes: about.map((name, i) => note(`n${i}`, null, { about: [name] })),
    })
    expect(names(graph).sort()).toEqual(["T3 Code", "You"])
  })

  test("a subject with the name of a project is that project", () => {
    const graph = graphOf({
      projects: [project("github.com/mara/tidemark")],
      notes: range(3).map((i) => note(`n${i}`, null, { about: ["Tidemark"] })),
    })
    expect(names(graph).sort()).toEqual(["You", "tidemark"])
    expect(graph.small[0].on).toContain("github.com/mara/tidemark")
  })

  test("a note of a project that nobody knows breaks nothing", () => {
    const graph = graphOf({ projects: [], notes: [note("lost", "gone"), note("mine")] })
    expect(graph.small.map(({ id }) => id)).toEqual(["mine"])
  })

  test("every note hangs on something, first on what says best what it is about", () => {
    const { projects, notes } = { projects: [project("shop")], notes: [] as Memory["notes"] }
    notes.push(...range(9).map((i) => note(`n${i}`, "shop", { about: i < 3 ? ["photos"] : ["rare"] })))
    notes.push(note("alone"), note("odd", "a project that is gone"))
    const graph = graphOf({ projects, notes: notes.slice(0, 10) })
    expect(graph.small.find(({ id }) => id === "n0")!.on).toEqual([subjectId("photos"), "shop"])
    expect(graph.small.find(({ id }) => id === "alone")!.on).toEqual([YOU])
    for (const { on } of graph.small) expect(on.length).toBeGreaterThan(0)
  })

  test("every star has its turn, the note that hangs on most first", () => {
    const graph = graphOf({
      projects: [project("shop"), project("quiet")],
      notes: [
        ...range(4).map((i) => note(`a${i}`, "shop", { about: i === 2 ? ["quiet", "You"] : [] })),
        note("b", "quiet"),
        note("waits", "shop", { confirmed: false }),
      ],
    })
    const ids = graph.small.map(({ id }) => id)
    expect(ids[0]).toBe("waits")
    expect(ids.slice(1, 3)).toContain("a2")
    expect(ids.indexOf("b")).toBeLessThan(4)
  })

  test("a note outside of any project hangs on the other chats and on what it is about", () => {
    const graph = graphOf({
      projects: [project(NO_PROJECT)],
      notes: range(3).map((i) => note(`n${i}`, NO_PROJECT, { about: ["Mia"] })),
    })
    expect(names(graph).sort()).toEqual(["Mia", "Other chats"])
    expect([...graph.small[0].on].sort()).toEqual([subjectId("Mia"), NO_PROJECT])
  })

  test("a conversation without words has a name", () => {
    const { name, hint } = talkOf({
      id: "s",
      agent: "claude",
      native: "s",
      project: "a",
      title: "",
      started: 1,
      last: 2,
      messages: 1,
      computer: "one",
      hidden: false,
    })
    expect(name).toBe("A conversation without words")
    expect(hint).toMatch(/^A conversation without words\. \d/)
  })

  test("a forgotten project is not on the map", () => {
    expect(names(graphOf({ projects: [project("old", 5, { hidden: true })], notes: [] }))).toEqual([])
  })

  test("what is found often and lately is larger and brighter, and what waits comes first", () => {
    const graph = graphOf(
      {
        projects: [],
        notes: [
          note("never", null, { made: NOW }),
          note("often", null, { made: 0, used: { times: 40, at: NOW } }),
          note("waits", null, { confirmed: false, made: NOW }),
        ],
      },
      NOW,
    )
    expect(graph.small.map(({ id }) => id)).toEqual(["waits", "often", "never"])
    const [, often, never] = graph.small
    expect(often.size).toBeGreaterThan(never.size)
    expect(never.bright).toBeGreaterThanOrEqual(0.5)
  })
})

describe("places", () => {
  const memory = {
    projects: range(12).map((i) => project(`project-${i}`, 5 + i * 12)),
    notes: [
      ...range(48).map((i) => note(`note-${i}`, `project-${i % 12}`, { about: [`subject ${i % 5}`] })),
      ...range(10).map((i) => note(`everywhere-${i}`)),
    ],
  }
  const graph = graphOf(memory)

  test("the same memory gives the same map", () => {
    const other = { projects: [...memory.projects].reverse(), notes: [...memory.notes].reverse() }
    const [one, two] = [place(graph, {}), place(graphOf(other), {})]
    for (const star of graph.large) expect(far(one[star.id], two[star.id])).toBeLessThan(1)
  })

  test("nothing that has a place moves when something new arrives, and the new one lands near its star", () => {
    const before = place(graph, {})
    const more = {
      projects: [...memory.projects, project("newcomer", 300)],
      notes: [...memory.notes, note("new", "project-3"), note("newer", "newcomer")],
    }
    const after = place(graphOf(more), before)
    expect(after).toMatchObject(before)
    expect(far(after.new, after["project-3"])).toBeLessThan(120)
    expect(far(after.newer, after.newcomer)).toBeLessThan(120)
  })

  test("large stars keep apart, so that there is room for their names", () => {
    const places = place(graph, {})
    graph.large.forEach((one, i) => {
      for (const other of graph.large.slice(i + 1)) {
        expect(far(places[one.id], places[other.id])).toBeGreaterThan(60)
      }
    })
  })

  test("stars never lie on each other", () => {
    const all = Object.values(place(graph, {}))
    all.forEach((one, i) => all.slice(i + 1).forEach((other) => expect(far(one, other)).toBeGreaterThan(8)))
  })

  test("notes that disagree stand side by side", () => {
    const pair = [
      note("left", "project-1", { conflictsWith: ["right"] }),
      note("right", "project-1", { conflictsWith: ["left"] }),
    ]
    const places = place(graphOf({ ...memory, notes: [...memory.notes, ...pair] }), {})
    expect(far(places.left, places.right)).toBeLessThan(130)
  })

  test("a star that was dragged takes its notes along, and everything comes to rest", () => {
    const { bodies, pulls } = bodiesOf(graph, place(graph, {}))
    const all = [...bodies.values()]
    const [star, own] = [bodies.get("project-3")!, bodies.get("note-3")!]
    const start = own.x
    Object.assign(star, { x: star.x + 400, held: true })
    for (let i = 0; i < 120; i++) step(all, pulls, 0.55)
    expect(own.x).toBeGreaterThan(start + 40)
    star.held = false
    for (let i = 0, heat = 0.55; heat > 0.02; i++, heat *= 0.94) step(all, pulls, heat)
    expect(Math.max(...all.map(({ vx, vy }) => Math.hypot(vx, vy)))).toBeLessThan(1)
    for (const { x, y } of all) expect(Number.isFinite(x + y)).toBe(true)
  })

  test("2,000 notes about 200 subjects find their places in time", { timeout: 20_000 }, () => {
    const large = graphOf(huge())
    expect(large.large.length).toBeGreaterThan(200)
    const places = place(large, {})
    const known = Object.fromEntries(Object.entries(places).slice(3))
    expect(costOf(() => place(large, {}))).toBeLessThan(1200)
    expect(costOf(() => place(large, known))).toBeLessThan(200)
  })

  test("they are kept in few letters, and come back the same", () => {
    const places = place(graph, {})
    const ids = Object.keys(places)
    const text = writePlaces(ids, places)
    const back = readPlaces(text, ids)
    for (const id of ids) expect(far(back[id], places[id])).toBeLessThan(1)
    expect(Object.keys(readPlaces(text, ["project-3", "unknown"]))).toEqual(["project-3"])
  })

  test("however many there are, they fit into what the program keeps", () => {
    const ids = range(3000).map((i) => `note ${i}`)
    const places: Places = Object.fromEntries(ids.map((id, i) => [id, [i - 1500, 90_000 * (i % 2)]]))
    const text = writePlaces(ids, places)
    expect(text.length).toBeLessThan(3500)
    expect(readPlaces(text, ids)["note 0"]).toEqual([-1500, 0])
  })

  test("what was kept is only believed if it is places", () => {
    for (const text of [undefined, "", "null", "0123456789a", '{"a":[1,2]}']) {
      expect(readPlaces(text, ["a"])).toEqual({})
    }
  })
})

describe("the names around an open star", () => {
  const rooms = [
    { x: 380, y: 0, w: 1060, h: 810 },
    { x: 0, y: 58, w: 390, h: 250 },
    { x: 340, y: 0, w: 388, h: 900 },
    { x: 10, y: 10, w: 708, h: 340 },
  ]

  test.each(rooms)("each has a row of its own inside $w × $h", (room) => {
    for (const n of [1, 2, roomFor(room, 34), roomFor(room, 44)]) {
      const ids = range(n).map((i) => `n${i}`)
      const spots = gather("star", ids, room)
      expect([...spots.keys()]).toEqual(["star", ...spotsInOrder(spots, ids)])
      const rows = ids.map((id) => spots.get(id)!)
      rows.forEach((one, i) => {
        expect(one.y - 14).toBeGreaterThanOrEqual(room.y)
        expect(one.y + 14).toBeLessThanOrEqual(room.y + room.h)
        const edge = one.side === "right" ? one.x + 14 + one.width : one.x - 14 - one.width
        expect(edge).toBeGreaterThanOrEqual(room.x)
        expect(edge).toBeLessThanOrEqual(room.x + room.w)
        expect(one.width).toBeGreaterThan(100)
        for (const other of rows.slice(i + 1)) {
          if (one.side === other.side) expect(Math.abs(one.y - other.y)).toBeGreaterThanOrEqual(34)
        }
      })
    }
  })

  const spotsInOrder = (spots: Map<string, unknown>, ids: string[]) =>
    [...spots.keys()].slice(1).filter((id) => ids.includes(id))
})
