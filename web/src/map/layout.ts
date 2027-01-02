// Where everything stands on the whole map. Each section has its own sector around the person, like a slice of a cake,
// and each topic its own direction within that, both as wide as what is in them needs. Nothing that grows in one lies on a
// branch of another, so no two branches ever cross. Nothing here is by chance, and the rooms for memories come in steps,
// so a new memory hardly ever moves the others.

import type { Box } from "./camera"
import { UNSORTED } from "./colours"
import { boxAt, isCut, SIDES as BESIDE } from "./labels"
import type { Topic, Tree } from "./tree"

export type Point = { x: number; y: number }
export type Places = Map<string, Point>

type Disc = Point & { r: number }
/** A topic with all that grows from it. It stands at 0, 0 and grows to the right. */
type Shape = { discs: Disc[]; spots: [string, Point][] }

/** A slice around the person: which way its middle is, and how far it goes to each side of that. */
type Sector = { turn: number; half: number }

const { PI, abs, atan2, cos, floor, hypot, max, min, sin, sqrt } = Math
const degrees = (n: number) => (n / 180) * PI

/** Which way the known sections stand, clockwise from the right. */
const SIDES = new Map(
  Object.entries({
    Projects: 0,
    "Devices & tools": 52,
    [UNSORTED]: 90,
    Me: 128,
    "How I work": 180,
    Taste: 232,
    People: 270,
    Work: 308,
  }).map(([name, turn]) => [name.toLowerCase(), degrees(turn)]),
)

/** Those that a person makes stand between them. */
const BETWEEN = [154, 334, 206, 26, 251, 289, 71, 109]

/** How much the map is drawn out to the sides: for a wide window, for one as high as wide, and for a phone. */
export const WIDE = 1.16
export const EVEN = 0.72
export const HIGH = 0.44

/** The rooms for memories around a topic come in steps, so that one more hardly ever needs a larger one. */
const STEPS = [
  1, 3, 5, 8, 12, 18, 26, 36, 48, 64, 84, 110, 150, 200, 280, 400, 600, 900, 1400, 2200, 3500, 5000,
]
const stepOf = (count: number) => STEPS.find((step) => step >= count) ?? count

/** Between two memories, and from a topic to the first row of them. */
const GAP = 23
const FIRST = 43
const ROW = 21

/** Room for the dot of a topic, and for some of its name. */
const HUB = 20
/** From a topic to one that grows from it, and from the person to a section, at least. */
const BRANCH = 78
const TRUNK = 130
/** A large map is seen from farther away. The middle of it grows, so that the sections do not touch each other there. */
const TRUNK_PART = 6

/** Between two things that do not belong together. */
const AIR = 6

const MIDDLE: Point = { x: 0, y: 0 }
const ahead = (turn: number, far: number): Point => ({ x: cos(turn) * far, y: sin(turn) * far })

// The memories of one topic

type Seat = { turn: number; far: number }
const seatings = new Map<string, Seat[]>()

/** How far to the side a row has to go, so that the branch to it goes between those that sit before it. */
function between(row: number[], before: number[], step: number) {
  const space = (aside: number) => min(...row.flatMap((a) => before.map((b) => abs(a + aside - b))))
  const sides = [0, 1, 2, 3, 4, 5, 6, 7].map((part) => (part / 8) * step)
  return before.length < 2 ? 0 : sides.reduce((a, b) => (space(b) > space(a) + 1e-6 ? b : a))
}

/** So many before a seat are looked at. Those farther in front are so near to the topic that they do not matter. */
const NEAR_ROWS = 24

/** The seats around a topic, in rows like those of a theatre, the middle ones first. */
function seating(count: number, most: number) {
  const key = `${count} ${most}`
  const known = seatings.get(key)
  if (known) return known
  const spread = count === 1 ? 0 : min(most, degrees(44 + 21 * count))
  const seats: Seat[] = []
  let far = FIRST
  let before: number[] = []
  for (let row = 0; seats.length < count; row++, far += ROW) {
    const room = max(1, floor((spread * far) / GAP) + 1)
    const here = min(room, count - seats.length)
    const width = here === room ? spread : ((here - 1) * GAP) / far
    const turns = Array.from({ length: here }, (_, i) => (here === 1 ? 0 : (i / (here - 1) - 0.5) * width))
    const aside = between(turns, before, GAP / far)
    const own = turns.map((turn) => turn + aside)
    before = [...before, ...own].slice(-NEAR_ROWS)
    own.forEach((turn, i) => seats.push({ turn, far: far + (i % 2 && row === 0 && count > 3 ? 7 : 0) }))
  }
  seats.sort((a, b) => abs(a.turn) - abs(b.turn) || a.far - b.far || a.turn - b.turn)
  seatings.set(key, seats)
  return seats
}

