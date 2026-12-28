import { alongside, crosses, Crowd, distance, grow, inside, overlap, type Box, type Line } from "./boxes"

/** The last four are above or below, but not in the middle. */
const SIDES = [
  "right",
  "left",
  "below",
  "above",
  "right-below",
  "right-above",
  "left-below",
  "left-above",
  "below-left",
  "below-right",
  "above-left",
  "above-right",
] as const
export type Side = (typeof SIDES)[number]

/** A name that wants to stand beside its star. */
export type Wish = {
  id: string
  x: number
  y: number
  r: number
  w: number
  h: number
  kind: Kind
  /** How large it is when it is written shorter, for one that finds no room for more. */
  shorter?: { w: number; h: number }[]
  /** From this form on it says no more than the name of another star. */
  vague?: number
}
/**
 * What is chosen or pointed at has its name before all others, and then each large star. A note that waits or was found
 * has one where that leaves room for it, first the notes that disagree, because one of them alone says nothing. A calm note
 * has one where nothing has to move for it.
 */
export type Kind = "calm" | "found" | "waits" | "disagrees" | "large" | "chosen"
/** `kept`: it is never hidden under a name. Of the others that goes for those that have a name. */
export type Dot = { id: string; x: number; y: number; r: number; kept: boolean }
/** `isPair`: it joins two notes that disagree. */
export type Thread = Line & { from: string; to: string; isPair?: boolean }
/**
 * Where a name stands: on which side of its star, how much `farther` than right beside it, and over what. In its `form`
 * 0 it is written as long as it can be, and then shorter.
 */
export type Place = { side: Side; farther: number; over: number; form: number }
/** When it stands farther away, a line leads to it. */
export type Label = Box & Place & { id: string }

/** Between a star and its name. */
export const GAP = 6
/** A name keeps so far away from other stars that nobody takes it for theirs. */
const CLEAR = GAP + 3
const BETWEEN = { x: 8, y: 3 }

/** Where a side is from the star, and which part of the name is left of it above and below. */
const WAYS: Record<Side, { across: number; down: number; part: number }> = {
  right: { across: 1, down: 0, part: 0 },
  left: { across: -1, down: 0, part: 1 },
  below: { across: 0, down: 1, part: 0.5 },
  above: { across: 0, down: -1, part: 0.5 },
  "right-below": { across: 1, down: 1, part: 0 },
  "right-above": { across: 1, down: -1, part: 0 },
  "left-below": { across: -1, down: 1, part: 1 },
  "left-above": { across: -1, down: -1, part: 1 },
  "below-left": { across: 0, down: 1, part: 0.8 },
  "below-right": { across: 0, down: 1, part: 0.2 },
  "above-left": { across: 0, down: -1, part: 0.8 },
  "above-right": { across: 0, down: -1, part: 0.2 },
}

function beside({ x, y, r }: Wish, w: number, h: number, side: Side, farther: number, area: Box): Box {
  const { across, down, part } = WAYS[side]
  const gap = r + GAP + farther
  if (!down) return { x: x + across * gap - w * part, y: y - h / 2, w, h }
  if (!across) {
    // At the edge it moves in as far as it has to.
    const start = Math.max(area.x, Math.min(x - w * part, area.x + area.w - w))
    return { x: start, y: down > 0 ? y + gap - 3 : y - gap + 3 - h, w, h }
  }
  const slant = (r + farther) * 0.7 + 3
  return { x: x + across * slant - w * part, y: down > 0 ? y + slant : y - slant - h, w, h }
}

function boxOf(wish: Wish, side: Side, { farther, form }: Omit<Try, "over">, area: Box) {
  const { w, h } = wish.shorter?.[form - 1] ?? wish
  return beside(wish, w, h, side, farther, area)
}

/** A star that lies under the name of another one has none itself. */
const starOf = ({ x, y, r }: Wish) => grow({ x, y, w: 0, h: 0 }, r + 2)

