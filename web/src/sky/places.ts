import { step, type Body, type Pull } from "./forces"
import type { Graph, Mark } from "./graph"
import { seeded } from "./seeded"

export type Place = [x: number, y: number]
export type Places = Record<string, Place>

const STEPS = 340
/** For a few new ones among many that stay. */
const FEW_STEPS = 70
/**
 * So many large stars are in the first view, in a small window and in a wide one: the most important ones, and those with
 * something that waits. Each group is placed as if it were alone, so that it fills the window evenly.
 */
const INNER = 17
export const CORE = 40
const WAITING = 12
const TURN = Math.PI * 2
/** Besides the first, a note is pulled a little by these. */
const ALSO = 3
const WEAK = 0.2
/** So far apart things rest: a note from its star, from the others it hangs on, and from the one that disagrees. */
const NEAR = 90
const FAR = 170
const TWIN = 60
/** Room for the name of a note that waits. */
const ROOM = 34
const TOGETHER = 0.12

/** Everything on the map as something that moves, starting from where it was before. */
export function bodiesOf({ large, small }: Graph, known: Places) {
  const bodies = new Map<string, Body>()
  const add = (mark: Mark, isLarge: boolean, room: number, weight: number, [x, y]: Place) =>
    bodies.set(mark.id, { x, y, vx: 0, vy: 0, large: isLarge, room, weight, held: false })

  const first = new Map<string, number>()
  for (const { on } of small) if (on.length) first.set(on[0], (first.get(on[0]) ?? 0) + 1)
  const waiting = small.filter(({ needs }) => needs).slice(0, WAITING)
  const waitsOn = new Set(waiting.map(({ on }) => on[0]))
  large.forEach((mark, i) => {
    const angle = seeded(mark.id)() * TURN
    const far = 70 * Math.sqrt(i)
    const crowd = Math.max(11 * Math.sqrt(first.get(mark.id) ?? 0), 4 * Math.sqrt(mark.notes))
    const room = 46 + 3 * Math.min(12, mark.name.length) + crowd
    add(
      mark,
      true,
      room,
      i < INNER || waitsOn.has(mark.id) ? 1 : i < CORE ? 0.7 : 0.4,
      known[mark.id] ?? [Math.cos(angle) * far * 1.4, Math.sin(angle) * far],
    )
  })
  for (const mark of small) {
    const random = seeded(mark.id)
    const [angle, far] = [random() * TURN, NEAR * (0.7 + 0.6 * random())]
    const { x, y } = bodies.get(mark.on[0] ?? "") ?? { x: 0, y: 0 }
    add(
      mark,
      false,
      waiting.includes(mark) ? ROOM : 0,
      0.1,
      known[mark.id] ?? [x + Math.cos(angle) * far, y + Math.sin(angle) * far],
    )
  }

  const pulls: Pull[] = small.flatMap(({ id, on }) =>
    on.slice(0, 1 + ALSO).map((star, i) => ({
      from: bodies.get(id)!,
      to: bodies.get(star)!,
      ...(i ? { strong: WEAK, far: FAR } : { strong: 1, far: NEAR }),
    })),
  )
  for (const { id, twin } of small) {
    if (twin && id < twin) pulls.push({ from: bodies.get(id)!, to: bodies.get(twin)!, strong: 4, far: TWIN })
  }
  // What many notes have in common belongs together.
  const shared = new Map<string, { a: string; b: string; notes: number }>()
  for (const { on } of small) {
    for (const [a, b] of on.slice(1, 1 + ALSO).map((other) => [on[0], other].sort())) {
      const key = JSON.stringify([a, b])
      shared.set(key, { a, b, notes: (shared.get(key)?.notes ?? 0) + 1 })
    }
  }
  for (const { a, b, notes } of shared.values()) {
    const strong = Math.min(0.9, TOGETHER * notes)
    pulls.push({ from: bodies.get(a)!, to: bodies.get(b)!, strong, far: FAR })
  }
  return { bodies, pulls }
}

/** Finds a place for what has none. What had one stays there, so the map looks the same the next time. */
export function place(graph: Graph, known: Places): Places {
  const { bodies, pulls } = bodiesOf(graph, known)
  const all = [...bodies.values()]
  const old = [...bodies].filter(([id]) => known[id])
  if (old.length < all.length) {
    // Of a few old places in a new map not much would be left anyway.
    const isKept = old.length > all.length / 2
    for (const [, body] of old) body.held = isKept
    const steps = old.length > all.length * 0.9 ? FEW_STEPS : STEPS
    for (let i = 0; i < steps; i++) step(all, pulls, Math.max(0.05, 1 - i / steps))
  }
  return placesOf(bodies)
}

export const placesOf = (bodies: Map<string, Body>): Places =>
  Object.fromEntries([...bodies].map(([id, { x, y }]) => [id, [x, y]]))
