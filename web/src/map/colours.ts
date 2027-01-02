// Each section has a colour of its own. Both themes were checked against their ground, and with each other for the usual
// kinds of colour blindness. Two that stand side by side differ most.

import type { Kind } from "./look"

type Colour = { light: string; dark: string }

export const UNSORTED = "Unsorted"

/** The sections that are known from the start, in their order. */
const KNOWN: Record<string, Colour> = {
  Me: { light: "#8e650a", dark: "#eec300" },
  "How I work": { light: "#005726", dark: "#6bec97" },
  Taste: { light: "#940470", dark: "#df65a7" },
  People: { light: "#7a5bc0", dark: "#b8a8fd" },
  Work: { light: "#971a12", dark: "#de5d36" },
  Projects: { light: "#0046b8", dark: "#3f9cff" },
  "Devices & tools": { light: "#017a87", dark: "#26cbc7" },
}

export const SECTIONS = Object.keys(KNOWN)

/** For the sections that a person makes. */
const OTHERS: Colour[] = [
  { light: "#a94f74", dark: "#fb969b" },
  { light: "#357b30", dark: "#9db251" },
  { light: "#5a428e", dark: "#9878d8" },
  { light: "#ca3b00", dark: "#f98f18" },
]

/** What happens to a memory in a plan has a colour too. */
const KINDS: Record<Kind, Colour> = {
  topic: { light: "#00695f", dark: "#5fd6c4" },
  about: { light: "#00695f", dark: "#5fd6c4" },
  merge: { light: "#5b3fd6", dark: "#b4a6ff" },
  reword: { light: "#875400", dark: "#f0b54a" },
  move: { light: "#0a5fae", dark: "#74bbff" },
  split: { light: "#a3246b", dark: "#f58fc4" },
  forget: { light: "#a3202d", dark: "#ff9d9d" },
  add: { light: "#1c6b36", dark: "#7fdc9b" },
}

export const kindColour = (kind: Kind) => KINDS[kind]

const GREY: Colour = { light: "#61667c", dark: "#8d91a6" }

const lower = (name: string) => name.trim().toLowerCase()
const BY_NAME = new Map(Object.entries(KNOWN).map(([name, colour]) => [lower(name), colour]))
BY_NAME.set(lower(UNSORTED), GREY)

/** The same for a name everywhere, whatever other sections there are. */
export function colourOf(section: string): Colour {
  const name = lower(section)
  const known = BY_NAME.get(name)
  if (known) return known
  let sum = 0
  for (const letter of name) sum = (sum * 31 + letter.codePointAt(0)!) % 65_521
  return OTHERS[sum % OTHERS.length]
}

/** The colour as a style, in the theme of the page. */
export const inkOf = (section: string) => asStyle(colourOf(section))
export const kindInk = (kind: Kind) => asStyle(KINDS[kind])
const asStyle = ({ light, dark }: Colour) => `light-dark(${light}, ${dark})`