/** How wide the fan of the memories in a topic is at most, in degrees. */
const ROUND = 236
/** Behind this one there is room for the name of the topic, whichever way it grows, and also if it may cover no dot. */
export const OPEN = 140

/** The memories of a topic, in a fan so wide at most. By themselves they get one round room, beside topics a slice. */
function fanOf({ leaves }: Topic, most: number, isAlone: boolean): Shape {
  const seats = seating(stepOf(leaves.length), most)
  const spots = leaves.map(({ id }, i): [string, Point] => {
    const sway = ((i * 7) % 5) - 2
    return [id, ahead(seats[i].turn, seats[i].far + sway)]
  })
  if (!isAlone) return { discs: seats.map(({ turn, far }) => ({ ...ahead(turn, far), r: 11 })), spots }
  const all = seats.map(({ turn, far }) => ahead(turn, far))
  const [back, front] = [min(...all.map(({ x }) => x)), max(...all.map(({ x }) => x))]
  const r = max((front - back) / 2, ...all.map(({ y }) => y)) + 11
  return { discs: [{ x: (front + back) / 2, y: 0, r }], spots }
}

// What grows from one dot

const CELL = 60

/** What is taken already, found quickly by where it is. */
class Taken {
  /** Each thing is in every cell that it touches. */
  private cells = new Map<number, Disc[]>()

  add(discs: Disc[]) {
    for (const disc of discs)
      for (let i = floor((disc.x - disc.r) / CELL); i <= floor((disc.x + disc.r) / CELL); i++)
        for (let j = floor((disc.y - disc.r) / CELL); j <= floor((disc.y + disc.r) / CELL); j++) {
          const there = this.cells.get(i * 100_003 + j)
          if (there) there.push(disc)
          else this.cells.set(i * 100_003 + j, [disc])
        }
  }

  at(x: number, y: number, r: number) {
    for (let i = floor((x - r) / CELL); i <= floor((x + r) / CELL); i++)
      for (let j = floor((y - r) / CELL); j <= floor((y + r) / CELL); j++)
        for (const disc of this.cells.get(i * 100_003 + j) ?? [])
          if ((disc.x - x) ** 2 + (disc.y - y) ** 2 < (disc.r + r) ** 2) return true
    return false
  }
}

const turnedBy = (discs: Disc[], turn: number, { x: dx, y: dy } = MIDDLE): Disc[] => {
  const [c, s] = [cos(turn), sin(turn)]
  return discs.map(({ x, y, r }) => ({ x: x * c - y * s + dx, y: x * s + y * c + dy, r }))
}

/** A branch, as a row of small things. */
const branchOf = (turn: number, far: number): Disc[] =>
  Array.from({ length: max(0, floor((far - 2 * HUB) / 24) + 1) }, (_, i) => ({
    ...ahead(turn, HUB + i * 24),
    r: 9,
  }))

/** How far it goes to the side. */
const sideOf = (discs: Disc[]) => max(...discs.map(({ y, r }) => abs(y) + r))

/**
 * The sector as it is seen from the section: the person is so far behind it. `others`: which way the other sections
 * stand. `wide`: how much all of it is drawn out.
 */
type Slice = Sector & { trunk: number; wide: number; others: number[] }

const isInside = ({ x, y, r }: Disc, { trunk, half }: Slice) =>
  sin(half) * (x + trunk) - cos(half) * abs(y) > r + AIR / 2

/** How large a window has to be for this. It is a box, so there is more room in its corners. */
function reachOf(discs: Disc[], slice?: Slice) {
  if (!slice) return max(...discs.map(({ x, y, r }) => hypot(x, y) + r))
  const [c, s] = [cos(slice.turn), sin(slice.turn)]
  const far = ({ x, y }: Point) => max(abs((x + slice.trunk) * c - y * s), abs((x + slice.trunk) * s + y * c))
  return max(...discs.map((disc) => far(disc) + disc.r))
}

/** One direction, and what grows there. `far`: as far as its branch goes, or endless until that is known. */
type Way = { shape: Shape; name: string; side: number; turn: number; far: number }
/** From where to where there is room for it. */
type Room = { from: number; to: number }
/** One way to spread everything out, and how good it is: less is better. */
type Spread = { ways: Way[]; cost: number }

