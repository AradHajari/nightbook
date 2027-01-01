// Where everything stands on the whole map. A topic with all that grows from it is one shape, and each shape takes the
// nearest free place around the one it grows from, the oldest first. Nothing here is by chance, and the rooms for memories
// come in steps, so a new memory hardly ever moves the others.

import { UNSORTED } from "./colours"
import type { Topic, Tree } from "./tree"

export type Point = { x: number; y: number }
export type Places = Map<string, Point>

type Disc = Point & { r: number }
/** A topic with all that grows from it. It stands at 0, 0 and grows to the right. */
type Shape = { discs: Disc[]; spots: [string, Point][] }

const { PI, abs, atan2, cos, hypot, max, min, sin, sqrt } = Math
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

/** How much wider than high the map is: most windows are wide, and phones are high. */
export const WIDE = 1.32
export const HIGH = 0.6

/** The rooms for memories around a topic come in steps, so that one more hardly ever needs a larger one. */
const STEPS = [
  1, 3, 5, 8, 12, 18, 26, 36, 48, 64, 84, 110, 150, 200, 280, 400, 600, 900, 1400, 2200, 3500, 5000,
]
const stepOf = (count: number) => STEPS.find((step) => step >= count) ?? count

/** Between two memories, and from a topic to the first row of them. */
const GAP = 23
const FIRST = 43
const ROW = 21

type Seat = { turn: number; far: number }
const seatings = new Map<string, { seats: Seat[]; reach: number }>()
/** So wide they sit at most, by themselves and beside topics. */
const ALONE = degrees(236)
const BESIDE = degrees(84)

/** How far to the side a row has to go, so that nobody sits right behind another one: the branch would go through them. */
function between(row: number[], front: number[]) {
  if (front.length < 2) return 0
  const step = front[1] - front[0]
  const space = (aside: number) => min(...row.flatMap((a) => front.map((b) => abs(a + aside - b))))
  return [0, 0.25, 0.5, 0.75]
    .map((part) => part * step)
    .reduce((a, b) => (space(b) > space(a) + 1e-6 ? b : a))
}

/** The seats around a topic, in rows like those of a theatre, the middle ones first. */
function seating(count: number, most: number) {
  const key = `${count} ${most}`
  const known = seatings.get(key)
  if (known) return known
  const spread = count === 1 ? 0 : min(most, degrees(44 + 21 * count))
  const seats: Seat[] = []
  let far = FIRST
  let front: number[] = []
  for (let row = 0; seats.length < count; row++, far += ROW) {
    const room = max(1, Math.floor((spread * far) / GAP) + 1)
    const here = min(room, count - seats.length)
    const width = here === room ? spread : ((here - 1) * GAP) / far
    const turns = Array.from({ length: here }, (_, i) => (here === 1 ? 0 : (i / (here - 1) - 0.5) * width))
    const aside = between(turns, front)
    front = turns.map((turn) => turn + aside)
    front.forEach((turn, i) => seats.push({ turn, far: far + (i % 2 && row === 0 && count > 3 ? 7 : 0) }))
  }
  seats.sort((a, b) => abs(a.turn) - abs(b.turn) || a.far - b.far || a.turn - b.turn)
  const made = { seats, reach: max(...seats.map((seat) => seat.far)) }
  seatings.set(key, made)
  return made
}

/** The round room that these seats need, and how far its middle is from the topic. */
function roomOf(count: number, most: number) {
  const { seats, reach } = seating(count, most)
  if (count === 1) return { r: 13, far: FIRST }
  const back = min(...seats.map(({ turn, far }) => cos(turn) * far))
  const side = max(...seats.map(({ turn, far }) => sin(abs(turn)) * far))
  const far = (reach + back) / 2
  return { r: max((reach - back) / 2, side) + 11, far }
}

/** Room for the dot of a topic, and for some of its name. */
const HUB = 20
/** From a topic to one that grows from it, and from the person to a section, at least. */
const BRANCH = 80
const TRUNK = 122
/** A large map is seen from farther away. The middle of it grows, so that the sections do not touch each other there. */
const TRUNK_PART = 4.6
const YOU = 44
/** Between two things that do not belong together. */
const AIR = 6

const MIDDLE: Point = { x: 0, y: 0 }

const CELL = 60

/** What is taken already, found quickly by where it is. */
class Taken {
  /** Each thing is in every cell that it touches. */
  private cells = new Map<number, Disc[]>()
  private last = 0

