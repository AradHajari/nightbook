// What everything on the map is called, how large that is written, and who gets the room for it first.

import { onScreen } from "./camera"
import { mix, type Rgb } from "./ink"
import { PIECE, placeNames, type Piece, type Placed, type Wish } from "./labels"
import type { Point } from "./layout"
import { curveOf, fontOf, pointOn, sizeOf, type Name } from "./paint"
import { hasRows } from "./rows"
import { isThere, radiusOf, towards, turned, wordOf, type Scene, type Spot } from "./scene"
import { BODY, linesOf, readsFromRight, TITLE } from "./text"
import { isIn, type Node } from "./tree"

const { max, min, sqrt, hypot, round } = Math

/** From here on the memories say what they are called, if there is room. */
const NAMED = 1.05
/** So few always do. */
const FEW = 14
/** The most memories that a search names on the whole map. */
const MOST_FOUND = 40
/** In rows there is room for a ring between a dot and its name. */
const ROW_GAP = 9
const LINES = { section: 260, topic: 160, leaf: 190 }

const half = (n: number) => round(n * 2) / 2

/** How large a name is written. Those of sections and topics grow a little as one comes nearer. */
function sizeFor(node: Node, { open, grown, aimed: { k } }: Scene) {
  if (node === open) return half(17 * grown)
  const inRows =
    open !== null && hasRows(open) && (isIn(node, open) || (node.kind === "topic" && isIn(open, node)))
  if (inRows) return half(14 * grown)
  if (node.kind === "leaf") return 13
  if (node.depth === 1) return half(min(20, max(14.5, 12.5 + 7 * sqrt(k))))
  return half(min(14.5, max(12, 10.5 + 3 * sqrt(k))))
}

function colourFor(node: Node, colour: Rgb, { open, rows, ink, look }: Scene): Rgb {
  if (look.moving === node.id) return ink.text
  if (node.kind === "topic") return node.depth === 1 || node === open ? colour : mix(colour, ink.text, 0.28)
  const { chosen, lit } = look
  if (node.id === chosen) return mix(ink.ground, ink.text, 0.94)
  const isMeant = rows !== null || lit?.has(node.id)
  return mix(ink.ground, ink.text, !isMeant ? 0.78 : chosen ? 0.8 : 0.94)
}

/** `room`: how wide it may be. */
export function nameOf(scene: Scene, node: Node, room?: number): Name {
  const { open, byId, pointed } = scene
  const isTopic = node.kind === "topic"
  const isSection = isTopic && node.depth === 1
  const text = isTopic ? node.name : node.note.title
  const isCounted = isTopic && node.up && (open ? isIn(node, open) && node !== open : node === pointed?.node)
  const size = sizeFor(node, scene)
  const name: Name = {
    lines: [text],
    count: isCounted ? node.count.toLocaleString("en") : "",
    weight: !isTopic ? 440 : isSection || node === open ? 620 : 560,
    family: isTopic ? TITLE : BODY,
    size,
    line: round(size * 1.32),
    colour: colourFor(node, byId.get(node.id)!.colour, scene),
    fromRight: readsFromRight(text),
  }
  const most = room ?? LINES[isSection ? "section" : node.kind]
  if (most !== Infinity) name.lines = linesOf(text, fontOf(name), most)
  return name
}

/** Who gets its room first, or null for those that stay without a name. */
function rankOf({ node, id, wanted }: Spot, { look, open, rows, aimed, tree }: Scene, found: string[]) {
  const { lit, chosen, best } = look
  const isSection = node.kind === "topic" && node.depth === 1
  if (wanted < 0.2 && !(lit && isSection)) return null
  if (id === chosen || id === best || node === open) return 0
  if (rows?.rows.has(id)) return 1
  if (rows?.above.has(id) || rows?.below.has(id)) return 2
  if (isSection) return 3 - node.count / 1e5
  if (node.kind === "topic") return 5 + node.depth - node.count / 1e5
  const nth = found.indexOf(id)
  if (nth >= 0) return 4 + nth / 100
  if (aimed.k < NAMED && (lit || tree.leaves.length > FEW)) return null
  return 10 - node.note.strength
}

type Asked = Wish & { rank: number; name: Name }