/** The largest in the middle, and the others on its two sides by turns. */
const fromMiddle = <T>(all: T[]) => [
  ...all.filter((_, i) => i % 2).reverse(),
  ...all.filter((_, i) => i % 2 === 0),
]

/** Who takes a place first, and so comes to stand nearer than the neighbours. */
const ORDERS: (<T extends Way>(ways: T[]) => T[])[] = [
  (ways) => [...ways.filter((_, i) => i % 2), ...ways.filter((_, i) => i % 2 === 0)],
  (ways) => [...ways.filter((_, i) => i % 2 === 0), ...ways.filter((_, i) => i % 2)],
  (ways) => [...ways].sort((a, b) => a.side - b.side),
  (ways) => [...ways].sort((a, b) => b.side - a.side),
  (ways) => ways,
  (ways) => [...ways].reverse(),
  // From both ends to the middle.
  (ways) => {
    const aside = (way: (typeof ways)[number]) => abs(ways.indexOf(way) - (ways.length - 1) / 2)
    return [...ways].sort((a, b) => aside(b) - aside(a))
  },
]
/** To each side, those first that are mostly the best. */
const SPREADS = [56, 74, 40, 92, 28, 110, 18].map(degrees)
const ENDLESS = 20_000
/** What is worth a larger map: that the branches are short. */
const SHORT = 0.8
const NEAR = 0.4
/** A branch may go so far through nothing. If it has to go farther, its section looks for room farther from the person. */
const EMPTY = 560
/** Beside topics, the memories of a topic are one of them, and get so much room to the side. */
const sideOfFan = (count: number) => 16 + 9 * sqrt(stepOf(count))
const FANS = [24, 44, 64, 84].map(degrees)
const [MOST_FAN, AROUND_FAN] = [84, 30].map(degrees)

/**
 * About so wide is a letter, and so high a name, where all of the map is seen: of a section, of a topic, and of a section
 * on a phone, where the map is seen from farther away.
 */
const [SECTION, TOPIC, FAR_SECTION] = [
  { letter: 12, h: 30, r: 15 },
  { letter: 8.5, h: 22, r: 8 },
  { letter: 22, h: 50, r: 20 },
]
/** What it is worth that one more name has a side where nothing of another topic is in its way. */
const NAMED = 60
/** On a phone it is worth more that the name of a section has room between the others. */
const ROOMY = 3

/** How many names have no such side, those of the section and of the topics in it. */
function nameless(section: Topic, ways: Way[], { turn, half, trunk, wide, others }: Slice) {
  const [c, s] = [cos(turn), sin(turn)]
  const [across, down] = [sqrt(wide), 1 / sqrt(wide)]
  const on = ({ x, y }: Point): Point => ({
    x: ((x + trunk) * c - y * s) * across,
    y: ((x + trunk) * s + y * c) * down,
  })
  const hub = on(MIDDLE)
  const trunks = [turn, ...others].map((way) => {
    const { x, y } = ahead(way, way === turn ? trunk : 1.5 * trunk)
    return { from: MIDDLE, to: { x: x * across, y: y * down } }
  })
  const all = ways.map(({ shape, name, turn, far }) => {
    const at = ahead(turn, far)
    const discs = turnedBy(shape.discs, turn, at).map((disc) => ({
      ...on(disc),
      r: disc.r * min(across, down) - 6,
    }))
    return { name, at: on(at), discs }
  })
  const isClear = (box: Box, own?: (typeof all)[number]) => {
    const isUnder = ({ x, y, r }: Disc) =>
      hypot(max(box.x - x, 0, x - box.x - box.w), max(box.y - y, 0, y - box.y - box.h)) < r
    if (trunks.some((trunk) => isCut(box, trunk))) return false
    return all.every(
      (other) =>
        other === own ||
        (!(other.name && isCut(box, { from: hub, to: other.at })) && !other.discs.some(isUnder)),
    )
  }
  const hasSide = ({ letter, h, r }: typeof SECTION, name: string, at: Point, is: (box: Box) => boolean) =>
    BESIDE.some((side) => is(boxAt(side, { ...at, r }, { w: name.length * letter, h })))

  const missing = all.filter(
    (one) => one.name && !hasSide(TOPIC, one.name, one.at, (box) => isClear(box, one)),
  )
  const own = hasSide(SECTION, section.name, hub, (box) => isClear(box)) ? 0 : 1
  if (wide >= EVEN) return missing.length + own
  // A phone has room above and below the map. So sections go out there, until their names fit between the others.
  const isBetween = (box: Box) => !trunks.slice(1).some((trunk) => isCut(box, trunk))
  const isInSlice = ({ x, y, w, h }: Box) =>
    [x, x + w].every((x) => [y, y + h].every((y) => cos(atan2(y / down, x / across) - turn) > cos(half)))
  const narrow = [isBetween, isInSlice].filter((is) => !hasSide(FAR_SECTION, section.name, hub, is)).length
  return missing.length + own + ROOMY * narrow
}

