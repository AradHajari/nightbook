// One picture of the map: links, branches, light, dots and names, from the back to the front.

import { needsYou } from "../needs-you"
import { kindColour } from "./colours"
import { curveOf, hanging, straight, swung } from "./curves"
import { css, mix, rgbOf, type Rgb } from "./ink"
import { boxAt, touch, type Placed } from "./labels"
import { nameOf } from "./names"
import { disc, glowOf, hooked, stemmed, tapered, thin, writeName } from "./paint"
import { isThere, type Scene, type Spot, wordOf } from "./scene"
import { linkedTo, linkedToLeaf, pairOf } from "./seen"
import { TITLE } from "./text"
import { isIn, type Topic } from "./tree"

const { max, min, sqrt, abs, round } = Math

type Paint = CanvasRenderingContext2D

/** Draws the scene. `hint`: where the name of what is pointed at stands, if it has no room of its own. */
export function drawMap(paint: Paint, scene: Scene, hint: Placed | null) {
  const { size, spots } = scene
  paint.clearRect(0, 0, size.w, size.h)
  drawLinks(paint, scene)
  const inView = spots.filter(
    (spot) =>
      spot.x > -spot.r - 60 &&
      spot.y > -spot.r - 60 &&
      spot.x < size.w + spot.r + 60 &&
      spot.y < size.h + spot.r + 60 &&
      (isThere(scene, spot) || spot.tidy < 1),
  )
  // What is bright lies over what is faded.
  const pair = pairOf(scene.look.chosen, scene.tree)
  for (const isBright of [false, true]) {
    const some = inView.filter((spot) => spot.seen > 0.5 === isBright).reverse()
    drawBranches(paint, scene, isBright)
    drawGlow(paint, scene, some)
    for (const spot of some) drawDot(paint, scene, spot, pair)
  }
  drawNames(paint, scene, inView, hint)
}

/** Whether it lies between the person and what is pointed at or read. */
function isOnWay({ node }: Spot, { look: { chosen }, pointed, tree }: Scene) {
  const to = pointed?.node ?? (chosen ? tree.byId.get(chosen) : null)
  return to ? node === to || (node.kind === "topic" && isIn(to, node)) : false
}

function drawBranches(paint: Paint, scene: Scene, isBright: boolean) {
  const { size, ink, spots } = scene
  const wide = scene.camera.k ** 0.55
  // Those of the memories are drawn together as far as they look alike.
  const alike = new Map<string, { path: Path2D; colour: Rgb; seen: number; width: number }>()
  const topics: Spot[] = []
  for (const spot of spots) {
    const { up, node } = spot
    if (!up || spot.seen > 0.5 !== isBright || (!isThere(scene, spot) && spot.tidy === 1)) continue
    // A link leads to it already.
    if (scene.rows?.below.has(node.id)) continue
    if (max(up.x, spot.x) < -80 || min(up.x, spot.x) > size.w + 80) continue
    if (max(up.y, spot.y) < -80 || min(up.y, spot.y) > size.h + 80) continue
    if (node.kind === "topic" && !spot.tidy) {
      topics.push(spot)
      continue
    }
    const isOn = isOnWay(spot, scene)
    const seen = round(min(spot.seen, up.seen) * 14) / 14
    const width = isOn ? 1.8 : max(0.6, min(1.25, 1.1 * wide))
    const colour = mix(ink.ground, spot.colour, isOn ? 0.95 : ink.branch * 0.72)
    const key = `${css(colour)} ${seen} ${width}`
    let batch = alike.get(key)
    if (!batch) alike.set(key, (batch = { path: new Path2D(), colour, seen, width }))
    const stem = scene.stem * scene.camera.k
    if (scene.rows?.isLong && spot.tidy && spot.y > up.y) hooked(batch.path, up, spot, stem)
    else if (spot.tidy) stemmed(batch.path, up, curveOf(up, spot, stem, spot.tidy))
    else thin(batch.path, straight(up, spot))
  }
  paint.lineCap = "round"
  for (const { path, colour, seen, width } of alike.values()) {
    paint.globalAlpha = seen
    paint.lineWidth = width
    paint.strokeStyle = css(colour)
    paint.stroke(path)
  }
  // The section last, so that its branch lies over those that grow from it.
  for (const spot of topics.reverse()) {
    const { depth, count } = spot.node as Topic
    const first = (depth === 1 ? min(7, 2.2 + 0.36 * sqrt(count)) : min(4.5, 1.3 + 0.3 * sqrt(count))) * wide
    const path = new Path2D()
    tapered(path, straight(spot.up!, spot), max(0.6, first), max(0.35, first / 3))
    paint.globalAlpha = min(spot.seen, spot.up!.seen)
    paint.fillStyle = css(mix(ink.ground, spot.colour, isOnWay(spot, scene) ? 0.95 : ink.branch))
    paint.fill(path)
  }
  paint.globalAlpha = 1
}