export type Around = {
  dots: Dot[]
  threads: Thread[]
  /** Buttons over the map. */
  controls: Box[]
  /** Nothing is written outside of it. */
  area: Box
  /** So many names there are at most, unless more have to be there. */
  most: number
  /** The places of the last picture. A name stays on its side as long as it can. */
  before: ReadonlyMap<string, Place>
  /** The stars still stand where they did then, so each name keeps its whole place as long as nothing is in the way. */
  isSame: boolean
  /** Names keep their places now too, and there is no time to look for better ones. */
  isMoving: boolean
  /** How often a name that has to be there found no place. It chooses earlier now and in the next picture. */
  missed: Map<string, number>
}

/** What a name may lie over when it finds no better place. A line stops before it, and a small star under it is not drawn. */
const NOTHING = 0
const LINES = 1
const SMALL_STARS = 2
/** The line between two notes that disagree is strong, so a name lies on it only when nothing else is left. */
const PAIRS = 3
const ALL = [NOTHING, LINES, SMALL_STARS, PAIRS]
const NEVER = 9
const UNKNOWN = -1

type Try = Omit<Place, "side">
/** Farther away nobody would find the star of a name. */
const FARTHEST = 22
const DISTANCES = [0, 8, 15, FARTHEST]
/** From here on a line leads to it. */
const LINE = 12
const tries = (...over: number[]) =>
  over.flatMap((over) => DISTANCES.map((farther): Try => ({ farther, over, form: 0 })))
const FORMS = [0, 1, 2]
const orShorter = (tries: Try[]) => FORMS.flatMap((form) => tries.map((one): Try => ({ ...one, form })))
/** Where a name may stand, the best first. */
const PLACES: Record<Kind, Try[]> = {
  calm: tries(NOTHING),
  found: orShorter(tries(NOTHING, LINES, SMALL_STARS)),
  waits: orShorter(tries(NOTHING, LINES, SMALL_STARS)),
  disagrees: orShorter(tries(NOTHING, LINES, SMALL_STARS)),
  large: orShorter(tries(...ALL)),
  chosen: orShorter(tries(...ALL)),
}
/** How bad it is that a name is not there. */
const MISSING: Record<Kind, number> = {
  calm: 0,
  found: 20_000,
  waits: 30_000,
  disagrees: 90_000,
  large: 400_000,
  chosen: 900_000,
}
/** And that it is there, but says no more than another one. */
const VAGUE = 10_000
/** At rest so many names look for a better place, one after the other. */
const STEPS = 240
/** After so many that changed nothing for the better, the best picture until then is taken. */
const IN_VAIN = 90
/** What a place costs that lies over something, or has room for a shorter name only. */
const OVER = 40
const SHORTER = 30
/** What it costs to send another name away, which may find a new place. */
const SEND_AWAY = 0.5
/** For each name there is room for, so many calm ones are tried. */
const CHOICE = 4

/** What a name takes up: itself, and the line that leads to it. */
type Part = Box & { id: string }
type Found = { wish: Wish; label: Label; parts: Part[] }
/** Names that would have to leave, and what that costs, which has to stay under `most`. */
type Others = { ids: Set<string>; cost: number; most: number }

/**
 * Gives names a place, the first ones first. No name lies on another, on a star that matters or a button, or nearer to
 * another star than to its own. Where there is no such place there is no name.
 */
