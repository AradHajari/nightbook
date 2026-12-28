/** Something on the map that others push and pull. */
export type Body = {
  x: number
  y: number
  vx: number
  vy: number
  large: boolean
  /** How much room it needs for its name and its notes. Those that need none only keep away from what is beside them. */
  room: number
  /** From 0 to 1: what matters most gathers in the middle, and does not give way to what matters less. */
  weight: number
  /** Held by the pointer, or where it has always been. */
  held: boolean
}
/** Something hangs on something else and rests so `far` from it. `strong` is 1 for a note and its star. */
export type Pull = { from: Body; to: Body; strong: number; far: number }

const CELL = 64
const SMALL_PUSH = 230
const LARGE_PUSH = 420
/** The map is wider than it is high, as windows and names are. */
const TO_THE_MIDDLE = { x: 0.0026, y: 0.0056 }
const FASTEST = 14
/** What pulls a large star is much lighter than the star. */
const LIGHT = 0.25

/** One step towards rest. `heat` says how much still moves, from 0 to 1. */
export function step(bodies: Body[], pulls: Pull[], heat: number) {
  for (const { from, to, strong, far: rest } of pulls) {
    const [dx, dy] = [to.x - from.x, to.y - from.y]
    const far = Math.hypot(dx, dy) || 1
    const force = ((far - rest) / far) * 0.045 * strong * heat
    from.vx += dx * force
    from.vy += dy * force
    to.vx -= dx * force * strong * LIGHT
    to.vy -= dy * force * strong * LIGHT
  }
  pushFar(
    bodies.filter(({ room }) => room > 0),
    heat,
  )
  pushNear(bodies, heat)
  for (const body of bodies) {
    if (body.held) {
      body.vx = body.vy = 0
      continue
    }
    body.vx = (body.vx - body.x * TO_THE_MIDDLE.x * body.weight * heat) * 0.8
    body.vy = (body.vy - body.y * TO_THE_MIDDLE.y * body.weight * heat) * 0.8
    const slower = Math.min(1, FASTEST / (Math.hypot(body.vx, body.vy) || 1))
    body.x += body.vx * slower
    body.y += body.vy * slower
  }
}

/** What has a name keeps the others away from it. A name is wide, so there is more of it to the sides. */
function pushFar(bodies: Body[], heat: number) {
  for (let i = 0; i < bodies.length; i++) {
    const a = bodies[i]
    for (let j = i + 1; j < bodies.length; j++) {
      const b = bodies[j]
      const [dx, dy] = [b.x - a.x, b.y - a.y]
      const square = dx * dx * 0.5 + dy * dy || 1
      const need = a.room + b.room
      if (square > need * need * 5) continue
      const force = ((need * need * 0.25) / square) * heat
      if (a.weight <= b.weight) push(a, -dx, -dy, Math.min(1, force))
      if (b.weight <= a.weight) push(b, dx, dy, Math.min(1, force))
    }
  }
}

/** Everything keeps a little away from what is right beside it. Only neighbours are looked at. */
function pushNear(bodies: Body[], heat: number) {
  let [left, top, right, bottom] = [Infinity, Infinity, -Infinity, -Infinity]
  for (const { x, y } of bodies) {
    left = Math.min(left, x)
    top = Math.min(top, y)
    right = Math.max(right, x)
    bottom = Math.max(bottom, y)
  }
  const across = Math.floor((right - left) / CELL) + 1
  const cells = new Int32Array(across * (Math.floor((bottom - top) / CELL) + 1)).fill(-1)
  const next = new Int32Array(bodies.length)
  bodies.forEach(({ x, y }, i) => {
    const cell = Math.floor((y - top) / CELL) * across + Math.floor((x - left) / CELL)
    next[i] = cells[cell]
    cells[cell] = i
  })
  const least = 1 / (CELL * CELL)
  bodies.forEach((a, i) => {
    const column = Math.floor((a.x - left) / CELL)
    const row = Math.floor((a.y - top) / CELL)
    for (let r = Math.max(0, row - 1); r <= row + 1; r++) {
      for (let c = Math.max(0, column - 1); c <= Math.min(across - 1, column + 1); c++) {
        for (let j = cells[r * across + c] ?? -1; j >= 0; j = next[j]) {
          const b = bodies[j]
          if (j <= i || (a.room && b.room)) continue
          const [dx, dy] = [b.x - a.x, b.y - a.y]
          const part = 1 / (dx * dx + dy * dy || 1) - least
          if (part <= 0) continue
          const strong = a.large || b.large ? LARGE_PUSH : SMALL_PUSH
          const force = strong * part * heat
          push(a, -dx, -dy, force)
          push(b, dx, dy, force)
        }
      }
    }
  })
}

function push(body: Body, dx: number, dy: number, force: number) {
  body.vx += dx * force
  body.vy += dy * force
}
