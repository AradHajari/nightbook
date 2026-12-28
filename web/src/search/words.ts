import type { Hit, Note, Project } from "../api/types"
import { unmarked } from "../words"

export type Marks = [number, number][]

/** A text as it is searched, and where each of its letters stands in the real one, unless that is the same place. */
type Plain = { letters: string; places: number[] | null }

const LETTER = /[\p{L}\p{N}\p{M}]/u
const WORDS = /[\p{L}\p{N}\p{M}]+/gu
/** Written without spaces between words, so a word can begin anywhere. */
const NO_SPACES =
  /[\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}\p{Script=Thai}\p{Script=Lao}\p{Script=Khmer}\p{Script=Myanmar}]/u
/** What people leave out when they type: accents, Hebrew and Arabic vowel signs, and the line that makes a word longer. */
const SIGNS = /[\u0300-\u036f\u0591-\u05c7\u0610-\u061a\u0640\u064b-\u065f\u0670\u06d6-\u06ed]/g

/** Lower case, without accents and vowel signs. */
function plain(text: string): Plain {
  // Nearly all texts are like this, and it is a hundred times faster.
  if (/^[\0-\x7f]*$/.test(text)) return { letters: text.toLowerCase(), places: null }
  let letters = ""
  const places: number[] = []
  let at = 0
  for (const letter of text) {
    const base = letter.normalize("NFD").replace(SIGNS, "").toLowerCase()
    for (let i = 0; i < base.length; i++) places.push(at)
    letters += base
    at += letter.length
  }
  places.push(at)
  return { letters, places }
}

export function wordsOf(query: string) {
  return [...new Set(plain(query).letters.match(WORDS) ?? [])]
}

/** Where the letters from `start` to `end` stand in the real text. */
function inText({ places }: Plain, start: number, end: number): [number, number] {
  if (!places) return [start, end]
  let after = end
  while (after < places.length - 1 && places[after] === places[end - 1]) after++
  return [places[start], places[after]]
}

function find(text: Plain, words: string[]): { marks: Marks; whole: number } | null {
  const { letters } = text
  if (!words.length || !words.every((word) => letters.includes(word))) return null
  const marks: Marks = []
  let whole = 0
  for (const word of words) {
    const isAnywhere = NO_SPACES.test(word)
    let isThere = false
    let isWhole = false
    for (let at = letters.indexOf(word); at >= 0; at = letters.indexOf(word, at + word.length)) {
      const before = letters[at - 1] ?? " "
      if (!isAnywhere && LETTER.test(before) && !NO_SPACES.test(before)) continue
      const end = at + word.length
      isThere = true
      isWhole ||= !LETTER.test(letters[end] ?? " ")
      marks.push(inText(text, at, end))
    }
    if (!isThere) return null
    whole += Number(isWhole)
  }
  return { marks: joined(marks), whole }
}

/** In order, and as one where they touch. */
function joined(marks: Marks) {
  const out: Marks = []
  for (const [from, to] of marks.sort((a, b) => a[0] - b[0])) {
    const last = out.at(-1)
    if (last && from <= last[1]) last[1] = Math.max(last[1], to)
    else out.push([from, to])
  }
  return out
}

/** Where words of the text begin with a word of the query, or null when one of them is nowhere. */
export const matchWords = (text: string, words: string[]) => find(plain(text), words)?.marks ?? null

export type FoundProject = { project: Project; title: string; marks: Marks }

export function findProjects(
  projects: Project[],
  title: (name: string) => string,
  words: string[],
): FoundProject[] {
  return projects.flatMap((project) => {
    const marks = project.hidden ? null : matchWords(title(project.name), words)
    return marks ? [{ project, title: title(project.name), marks }] : []
  })
}

export type FoundNote = { note: Note; marks: Marks }

/** A note is searched with every key, and its text never changes. */
const read = new WeakMap<Note, Plain>()

/**
 * The notes that have all the words: first those that have them whole, and then the newest. The marks are for the note
 * without the signs of Markdown, as it is shown.
 */
export function findNotes(notes: Note[], words: string[]): FoundNote[] {
  const found = notes.flatMap((note) => {
    const text = read.get(note) ?? plain(unmarked(note.text))
    read.set(note, text)
    const there = note.hidden ? null : find(text, words)
    return there ? [{ note, ...there }] : []
  })
  return found.sort((a, b) => b.whole - a.whole || b.note.made - a.note.made)
}

/** Only the letters of a text, and where each stands. */
function lettersOf(text: string) {
  let letters = ""
  const places: number[] = []
  for (const { 0: word, index } of text.matchAll(WORDS)) {
    letters += word
    for (let i = 0; i < word.length; i++) places.push(index + i)
  }
  return { letters, places }
}

/** Where the words that the program found stand in the whole note, without the signs of Markdown. */
export function marksInNote(note: Note, { text, marks }: Hit): Marks {
  const [whole, part] = [lettersOf(unmarked(note.text)), lettersOf(text)]
  const start = whole.letters.indexOf(part.letters)
  if (start < 0) return []
  return marks.flatMap(([from, to]): Marks => {
    const first = part.places.findIndex((place) => place >= from)
    const last = part.places.findLastIndex((place) => place < to)
    return first < 0 || last < first ? [] : [[whole.places[start + first], whole.places[start + last] + 1]]
  })
}

/** A row shows about so many letters. */
const SEEN = 120
const LEAD = 40

/** Begins a long text shortly before the words, and with a whole word. What the program cut may begin inside of one. */
export function excerpt(text: string, marks: Marks): { text: string; marks: Marks } {
  const first = marks[0]?.[0] ?? LEAD
  let from = marks.length && first > SEEN ? first - LEAD : 0
  if (!from && !/^…[\p{Ll}\p{N}]/u.test(text)) return { text, marks }
  const space = text.slice(from, first).search(/\s/)
  if (space >= 0) from += space + 1
  if (!from) return { text, marks }
  return { text: `…${text.slice(from)}`, marks: marks.map(([a, b]) => [a - from + 1, b - from + 1]) }
}
