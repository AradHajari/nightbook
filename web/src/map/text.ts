// Names on the map: how wide they are, and where their lines end.

export const TITLE = '"Inter Tight Variable", "Inter Tight", "Inter Variable", system-ui, sans-serif'
export const BODY = '"Inter Variable", system-ui, sans-serif'

const paint = document.createElement("canvas").getContext("2d")!
const widths = new Map<string, number>()
const segments = new Intl.Segmenter(undefined, { granularity: "word" })

export function widthOf(text: string, font: string) {
  const key = `${font}\n${text}`
  let width = widths.get(key)
  if (width === undefined) {
    if (paint.font !== font) paint.font = font
    width = paint.measureText(text).width
    widths.set(key, width)
  }
  return width
}

/** The typefaces have come, and every width is another one. */
export const forgetWidths = () => widths.clear()

/** The text in lines of at most this width. A word that is wider than a line is broken. */
export function linesOf(text: string, font: string, room: number): string[] {
  if (widthOf(text, font) <= room) return [text]
  const lines: string[] = []
  let line = ""
  const add = (piece: string) => {
    if (widthOf((line + piece).trim(), font) <= room) line += piece
    else {
      if (line.trim()) lines.push(line.trim())
      line = piece.trimStart()
    }
  }
  for (const { segment } of segments.segment(text)) {
    if (widthOf(segment, font) <= room) add(segment)
    else for (const letter of segment) add(letter)
  }
  if (line.trim()) lines.push(line.trim())
  return lines
}

/** Whether a text begins in a script that is read from the right. */
export const readsFromRight = (text: string) =>
  /^[^\p{L}]*[\p{Script=Hebrew}\p{Script=Arabic}\p{Script=Syriac}\p{Script=Thaana}\p{Script=Nko}]/u.test(text)