export function placeLabels(wishes: Wish[], around: Around): Label[] {
  const names = new Names(around)
  const { isMoving, isSame, before, most, missed } = around
  const last = wishes.findLastIndex(({ kind }) => kind !== "calm") + 1
  const needed = wishes.slice(0, last)
  // One that found no place looks for it earlier, but never before the one that is chosen.
  const rank = ({ id, kind }: Wish) => (kind === "chosen" ? Infinity : (missed.get(id) ?? 0))
  if (missed.size) needed.sort((a, b) => (rank(a) === rank(b) ? 0 : rank(b) - rank(a)))
  // Where nothing has moved, only a name that was there is worth it that others make room.
  const wanted = isSame ? needed.filter(({ id, kind }) => kind === "chosen" || before.has(id)) : needed
  names.expect(wanted)
  // A name that has to step aside takes the place of no other one.
  if (isSame) for (const wish of wishes) names.keep(wish)
  for (const wish of needed) names.place(wish)

  if (!isMoving) names.improve(wanted)
  for (const { id } of needed) if (!names.found.has(id)) names.miss(id)

  // The others fill the room that is left.
  for (const wish of wishes.slice(last, last + CHOICE * most)) {
    if (names.found.size >= most) break
    names.place(wish)
  }
  return names.labels()
}

class Names {
  readonly found = new Map<string, Found>()
  private readonly around: Around
  private readonly stars: Crowd<Dot>
  private readonly lines: Crowd<Thread>
  private readonly pairs: Crowd<Thread>
  private readonly parts: Crowd<Part>
  private readonly radius: ReadonlyMap<string, number>
  /** Notes that are to have a name too. Another one covers them only when it has to. */
  private expected: ReadonlyMap<string, Wish> = new Map()
  /** What was found out about the places of a name, for when it may lie over more. */
  private readonly known = new Int8Array(FORMS.length * (FARTHEST + 1) * SIDES.length)

  constructor(around: Around) {
    const { area, dots, threads } = around
    this.around = around
    this.stars = new Crowd(area)
    this.lines = new Crowd(area)
    this.pairs = new Crowd(area)
    this.parts = new Crowd(area)
    this.radius = new Map(dots.map(({ id, r }) => [id, r]))
    for (const dot of dots) this.stars.add(grow({ x: dot.x, y: dot.y, w: 0, h: 0 }, dot.r + CLEAR), dot)
    for (const line of threads)
      for (const box of alongside(line)) (line.isPair ? this.pairs : this.lines).add(box, line)
  }

  labels = () => [...this.found.values()].map(({ label }) => label)

  miss = (id: string) => this.around.missed.set(id, this.misses(id) + 1)
  private misses = (id: string) => this.around.missed.get(id) ?? 0

  expect(wishes: Wish[]) {
    this.expected = new Map(wishes.map((wish) => [wish.id, wish]))
  }

  /** Leaves a name where it was, if that is still free. */
  keep(wish: Wish) {
    const old = this.around.before.get(wish.id)
    if (!old || this.isCovered(wish)) return
    if (this.liesOver(wish, old.side, old, old.over) <= old.over) this.put(wish, old.side, old)
  }

  /** Gives a name the best place that is free. */
  place(wish: Wish) {
    if (this.around.isMoving) this.keep(wish)
    if (this.found.has(wish.id) || this.isCovered(wish)) return
    const old = this.around.before.get(wish.id)
    const sides = old ? [old.side, ...SIDES.filter((side) => side !== old.side)] : SIDES
    const most = wish.kind === "calm" ? NOTHING : PAIRS
    const { known } = this
    known.fill(UNKNOWN)
    for (const way of PLACES[wish.kind]) {
      if (way.form > (wish.shorter?.length ?? 0)) continue
      const from = (way.farther * FORMS.length + way.form) * SIDES.length
      for (let i = 0; i < sides.length; i++) {
        if (known[from + i] === UNKNOWN) known[from + i] = this.liesOver(wish, sides[i], way, most)
        if (known[from + i] <= way.over) return this.put(wish, sides[i], way)
      }
    }
  }

  /** First each gets a name that can, and only then one that says more than another. */
  improve(wishes: Wish[]) {
    this.search(wishes, false)
    if (wishes.some(this.isVague)) this.search(wishes, true)
  }