/** Gives everything that grows from a topic its own direction, `spread` to each side at most. */
function waysOf(topic: Topic, inner: Shape[], spread: number): Way[] | null {
  const sides = inner.map(({ discs }) => sideOf(discs) + 10)
  const all = inner.map((shape, i) => ({ shape, name: topic.topics[i].name, side: sides[i], wide: 0 }))
  const sum = sides.reduce((a, b) => a + b, 0)
  let rest = 2 * spread
  if (topic.leaves.length) {
    const side = sideOfFan(topic.leaves.length)
    const part = (2 * spread * side) / (sum + side) - AROUND_FAN
    const fan = FANS.find((one) => one >= part) ?? MOST_FAN
    rest -= fan + AROUND_FAN
    all.push({ shape: fanOf(topic, fan, false), name: "", side, wide: fan + AROUND_FAN })
  }
  if (rest < 0) return null
  let turn = -spread
  return fromMiddle(all.sort((a, b) => b.side - a.side)).map(({ shape, name, side, wide }) => {
    const own = wide || (rest * side) / sum
    turn += own
    return { shape, name, side, turn: turn - own / 2, far: wide ? 0 : Infinity }
  })
}

/** Something has so much room, and with each step so much more. */
function keep(way: Room, room: number, more: number) {
  if (more > 1e-9) way.from = max(way.from, -room / more)
  else if (room <= 0) way.to = 0
  else if (more < -1e-9) way.to = min(way.to, -room / more)
}

/** Where the sector has room for it, whatever else stands there. */
function roomFor(way: Way, scale: number, slice?: Slice) {
  const room = { ...way, from: BRANCH * scale, to: ENDLESS }
  if (!slice) return room
  const { half, trunk } = slice
  for (const { x, y, r } of turnedBy(way.shape.discs, way.turn))
    for (const side of [1, -1])
      keep(room, sin(half) * (x + trunk) - side * cos(half) * y - r - AIR / 2, sin(half - side * way.turn))
  return room
}

/**
 * Puts everything at the nearest place in its direction where it touches nothing, and where neither it nor its branch is
 * in the way of another one. It gives up when that is not better than `limit`.
 */
function placed(
  topic: Topic,
  all: (Way & Room)[],
  order: (typeof ORDERS)[number],
  scale: number,
  limit: number,
  slice?: Slice,
) {
  const ways = all.map((way) => ({ ...way }))
  const open = order(ways.filter(({ far }) => far))
  const price = (far: number) => (SHORT * far) / open.length
  /** At least so far go those that have no place yet. */
  let rest = open.reduce((sum, { from }) => sum + from, 0)
  if (price(rest) > limit) return null
  const taken = new Taken()
  const discs: Disc[] = [{ ...MIDDLE, r: HUB * scale }]
  const add = (some: Disc[]) => {
    taken.add(some)
    discs.push(...some)
  }
  taken.add(discs)
  for (const { shape, turn, far } of ways) {
    if (far) continue
    const fan = turnedBy(shape.discs, turn)
    if (slice && !fan.every((disc) => isInside(disc, slice))) return null
    add(fan)
  }
  const branches = slice ? [{ c: -1, s: 0, far: slice.trunk }] : []
  let cost = reachOf(discs, slice)
  let sum = 0
  for (const way of open) {
    const own = turnedBy(way.shape.discs, way.turn)
    rest -= way.from
    for (const { turn, far } of open) {
      const aside = way.turn - turn
      if (far < Infinity || !aside || abs(aside) > PI / 2) continue
      const [c, s, side] = [cos(turn), sin(turn), Math.sign(aside)]
      for (const { x, y, r } of own) keep(way, side * (y * c - x * s) - r - AIR, side * sin(aside))
    }
    let last = 0
    const isHit = ({ x, y, r }: Disc, by: Point) => {
      const [dx, dy] = [x + by.x, y + by.y]
      for (const { c, s, far } of branches) {
        const along = dx * c + dy * s
        if (along > 0 && along < far && abs(dx * s - dy * c) < r + AIR) return true
      }
      return taken.at(dx, dy, r + AIR)
    }
    let { from } = way
    for (; from < way.to; from += from < 500 ? 8 : 20) {
      if (cost + price(sum + from + rest) > limit) return null
      const by = ahead(way.turn, from)
      // What was in the way last time is looked at first.
      if (isHit(own[last], by)) continue
      const hit = own.findIndex((disc) => isHit(disc, by))
      if (hit < 0) break
      last = hit
    }
    if (from >= way.to) return null
    way.far = from
    sum += from
    const there = turnedBy(way.shape.discs, way.turn, ahead(way.turn, from))
    add(there)
    branches.push({ c: cos(way.turn), s: sin(way.turn), far: from })
    cost = max(cost, reachOf(there, slice))
    if (cost + price(sum + rest) > limit) return null
  }
  return { ways, cost: cost + price(sum) + (slice ? NAMED * nameless(topic, ways, slice) : sideOf(discs)) }
}

