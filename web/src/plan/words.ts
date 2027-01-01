/** A piece of a sentence, and whether the other sentence does not have it. */
export type Piece = [text: string, isOther: boolean]

type Word = { text: string; space: string }

const segments = new Intl.Segmenter(undefined, { granularity: "word" })

function wordsOf(text: string) {
  const words: Word[] = []
  for (const { segment } of segments.segment(text)) {
    if (segment.trim() || !words.length) words.push({ text: segment, space: "" })
    else words.at(-1)!.space += segment
  }
  return words
}

/** Marks help only where few words are different. Otherwise two plain sentences are easier to read. */
const ALIKE = 0.8

/** Two sentences, each in pieces: what both have, and what only this one has. */
export function differing(old: string, next: string): [old: Piece[], next: Piece[]] {
  const [a, b] = [wordsOf(old), wordsOf(next)]
  // How many words what is left of both has in common, in the same order.
  const same = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1))
  for (let i = a.length - 1; i >= 0; i--)
    for (let j = b.length - 1; j >= 0; j--)
      same[i][j] = a[i].text === b[j].text ? same[i + 1][j + 1] + 1 : Math.max(same[i + 1][j], same[i][j + 1])
  if (same[0][0] < ALIKE * Math.max(a.length, b.length)) return [[[old, false]], [[next, false]]]

  const [inOld, inNext]: [boolean[], boolean[]] = [[], []]
  for (let i = 0, j = 0; i < a.length || j < b.length;) {
    const isLast = j === b.length
    if (i < a.length && !isLast && a[i].text === b[j].text) inOld[i++] = inNext[j++] = false
    else if (isLast || (i < a.length && same[i + 1][j] >= same[i][j + 1])) inOld[i++] = true
    else inNext[j++] = true
  }
  return [joined(a, inOld), joined(b, inNext)]
}

/** Words that follow each other are one piece. The space beside a marked one is not marked. */
function joined(words: Word[], marks: boolean[]): Piece[] {
  const pieces: Piece[] = []
  let space = ""
  words.forEach((word, i) => {
    const last = pieces.at(-1)
    if (last && last[1] === marks[i]) last[0] += space + word.text
    else if (last && !last[1]) {
      last[0] += space
      pieces.push([word.text, marks[i]])
    } else pieces.push([space + word.text, marks[i]])
    space = word.space
  })
  return pieces
}
