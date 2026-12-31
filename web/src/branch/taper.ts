export type Spot = { x: number; y: number }

const PIECES = 14
const round = (n: number) => Math.round(n * 100) / 100

/**
 * The outline of a branch that leaves `from` downwards and comes into `to` from the side, as wide as `wide` at its
 * root and `thin` at its tip. Both ends lie exactly in their spots, so it meets the dots that are drawn there.
 */
export function taper(from: Spot, to: Spot, wide: number, thin: number) {
  const bend = { x: from.x, y: to.y }
  const sides: [string[], string[]] = [[], []]
  for (let i = 0; i <= PIECES; i++) {
    const t = i / PIECES
    const on = (a: number, b: number, c: number) => (1 - t) ** 2 * a + 2 * t * (1 - t) * b + t ** 2 * c
    const along = (a: number, b: number, c: number) => (1 - t) * (b - a) + t * (c - b)
    const [x, y] = [on(from.x, bend.x, to.x), on(from.y, bend.y, to.y)]
    const [dx, dy] = [along(from.x, bend.x, to.x), along(from.y, bend.y, to.y)]
    const half = (wide + (thin - wide) * t) / 2 / (Math.hypot(dx, dy) || 1)
    sides[0].push(`${round(x - dy * half)} ${round(y + dx * half)}`)
    sides[1].unshift(`${round(x + dy * half)} ${round(y - dx * half)}`)
  }
  return `M${sides.flat().join("L")}Z`
}