  add(discs: Disc[]) {
    for (const disc of discs) {
      const [left, right] = [Math.floor((disc.x - disc.r) / CELL), Math.floor((disc.x + disc.r) / CELL)]
      const [top, bottom] = [Math.floor((disc.y - disc.r) / CELL), Math.floor((disc.y + disc.r) / CELL)]
      for (let i = left; i <= right; i++)
        for (let j = top; j <= bottom; j++) {
          const there = this.cells.get(i * 100_003 + j)
          if (there) there.push(disc)
          else this.cells.set(i * 100_003 + j, [disc])
        }
    }
  }

  at(x: number, y: number, r: number) {
    const right = Math.floor((x + r) / CELL)
    const bottom = Math.floor((y + r) / CELL)
    for (let i = Math.floor((x - r) / CELL); i <= right; i++)
      for (let j = Math.floor((y - r) / CELL); j <= bottom; j++) {
        const there = this.cells.get(i * 100_003 + j)
        if (!there) continue
        for (const disc of there) {
          const dx = disc.x - x
          const dy = disc.y - y
          const near = disc.r + r
          if (dx * dx + dy * dy < near * near) return disc
        }
      }
    return null
  }

  /** How many parts of this shape would lie on something. */
  under(discs: Disc[], turn: number, by: Point) {
    const [c, s] = [cos(turn), sin(turn)]
    return discs.filter(({ x, y, r }) => this.at(x * c - y * s + by.x, x * s + y * c + by.y, r)).length
  }

  /** Whether nothing of this shape would lie on something. What was in the way last time is looked at first. */
  isFree(discs: Disc[], turn: number, by: Point) {
    const [c, s] = [cos(turn), sin(turn)]
    const isHit = ({ x, y, r }: Disc) => this.at(x * c - y * s + by.x, x * s + y * c + by.y, r + AIR)
    if (isHit(discs[this.last % discs.length])) return false
    const hit = discs.findIndex(isHit)
    if (hit >= 0) this.last = hit
    return hit < 0
  }
}

/** One direction from the middle, and how many things a straight branch that way goes through. */
class Ray {
  private at = HUB * 2
  private through: Disc | null = null
  private crossed = 0
  readonly bend: number
  readonly turn: number
  private taken: Taken

  constructor(taken: Taken, main: number, bend: number) {
    this.taken = taken
    this.bend = bend
    this.turn = main + degrees(bend)
  }

  /** `far` only ever grows, so nothing is counted twice. */
  crossings(far: number) {
    const [c, s] = [cos(this.turn), sin(this.turn)]
    for (; this.at < far - HUB; this.at += 14) {
      const disc = this.taken.at(c * this.at, s * this.at, 1)
      if (disc && disc !== this.through) this.crossed++
      if (disc) this.through = disc
    }
    return this.crossed
  }
}

const ahead = (turn: number, far: number): Point => ({ x: cos(turn) * far, y: sin(turn) * far })

/** The same shape somewhere else. */
function moved({ discs, spots }: Shape, turn: number, by: Point): Shape {
  const [c, s] = [cos(turn), sin(turn)]
  const go = ({ x, y }: Point) => ({ x: x * c - y * s + by.x, y: x * s + y * c + by.y })
  return {
    discs: discs.map((disc) => ({ ...go(disc), r: disc.r })),
    spots: spots.map(([id, at]) => [id, go(at)]),
  }
}

/** The memories of a topic by themselves. */
function fanOf(topic: Topic): Shape {
  const size = stepOf(topic.leaves.length)
  const most = topic.topics.length ? BESIDE : ALONE
  const { seats } = seating(size, most)
  const { r, far } = roomOf(size, most)
  const spots = topic.leaves.map(({ id }, i): [string, Point] => {
    const sway = ((i * 7) % 5) - 2
    return [id, ahead(seats[i].turn, seats[i].far + sway)]
  })
  return { discs: [{ x: far, y: 0, r }], spots }
}

/** What grew already, and the branches to that. */
type Grown = { taken: Taken; branches: Taken }

/** A branch to so far away, as a row of small things. */
const branchOf = (turn: number, far: number) =>
  Array.from({ length: Math.floor((far - HUB) / 14) }, (_, i) => ({ ...ahead(turn, HUB + i * 14), r: 4 }))

/** To both sides by turns. A large shape does not need the small steps. */
const bends = (step: number) =>
  Array.from({ length: 2 * Math.floor(125 / step) + 1 }, (_, i) => (i % 2 ? 1 : -1) * Math.ceil(i / 2) * step)
const [FINE, COARSE] = [bends(5), bends(10)]
/** A place farther away is worth it when nothing is in the way there, when it is not on the branch of another one, and
 * when it is less to the side. */
const CROSSING = 230
const ON_BRANCH = 90
const BEND = 0.8
/** The sections stay at their sides, so that a person knows where to look. */
const BEND_SIDE = 2.6

