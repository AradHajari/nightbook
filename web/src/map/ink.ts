import { colourOf } from "./colours"

export type Rgb = [number, number, number]
export type Theme = "light" | "dark"

/** What the map is drawn with, in one theme and on one ground. */
export type Ink = {
  theme: Theme
  ground: Rgb
  text: Rgb
  quiet: Rgb
  /** How strong the light around a dot is. */
  glow: number
  /** How strong a branch is. */
  branch: number
}

const TEXT: Record<Theme, Rgb> = { dark: [235, 234, 242], light: [23, 28, 56] }

export const mix = (a: Rgb, b: Rgb, part: number): Rgb => [
  Math.round(a[0] + (b[0] - a[0]) * part),
  Math.round(a[1] + (b[1] - a[1]) * part),
  Math.round(a[2] + (b[2] - a[2]) * part),
]

export const css = ([r, g, b]: Rgb) => `rgb(${r} ${g} ${b})`

export function rgbOf(colour: string): Rgb {
  const hex = /^#([\da-f]{6})$/i.exec(colour)?.[1]
  if (hex) return [0, 2, 4].map((at) => Number.parseInt(hex.slice(at, at + 2), 16)) as Rgb
  const [r = 0, g = 0, b = 0] = (colour.match(/[\d.]+/g) ?? []).map(Number)
  return [r, g, b]
}

export function inkFor(theme: Theme, ground: string): Ink {
  const [text, under] = [TEXT[theme], rgbOf(ground)]
  return {
    theme,
    ground: under,
    text,
    quiet: mix(under, text, theme === "dark" ? 0.62 : 0.7),
    glow: theme === "dark" ? 0.3 : 0.13,
    branch: theme === "dark" ? 0.78 : 0.7,
  }
}

export const sectionInk = (section: string, { theme }: Ink) => rgbOf(colourOf(section)[theme])