  /** Gives those that have no name a place, until all are well or it leads nowhere. */
  private search(wishes: Wish[], asksMore: boolean) {
    const bad = (wish: Wish) => (asksMore || !this.isVague(wish) ? this.badness(wish) : 0)
    const worth = () => wishes.reduce((sum, wish) => sum + bad(wish), 0)
    let [least, best] = [worth(), [...this.found.values()]]
    if (!least) return
    for (let i = 0, better = 0; least && i < STEPS && i - better < IN_VAIN; i++) {
      // Those that were helped before wait until the others had their turn.
      const need = (wish: Wish) => bad(wish) / (1 + this.misses(wish.id))
      const worst = wishes.reduce((one, other) => (need(other) > need(one) ? other : one))
      this.miss(worst.id)
      this.force(worst)
      const now = worth()
      if (now < least) [least, best, better] = [now, [...this.found.values()], i]
    }
    for (const id of [...this.found.keys()]) this.sendAway(id)
    for (const { wish, label } of best) this.put(wish, label.side, label)
  }

  private isVague = ({ id, vague = Infinity }: Wish) => (this.found.get(id)?.label.form ?? 0) >= vague
  private badness = (wish: Wish) =>
    !this.found.has(wish.id) ? MISSING[wish.kind] : this.isVague(wish) ? VAGUE : 0

  /** Puts a name where it is the least in the way. Those that stood there look for another place. */
  private force(wish: Wish) {
    let least = this.badness(wish) * (1 + this.misses(wish.id))
    let best: { side: Side; way: Try; others: Iterable<string> } | null = null
    const old = this.found.get(wish.id)?.label
    if (old) this.sendAway(wish.id)
    for (const farther of DISTANCES) {
      for (const form of FORMS.slice(0, 1 + (wish.shorter?.length ?? 0))) {
        for (const side of SIDES) {
          const start = farther + form * SHORTER + (form >= (wish.vague ?? Infinity) ? VAGUE : 0)
          if (start >= least) continue
          const others: Others = { ids: new Set(), cost: start, most: least }
          if (this.isCovered(wish, others)) continue
          const over = this.liesOver(wish, side, { farther, form }, PAIRS, others)
          const cost = others.cost + over * OVER
          if (over === NEVER || cost >= least) continue
          least = cost
          best = { side, way: { farther, form, over }, others: others.ids }
        }
      }
    }
    if (!best) return old && this.put(wish, old.side, old)
    const moved = [...best.others].flatMap((id) => (this.found.has(id) ? this.sendAway(id) : []))
    this.put(wish, best.side, best.way)
    for (const other of moved.sort((a, b) => this.weight(b) - this.weight(a))) this.place(other)
  }

  /** The more often it had no place, the harder it is to send away. */
  private weight = ({ id, kind }: Wish) => MISSING[kind] * (1 + this.misses(id))

  private put(wish: Wish, side: Side, { farther, over, form }: Try) {
    const { id } = wish
    const label: Label = {
      ...boxOf(wish, side, { farther, form }, this.around.area),
      id,
      side,
      farther,
      over,
      form,
    }
    const boxes = farther > LINE ? [label, ...alongside(leader(wish, label), 8)] : [label]
    const parts = boxes.map(({ x, y, w, h }): Part => ({ x, y, w, h, id }))
    for (const part of parts) this.parts.add(part, part)
    this.found.set(id, { wish, label, parts })
  }

  private sendAway(id: string) {
    const { wish, parts } = this.found.get(id)!
    for (const part of parts) this.parts.remove(part, part)
    this.found.delete(id)
    return wish
  }

  /** Whether other names are in the way. With `others` they may leave, as long as that does not cost too much. */
  private isTaken(box: Box, others?: Others) {
    return this.parts.some(box, (part) => {
      if (!overlap(box, part)) return false
      return !others || !this.mayGo(this.found.get(part.id)!.wish, others)
    })
  }

