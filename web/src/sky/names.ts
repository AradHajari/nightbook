import { apart, mayEnd } from "../words"

const words = new Intl.Segmenter(undefined, { granularity: "word" })
const letters = new Intl.Segmenter()
/** No name is longer, so nothing after it is looked at. */
const MOST = 160
const FROM_THE_RIGHT = /^[^\p{L}]*[\p{Script=Arabic}\p{Script=Hebrew}\p{Script=Syriac}\p{Script=Thaana}]/u

export const readsFromRight = (text: string) => FROM_THE_RIGHT.test(text)

type Width = (text: string) => number

/**
 * As `wrap`, but the lines are about as long as each other. No word stands alone in the second one. Another name begins
 * with the same `shared` letters, so what is left of this one says more than that.
 */
export function balance(name: string, widest: number, lines: number, width: Width, shared = 0): string[] {
  const wide = wrap(name, widest, lines, width)
  if (isLikeAnother(wide, shared)) {
    const other = apart(name, shared)
    const left = other && wrap(other.text, widest, lines, width)
    return left && said(left) >= other.least ? left : wide
  }
  if (wide.length === 1 || isCut(wide)) return wide
  for (const part of [0.55, 0.65, 0.75, 0.85, 0.93]) {
    const narrower = wrap(name, widest * part, lines, width)
    if (narrower.length === wide.length && !isCut(narrower)) return narrower
  }
  return wide
}

export const isCut = (lines: string[]) => lines.at(-1)!.endsWith("…")

const said = (lines: string[]) => lines.join(" ").replace(/…$/, "").length

/** Whether nothing is left of a name but what another one begins with too. */
export const isLikeAnother = (lines: string[], shared: number) =>
  isCut(lines) && said(lines) <= shared && !lines.join().slice(0, -1).includes("…")

/** Breaks a name into lines that are at most so wide. What does not fit is left out after a word that can end it. */
export function wrap(name: string, widest: number, lines: number, width: Width): string[] {
  const pieces = piecesOf(name.slice(0, MOST))
  const out: string[] = []
  let at = 0
  while (at < pieces.length && out.length < lines) {
    const isLast = out.length === lines - 1
    let line = ""
    const from = at
    while (at < pieces.length && width((line + pieces[at].text).trimEnd()) <= widest)
      line += pieces[at++].text
    if (at === from) return [...out, cut(pieces[at].text, widest, width)]
    if (isLast && (at < pieces.length || name.length > MOST))
      line = end(pieces.slice(from, at), widest, width)
    out.push(line.trimEnd())
  }
  return out
}

type Piece = { text: string; canEnd: boolean }

/** Words, each with the signs and spaces after it. Chinese has none, and its words are found all the same. */
function piecesOf(name: string) {
  const pieces: Piece[] = []
  for (const part of words.segment(name)) {
    if (part.isWordLike || !pieces.length) pieces.push({ text: part.segment, canEnd: mayEnd(part) })
    else pieces[pieces.length - 1].text += part.segment
  }
  return pieces
}

function end(pieces: Piece[], widest: number, width: Width) {
  for (let last = pieces.length; last > 0; last--) {
    if (!pieces[last - 1].canEnd) continue
    const line = `${pieces
      .slice(0, last)
      .map((piece) => piece.text)
      .join("")
      .replace(/[\s\p{P}]+$/u, "")}…`
    if (width(line) <= widest) return line
  }
  return cut(pieces.map((piece) => piece.text).join(""), widest, width)
}

function cut(text: string, widest: number, width: Width) {
  let line = ""
  for (const { segment } of letters.segment(text)) {
    if (width(`${line}${segment}…`) > widest) break
    line += segment
  }
  return `${line}…`
}