function wishesOf(scene: Scene, on: (at: Point) => Point) {
  const { open, rows, size, aimed } = scene
  const { lit } = scene.look
  const found = lit ? [...lit].slice(0, MOST_FOUND) : []
  const wishes: Asked[] = []
  for (const spot of scene.spots) {
    const { node, id } = spot
    if (!node.up || !isThere(scene, spot)) continue
    const at = on(spot.to)
    if (at.x < -40 || at.y < -40 || at.x > size.w + 40 || at.y > size.h + 40) continue
    const rank = rankOf(spot, scene, found)
    if (rank === null) continue
    const row = rows?.rows.get(id)
    const name = nameOf(scene, node, row?.lines.length === 1 ? Infinity : undefined)
    if (row) name.lines = row.lines
    const wish: Asked = {
      rank,
      name,
      dot: { id, ...at, r: radiusOf(node, aimed.k) },
      size: sizeOf(name),
      must: node.kind === "topic" && node.depth === 1,
      clear: node.kind === "leaf" && !lit && scene.tree.leaves.length > FEW,
    }
    if (row) Object.assign(wish, { side: row.side > 0 ? "right" : "left", gap: ROW_GAP * scene.grown })
    else if (rows && node === open) wish.side = "below"
    else if (rows?.above.has(id) || rows?.below.has(id)) wish.side = "right"
    wishes.push(wish)
  }
  return wishes.sort((a, b) => a.rank - b.rank)
}

/** All branches that names may cross, in pieces. */
function piecesOf({ rows, aimed: { k }, size, spots }: Scene, on: (at: Point) => Point): Piece[] {
  if (rows) return []
  const ends = new Map<Spot, { at: Point; ahead: Point }>()
  const pieces: Piece[] = []
  for (const spot of spots) {
    const { node } = spot
    const at = on(spot.to)
    const up = spot.up && ends.get(spot.up)
    const ahead = up ? towards(up.at, at) : { x: 0, y: 0 }
    if (node.kind === "topic") ends.set(spot, { at, ahead })
    // From afar those of the memories are so short that they never matter.
    if (!up || spot.wanted < 0.25 || (node.kind === "leaf" && k < 0.5)) continue
    const curve = curveOf(up.at, at, spot.up!.up ? turned(up.ahead, ahead) : ahead, 0)
    const r = node.kind === "leaf" ? 0 : node.depth === 1 ? 3 : 1
    const steps = Math.ceil(hypot(at.x - up.at.x, at.y - up.at.y) / PIECE)
    for (let i = 1; i < steps; i++) {
      const { x, y } = pointOn(curve, i / steps)
      if (x > 0 && y > 0 && x < size.w && y < size.h) pieces.push({ id: spot.id, x, y, r })
    }
  }
  return pieces
}

/**
 * Gives everything its name, where it will stand when the map is still again. So no name jumps on the way there. A name
 * keeps its side if it can, unless `areNew`.
 */
export function nameAll(scene: Scene, areNew: boolean) {
  const { spots, byId, size, aimed, tree } = scene
  const on = (at: Point) => onScreen(aimed, size, at)
  const wishes = wishesOf(scene, on)
  const dots = spots
    .filter((spot) => (spot.wanted > 0.25 || !spot.node.up) && isThere(scene, spot))
    .map(({ id, node, to, up }) => ({
      id,
      ...on(to),
      r: radiusOf(node, aimed.k),
      of: node.kind === "leaf" ? up!.id : undefined,
    }))
    .filter(({ x, y }) => x > -50 && y > -50 && x < size.w + 50 && y < size.h + 50)
  const covered = [...scene.covered, wordOf(on(byId.get(tree.root.id)!.to))]
  const placed = placeNames(wishes, { size, dots, branches: piecesOf(scene, on), covered }, (id) =>
    areNew ? undefined : byId.get(id)?.said?.placed.side,
  )
  const names = new Map(wishes.map(({ dot, name }) => [dot.id, name]))
  for (const spot of spots) {
    const at = placed.get(spot.id)
    spot.name = at?.box ?? null
    if (!at) continue
    const name = names.get(spot.id)!
    const old = spot.said
    const stays = old && old.placed.side === at.side && old.name.lines.length === name.lines.length
    spot.said = { name, placed: at, size: stays ? old.size : name.size, seen: stays ? old.seen : 0 }
  }
}

/** Where the name of what is pointed at stands, over all others, if it had no room among them. */
export function placeHint(scene: Scene, { id, node, to, name }: Spot): Placed | null {
  if (name || !node.up) return null
  const { size, aimed, covered } = scene
  const dot = { id, ...onScreen(aimed, size, to), r: radiusOf(node, aimed.k) }
  const around = { size, dots: [], branches: [], covered }
  return placeNames([{ dot, size: sizeOf(nameOf(scene, node)) }], around, () => undefined).get(id) ?? null
}