type Line = { from: Spot; to: Spot; shared: number }

/** What to draw between topics that share memories: for the open one, and for what is pointed at or read. */
function linesOf({ open, rows, linked, look, pointed, rests, tree, byId }: Scene): Line[] {
  const between = (from: string, to: Topic, shared: number) => ({
    from: byId.get(from)!,
    to: byId.get(to.id)!,
    shared,
  })
  const isShown = (topic: Topic) => !rows || rows.below.has(topic.id)
  const about = pointed?.node ?? (look.chosen ? tree.byId.get(look.chosen) : null)
  const own = about?.kind === "leaf" ? linkedToLeaf(about, tree.topics).filter(isShown) : []
  const lines = own.map((topic) => between(about!.id, topic, 1))
  if (rows && open) {
    // One line to a topic is enough.
    const others = linked.filter(({ topic }) => isShown(topic) && !own.includes(topic))
    lines.push(...others.map(({ topic, shared }) => between(open.id, topic, shared)))
  } else if (rests && about?.kind === "topic" && about.up) {
    lines.push(...linkedTo(about, tree.links).map(({ topic, shared }) => between(about.id, topic, shared)))
  }
  return lines
}

function drawLinks(paint: Paint, scene: Scene) {
  const { open, rows, ink } = scene
  paint.lineCap = "round"
  paint.setLineDash([2, 5])
  for (const { from, to, shared } of linesOf(scene)) {
    const path = new Path2D()
    if (!rows || from.node !== open) thin(path, swung(from, to))
    // Past the dots of the rows that are between them.
    else if (!rows.isBoth) hooked(path, from, to, scene.stem * scene.camera.k)
    else thin(path, hanging(from, to, from.r + (from.said ? from.said.placed.box.h + 9 : 3)))
    paint.lineWidth = min(4, 1 + 0.5 * sqrt(shared))
    paint.globalAlpha = 0.85 * min(from.seen, to.seen)
    paint.strokeStyle = css(mix(ink.ground, to.colour, 0.8))
    paint.stroke(path)
  }
  paint.setLineDash([])
  paint.globalAlpha = 1
}

/** Light around the topics, and around the memories that are used the most. */
function drawGlow(paint: Paint, { ink, look: { chosen } }: Scene, some: Spot[]) {
  for (const { node, x, y, r, seen, colour, id } of some) {
    const strength = node.kind === "topic" ? 1 : node.note.strength
    if (seen < 0.1 || !node.up || (strength < 0.62 && id !== chosen)) continue
    const far = r * (node.kind === "topic" ? 2.7 : 3.6)
    if (far < 4) continue
    paint.globalAlpha = ink.glow * seen * (id === chosen ? 1.7 : strength)
    paint.drawImage(glowOf(colour), x - far, y - far, 2 * far, 2 * far)
  }
  paint.globalAlpha = 1
}