/** Finds the nearest free place for something that grows from the middle, in its direction if possible. */
function seek(
  { discs }: Shape,
  { taken, branches }: Grown,
  least: number,
  main: number,
  most: number,
  dear = BEND,
) {
  let best = { cost: Infinity, turn: main, far: least }
  const isLarge = discs.length > 6
  const rays = (isLarge ? COARSE : FINE)
    .filter((bend) => abs(bend) <= most)
    .map((bend) => new Ray(taken, main, bend))
  for (let far = least; far < best.cost && far < 30_000; far += (isLarge ? 18 : 12) * (far < 500 ? 1 : 2)) {
    for (const ray of rays) {
      // Near the middle the small steps are too small to matter.
      if (far < 160 && ray.bend % 10) continue
      const cost = far + abs(ray.bend) * dear
      if (cost >= best.cost) continue
      let all = cost + CROSSING * ray.crossings(far)
      const at = ahead(ray.turn, far)
      if (all >= best.cost || !taken.isFree(discs, ray.turn, at)) continue
      all += ON_BRANCH * min(3, branches.under(discs, ray.turn, at))
      if (all >= best.cost) continue
      best = { cost: all, turn: ray.turn, far }
    }
  }
  return best
}

/** A topic with all that grows from it, the oldest first: a new one moves none of the others. */
function shapeOf(topic: Topic, most: number, scale = 1): Shape {
  const hub: Disc = { ...MIDDLE, r: HUB * scale }
  const all: Shape = { discs: [hub], spots: [[topic.id, MIDDLE]] }
  const taken = new Taken()
  const branches = new Taken()
  taken.add([hub])
  const add = (shape: Shape) => {
    taken.add(shape.discs)
    all.discs.push(...shape.discs)
    all.spots.push(...shape.spots)
  }
  // Its own memories stand straight ahead, or beside its topics.
  if (topic.leaves.length) add(fanOf(topic))
  for (const one of topic.topics) {
    const shape = shapeOf(one, 110)
    const { turn, far } = seek(shape, { taken, branches }, BRANCH * scale, 0, most)
    add(moved(shape, turn, ahead(turn, far)))
    branches.add(branchOf(turn, far))
  }
  return all
}

/** `widths` says how many degrees each section may take to each side. */
export type Layout = { places: Places; widths: Map<string, number> }

/**
 * `wide`: more than 1 for a wide window, less for a high one. `before`: how everything stood until now. Whoever looks at
 * the map sees only the section move that got something new, and only if it has no room where it is.
 */
export function layoutOf({ root }: Tree, wide = WIDE, before?: Layout): Layout {
  const [stretch, flatten] = [sqrt(wide), 1 / sqrt(wide)]
  const spots: [string, Point][] = [[root.id, MIDDLE]]
  const taken = new Taken()
  const branches = new Taken()
  taken.add([{ ...MIDDLE, r: YOU }])
  const scale = max(1, (TRUNK_PART * sqrt(stepOf(root.count))) / TRUNK)
  const weight = ({ count, topics }: Topic) => (stepOf(count) + 6 * stepOf(topics.length || 1)) ** 0.6
  const whole = root.topics.reduce((sum, section) => sum + weight(section), 0)
  const widths = new Map(before?.widths)
  const between = [...BETWEEN]
  // The large ones first, because they need the room near the middle most.
  const sections = [...root.topics]
    .sort((a, b) => weight(b) - weight(a))
    .map((section) => {
      const { id, name, since } = section
      const side = SIDES.get(name.toLowerCase()) ?? degrees(between.shift() ?? since % 360)
      const width = widths.get(id) ?? min(110, max(40, (180 * weight(section)) / whole + 20))
      widths.set(id, width)
      const shape = shapeOf(section, width, scale)
      const at = before?.places.get(id)
      const news = at ? shape.spots.filter(([id]) => !before!.places.has(id)).length : Infinity
      return { shape, side, news, old: at && { x: at.x / stretch, y: at.y / flatten } }
    })
  // Those with nothing new keep their places.
  if (before) sections.sort((a, b) => (a.news === b.news ? 0 : a.news - b.news))
  for (const { shape, side, old } of sections) {
    let [turn, far] = old ? [atan2(old.y, old.x), hypot(old.x, old.y)] : [side, 0]
    if (!old || !taken.isFree(shape.discs, turn, old))
      ({ turn, far } = seek(shape, { taken, branches }, TRUNK * scale, turn, old ? 40 : 122, BEND_SIDE))
    const there = moved(shape, turn, ahead(turn, far))
    taken.add(there.discs)
    branches.add(branchOf(turn, far))
    spots.push(...there.spots)
  }
  const places = new Map(spots.map(([id, { x, y }]) => [id, { x: x * stretch, y: y * flatten }]))
  return { places, widths }
}
