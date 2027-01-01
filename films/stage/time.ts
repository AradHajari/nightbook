// Everything on the stage is a function of the time. Only the window has to be played in order.

export const clamp = (value: number) => Math.min(1, Math.max(0, value))

/** Starts and stops gently. */
export const calm = (part: number) => (part < 0.5 ? 4 * part ** 3 : 1 - (-2 * part + 2) ** 3 / 2)

/** Arrives gently. */
export const land = (part: number) => 1 - (1 - part) ** 3

/** From 0 to 1, beginning at `from` and taking `length` milliseconds. */
export const during = (now: number, from: number, length: number, ease = calm) => ease(clamp((now - from) / length))

export const between = (from: number, to: number, part: number) => from + (to - from) * part

/** How long somebody needs for these words without hurry: eleven in four seconds, and more than one second to find them. */
export function reading(...texts: string[]) {
  const words = texts
    .join(" ")
    .split(/\s+/)
    .filter((word) => /[\p{L}\p{N}]/u.test(word))
  return 1200 + words.length * 365
}