/** The best way to spread out what grows from a topic, or none if nothing is better than `limit`. */
function spreadOut(topic: Topic, inner: Shape[], scale: number, limit = Infinity, slice?: Slice) {
  let best: Spread | null = null
  for (const spread of SPREADS) {
    const ways = waysOf(topic, inner, spread)?.map((way) => roomFor(way, scale, slice))
    for (const order of ways ? ORDERS : []) {
      const least: number = best?.cost ?? limit
      const one = placed(topic, ways!, order, scale, least, slice)
      if (one && one.cost < least) best = one
    }
  }
  return best as Spread | null
}

/** All of it in one shape. */
function shapeWith({ id }: Topic, ways: Way[]): Shape {
  const whole: Shape = { discs: [{ ...MIDDLE, r: HUB }], spots: [[id, MIDDLE]] }
  for (const { shape, turn, far } of ways) {
    const by = ahead(turn, far)
    const [c, s] = [cos(turn), sin(turn)]
    whole.discs.push(...turnedBy(shape.discs, turn, by), ...branchOf(turn, far))
    for (const [id, { x, y }] of shape.spots)
      whole.spots.push([id, { x: x * c - y * s + by.x, y: x * s + y * c + by.y }])
  }
  return whole
}

const fanWays = (topic: Topic, most: number): Way[] => [
  { shape: fanOf(topic, degrees(most), true), name: "", side: 0, turn: 0, far: 0 },
]

/** A topic with all that grows from it. */
function shapeOf(topic: Topic, fan: number): Shape {
  if (!topic.topics.length) return shapeWith(topic, fanWays(topic, fan))
  const inner = topic.topics.map((one) => shapeOf(one, fan))
  return shapeWith(topic, spreadOut(topic, inner, 1)!.ways)
}

/** How far the longest branch goes before anything of its topic is there. */
const emptyIn = (ways: Way[]) =>
  max(...ways.map(({ shape, far }) => far && far + min(...shape.discs.map(({ x, r }) => x - r))))

/**
 * A section in its sector, and how far it stands from the person. The farther, the wider is its sector there, so somewhere
 * there is room for all of it, and no section has to put its topics far outside.
 */
function sectionOf(
  section: Topic,
  inner: Shape[],
  sector: Sector,
  scale: number,
  wide: number,
  others: number[],
  fan: number,
) {
  let best: Spread & { trunk: number } = { ways: [], cost: Infinity, trunk: 0 }
  const farthest = (wide < EVEN ? 3.2 : 1.5) * TRUNK * scale
  // Once the way there alone costs as much, nothing can be better.
  const goesOn = (trunk: number) => emptyIn(best.ways) > EMPTY * scale && trunk < best.cost
  for (let trunk = TRUNK * scale; best.cost === Infinity || trunk < farthest || goesOn(trunk); trunk *= 1.2) {
    const slice = { ...sector, trunk, wide, others }
    const keep = (one: Spread | null) => {
      if (one && one.cost + trunk * NEAR < best.cost) best = { ...one, cost: one.cost + trunk * NEAR, trunk }
    }
    if (inner.length) keep(spreadOut(section, inner, scale, best.cost - trunk * NEAR, slice))
    else
      for (const most of [fan, 180, 130, 90, 60, 36].filter((one) => one <= fan)) {
        const ways = fanWays(section, most)
        const { discs } = ways[0].shape
        if (discs.every((disc) => isInside(disc, slice)))
          keep({ ways, cost: reachOf(discs, slice) + NAMED * nameless(section, ways, slice) })
      }
  }
  return { ...shapeWith(section, best.ways), trunk: best.trunk }
}

