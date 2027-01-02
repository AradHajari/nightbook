/** Whether a word is only in the old sentence, or only in the new one. */
type Mark = "old" | "new" | null
/** A piece of a sentence. */
export type Piece = [text: string, mark: Mark]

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

/** A word of the old sentence, of the new one, or of both. */
type Step = { old?: Word; next?: Word }

/** From one sentence to the other, word by word. `null` if they have too little in common. */
function stepsOf(old: string, next: string): Step[] | null {
  const [a, b] = [wordsOf(old), wordsOf(next)]
  // How many words what is left of both has in common, in the same order.
  const same = Array.from({ length: a.length + 1 }, () => new Uint16Array(b.length + 1))
  for (let i = a.length - 1; i >= 0; i--)
    for (let j = b.length - 1; j >= 0; j--)
      same[i][j] = a[i].text === b[j].text ? same[i + 1][j + 1] + 1 : Math.max(same[i + 1][j], same[i][j + 1])
  if (same[0][0] < ALIKE * Math.max(a.length, b.length)) return null

  const steps: Step[] = []
  for (let i = 0, j = 0; i < a.length || j < b.length;) {
    const isLast = j === b.length
    if (i < a.length && !isLast && a[i].text === b[j].text) steps.push({ old: a[i++], next: b[j++] })
    else if (isLast || (i < a.length && same[i + 1][j] >= same[i][j + 1])) steps.push({ old: a[i++] })
    else steps.push({ next: b[j++] })
  }
  return steps
}

/** Two sentences, each in pieces: what both have, and what only this one has. */
export function differing(old: string, next: string): [old: Piece[], next: Piece[]] {
  const steps = stepsOf(old, next)
  if (!steps) return [[[old, null]], [[next, null]]]
  const piecesOf = (side: keyof Step) =>
    joined(steps.flatMap((step) => (step[side] ? [[step[side], markOf(step)]] : [])))
  return [piecesOf("old"), piecesOf("next")]
}

/** Both in one sentence: what goes, and what is new. `null` where two plain sentences are easier to read. */
export function woven(old: string, next: string): Piece[] | null {
  const steps = stepsOf(old, next)
  return steps && joined(steps.map((step) => [(step.next ?? step.old)!, markOf(step)]))
}

const markOf = ({ old, next }: Step): Mark => (old && next ? null : old ? "old" : "new")

/** Words that follow each other are one piece. The space beside a marked one is not marked. */
function joined(words: [Word, Mark][]): Piece[] {
  const pieces: Piece[] = []
  let space = ""
  for (const [word, mark] of words) {
    const last = pieces.at(-1)
    if (last && last[1] === mark) last[0] += space + word.text
    else if (!mark) pieces.push([space + word.text, mark])
    else {
      if (last && !last[1]) last[0] += space
      // What is new does not stick to what goes.
      else if (last) pieces.push([space || " ", null])
      pieces.push([word.text, mark])
    }
    space = word.space
  }
  return pieces
}