function drawDot(paint: Paint, scene: Scene, spot: Spot, pair: ReadonlySet<string>) {
  const { ink, look, pointed, isByKeys } = scene
  const { node, r, seen, colour, id } = spot
  if (!seen || (!isThere(scene, spot) && spot.tidy > 0.9)) return
  const fill = (r: number, colour: Rgb) => {
    disc(paint, spot, r)
    paint.fillStyle = css(colour)
    paint.fill()
  }
  // No branch is seen through it.
  if (seen < 1) fill(r, ink.ground)
  paint.globalAlpha = seen
  if (!node.up) drawYou(paint, scene, spot)
  else if (node.kind === "topic") fill(r, colour)
  else if (needsYou(node.note)) {
    fill(max(r, 1.6) + 0.4, ink.ground)
    paint.lineWidth = max(0.8, min(1.6, r * 0.42))
    paint.strokeStyle = css(mix(ink.ground, colour, 0.92))
    paint.stroke()
  } else {
    const least = ink.theme === "dark" ? 0.5 : 0.62
    fill(r, mix(ink.ground, colour, least + (1 - least) * node.note.strength))
  }
  if (node.up && (spot === pointed || pair.has(id) || id === look.best)) {
    disc(paint, spot, r + 4)
    paint.lineWidth = 1.5
    paint.strokeStyle = css(isByKeys && spot === pointed ? ink.text : colour)
    paint.stroke()
  }
  const change = look.changes?.get(id)
  if (change) {
    disc(paint, spot, r + min(4, 1.5 + r * 0.45))
    paint.lineWidth = min(1.75, 0.9 + r * 0.15)
    paint.strokeStyle = css(rgbOf(kindColour(change)[ink.theme]))
    paint.stroke()
  }
  paint.globalAlpha = 1
}

function drawYou(paint: Paint, { ink, pointed, covered, size }: Scene, spot: Spot) {
  const { x, y, r } = spot
  disc(paint, spot, r)
  paint.fillStyle = css(mix(ink.ground, ink.text, ink.theme === "dark" ? 0.13 : 0.09))
  paint.fill()
  paint.lineWidth = spot === pointed ? 2 : 1.2
  paint.strokeStyle = css(mix(ink.ground, ink.text, 0.5))
  paint.stroke()
  const word = wordOf(spot)
  const isWhole = word.x > 0 && word.y > 0 && word.x + word.w < size.w && word.y + word.h < size.h
  if (!isWhole || covered.some((one) => touch(one, word))) return
  paint.font = `600 12.5px ${TITLE}`
  paint.direction = "ltr"
  paint.textAlign = "center"
  paint.textBaseline = "middle"
  paint.fillStyle = css(ink.text)
  paint.fillText("You", x, y + 0.5)
}

/** Whether the hint lies on this name, which then makes room for it. */
export const isUnder = (hint: Placed | null, spot: Spot) =>
  hint !== null && spot.name !== null && touch(hint.box, spot.name, 3)

function drawNames(paint: Paint, scene: Scene, inView: Spot[], hint: Placed | null) {
  const { ink, pointed, look } = scene
  for (const spot of inView) {
    if (!spot.said?.seen) continue
    const { name, placed, seen } = spot.said
    // While it grows in steps that nobody sees, because each new size of a letter takes time to draw.
    const size = round(spot.said.size * 4) / 4
    const box = boxAt(placed.side, spot, placed.box, placed.gap)
    const isMeant = spot === pointed || spot.id === look.best
    const colour = isMeant ? mix(name.colour, ink.text, 0.5) : name.colour
    writeName(paint, { ...name, size, colour }, box, placed.side, seen * min(1, spot.seen * 1.15), ink)
  }
  if (!hint || !pointed) return
  const name = { ...nameOf(scene, pointed.node), colour: ink.text }
  const box = boxAt(hint.side, pointed, hint.box)
  paint.globalAlpha = 0.92
  paint.fillStyle = css(ink.ground)
  paint.beginPath()
  paint.roundRect(box.x - 6, box.y - 4, box.w + 12, box.h + 8, 7)
  paint.fill()
  writeName(paint, name, box, hint.side, 1, ink)
}

/** One step of the names on the way to how they are to be seen. Answers whether there are more. */
export function fadeNames({ spots }: Scene, hint: Placed | null, part: number) {
  let more = false
  for (const spot of spots) {
    const { said } = spot
    if (!said) continue
    const left = (spot.name && !isUnder(hint, spot) ? 1 : 0) - said.seen
    const grows = said.name.size - said.size
    said.seen = abs(left) < 0.02 ? said.seen + left : said.seen + left * part
    said.size = abs(grows) < 0.1 ? said.name.size : said.size + grows * part
    more ||= abs(left) >= 0.02 || abs(grows) >= 0.1
    if (!said.seen && !spot.name) spot.said = null
  }
  return more
}