// The sectors

const LEAST = degrees(28)
const MOST = degrees(160)

/** How much of the circle each section gets, and which way. They stay as near to their sides as the others let them. */
function sectorsOf(sections: { id: string; side: number; need: number }[]) {
  const all = [...sections].sort((a, b) => a.side - b.side)
  const circle = 2 * PI * 0.985
  const least = min(LEAST, circle / all.length / 1.5)
  const whole = all.reduce((sum, { need }) => sum + need, 0)
  const wides = all.map(({ need }) => min(MOST, least + ((circle - all.length * least) * need) / whole))
  const turns = all.map(({ side }) => side)
  const last = all.length - 1
  for (let round = 0; last > 0 && round < 600; round++)
    all.forEach((_, i) => {
      const j = i === last ? 0 : i + 1
      const gap = turns[j] - turns[i] + (j ? 0 : 2 * PI)
      const over = (wides[i] + wides[j]) / 2 - gap
      if (over <= 0) return
      // The large ones move less.
      const part = wides[j] / (wides[i] + wides[j])
      turns[i] -= over * part
      turns[j] += over * (1 - part)
    })
  // What is still missing after that is next to nothing.
  const fits = all.map((_, i) => {
    const j = i === last ? 0 : i + 1
    return last ? (turns[j] - turns[i] + (j ? 0 : 2 * PI)) / ((wides[i] + wides[j]) / 2) : 1
  })
  const part = min(1, ...fits)
  return new Map(
    all.map(({ id }, i): [string, Sector] => [id, { turn: turns[i], half: (wides[i] * part) / 2 }]),
  )
}

/** `sectors` and `scale` stay as long as somebody looks at the map. They were made for so many memories. */
export type Layout = { places: Places; sectors: Map<string, Sector>; scale: number; count: number }

/**
 * `wide`: more than 1 for a wide window, less for a high one. `before`: how everything stood until now. Whoever looks at
 * the map sees only the section move that got something new. `fan`: how wide that of each topic may be.
 */
export function layoutOf({ root }: Tree, wide = WIDE, before?: Layout, fan = ROUND): Layout {
  const between = [...BETWEEN]
  const sections = root.topics.map((section) => {
    const { id, name, since, leaves } = section
    const side = SIDES.get(name.toLowerCase()) ?? degrees(between.shift() ?? since % 360)
    const inner = section.topics.map((topic) => shapeOf(topic, fan))
    const areas = inner.map((shape) => (sideOf(shape.discs) + 10) ** 2)
    const area = areas.reduce((a, b) => a + b, 900 + 300 * stepOf(leaves.length))
    // In steps, so that one more in a section hardly ever moves the others.
    const need = 1.3 ** Math.round(Math.log(area ** 0.75) / Math.log(1.3))
    return { section, id, side, inner, need }
  })
  const isKept = before && root.count < 2 * before.count && sections.every(({ id }) => before.sectors.has(id))
  const count = isKept ? before.count : root.count
  const scale = isKept ? before.scale : max(1, (TRUNK_PART * sqrt(stepOf(count))) / TRUNK)
  const sectors = isKept ? before.sectors : sectorsOf(sections)
  const spots: [string, Point][] = [[root.id, MIDDLE]]
  for (const { section, id, inner } of sections) {
    const sector = sectors.get(id)!
    const others = [...sectors].flatMap(([other, { turn }]) => (other === id ? [] : [turn]))
    const { spots: own, trunk } = sectionOf(section, inner, sector, scale, wide, others, fan)
    const [c, s] = [cos(sector.turn), sin(sector.turn)]
    for (const [id, { x, y }] of own)
      spots.push([id, { x: (x + trunk) * c - y * s, y: (x + trunk) * s + y * c }])
  }
  const [stretch, flatten] = [sqrt(wide), 1 / sqrt(wide)]
  const places = new Map(spots.map(([id, { x, y }]) => [id, { x: x * stretch, y: y * flatten }]))
  return { places, sectors, scale, count }
}
