import type { Note } from "../api/types"

const DAY = 86_400_000
/** After so many days without use a note counts half. */
const HALF_LIFE = 45
const STRONG = 4

/** From 0 to 1: what agents find often and lately is strong, and what nobody needs fades. */
export function strength({ used, made }: Note, now = Date.now()) {
  const days = Math.max(0, now - (used?.at ?? made)) / DAY
  const strong = Math.log2(2 + (used?.times ?? 0)) * 0.5 ** (days / HALF_LIFE)
  return Math.sqrt(Math.min(1, strong / STRONG))
}

/** How that looks: the radius of a star, and how bright it is. */
export function starOf(note: Note, now?: number) {
  const strong = strength(note, now)
  return { size: 2.2 + 2.3 * strong, bright: 0.5 + 0.5 * strong }
}