  /** Whether another name lies over the star of this one, or is so near that the star would seem to be its own. */
  private isCovered(wish: Wish, others?: Others) {
    // While everything moves there is time only for what lies over it.
    if (this.around.isMoving) return this.isTaken(starOf(wish), others)
    const { id, x, y } = wish
    const r = this.radius.get(id) ?? wish.r
    return this.parts.some(grow({ x, y, w: 0, h: 0 }, r + FARTHEST), (part) => {
      if (part.id === id) return false
      const { wish: other, label } = this.found.get(part.id)!
      const isNear = distance(label, x, y) - r < clearance(other, label)
      return (isNear || overlap(starOf(wish), part)) && (!others || !this.mayGo(other, others))
    })
  }

  private mayGo(wish: Wish, others: Others) {
    if (!others.ids.has(wish.id)) {
      others.ids.add(wish.id)
      others.cost += this.weight(wish) * SEND_AWAY
    }
    return others.cost < others.most
  }

  /** A line to a name goes neither through another name nor through a star that matters. */
  private isBlocked(wish: Wish, part: Box, others?: Others) {
    const isHere = (dot: Dot) =>
      (dot.kept || this.found.has(dot.id)) && dot.id !== wish.id && distance(part, dot.x, dot.y) < dot.r
    return this.isTaken(part, others) || this.stars.some(part, isHere)
  }

  /** The least that a name in this place lies over. Whether that is more than `most` is all that is asked. */
  private liesOver(wish: Wish, side: Side, way: Omit<Try, "over">, most: number, others?: Others) {
    const { area, controls } = this.around
    const box = boxOf(wish, side, way, area)
    const isFar = way.farther > LINE
    if (!inside(box, area) || controls.some((control) => overlap(grow(box, 4), control))) return NEVER
    if (this.isTaken(grow(box, BETWEEN.x, BETWEEN.y), others)) return NEVER
    const clear = clearance(wish, { ...box, ...way })
    let over = NOTHING
    const isHidden = (dot: Dot) => {
      if (dot.id === wish.id) return false
      const far = distance(box, dot.x, dot.y) - dot.r
      if (far >= clear) return false
      over = SMALL_STARS
      if (most < SMALL_STARS) return true
      // A line shows whose name it is, and what is chosen has a ring too.
      if (dot.kept) return wish.kind !== "chosen" || far < CLEAR
      const note = this.found.get(dot.id)?.wish ?? this.expected.get(dot.id)
      return note !== undefined && (!others || !this.mayGo(note, others))
    }
    if (this.stars.some(clear > CLEAR ? grow(box, clear - CLEAR) : box, isHidden)) return NEVER
    if (this.pairs.some(box, (line) => crosses(line, box))) over = PAIRS
    else if (!over && this.lines.some(box, (line) => line.to !== wish.id && crosses(line, box))) over = LINES
    if (over > most) return NEVER
    const isBlocked = (part: Box) => this.isBlocked(wish, grow(part, 2), others)
    return isFar && alongside(leader(wish, box), 8).some(isBlocked) ? NEVER : over
  }
}

/** Every other star is at least so far from a name. The farther it is from its own, the farther are they. */
const clearance = ({ x, y, r }: Wish, name: Box & Pick<Place, "farther">) =>
  name.farther ? Math.max(CLEAR, distance(name, x, y) - r) : CLEAR

export const hasLine = ({ farther }: Place) => farther > LINE

/** The line from a star to a name that stands farther away. */
export function leader({ x, y, r }: Pick<Wish, "x" | "y" | "r">, box: Box): Line {
  const [bx, by] = [Math.max(box.x, Math.min(box.x + box.w, x)), Math.max(box.y, Math.min(box.y + box.h, y))]
  const far = Math.hypot(bx - x, by - y)
  const [start, end] = [(r + 2) / far, 1 - 3 / far]
  return {
    ax: x + (bx - x) * start,
    ay: y + (by - y) * start,
    bx: x + (bx - x) * end,
    by: y + (by - y) * end,
  }
}
