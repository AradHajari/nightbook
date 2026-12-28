const DAY = 86_400_000

export function count(n: number, one: string, many = `${one}s`) {
  return `${n.toLocaleString("en")} ${n === 1 ? one : many}`
}

export function join(names: string[]) {
  if (names.length < 2) return names.join("")
  return `${names.slice(0, -1).join(", ")} and ${names.at(-1)}`
}

/** A clock that was wrong somewhere gives a time that does not exist. It must not break anything here. */
const LAST = 8.64e15
const exists = (at: number) => Math.abs(at) <= LAST

function daysBefore(at: number, now: number) {
  return Math.round((new Date(now).setHours(0, 0, 0, 0) - new Date(at).setHours(0, 0, 0, 0)) / DAY)
}

const written = new Map<string, Intl.DateTimeFormat>()

function write(at: number, how: Intl.DateTimeFormatOptions) {
  const key = JSON.stringify(how)
  if (!written.has(key)) written.set(key, new Intl.DateTimeFormat("en-GB", how))
  return written.get(key)!.format(at)
}

export function date(at: number, now = Date.now(), month: "long" | "short" = "long") {
  if (!exists(at)) return "an unknown day"
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear()
  return write(at, { day: "numeric", month, ...(!sameYear && { year: "numeric" }) })
}

/** "today", "yesterday", "3 March", "3 March 2025", and in a list "3 Mar" */
export function day(at: number, now = Date.now(), month: "long" | "short" = "long") {
  if (!exists(at)) return date(at)
  const days = daysBefore(at, now)
  if (days === 0) return "today"
  return days === 1 ? "yesterday" : date(at, now, month)
}

export const shortDay = (at: number) => day(at, Date.now(), "short")

/** The same day inside a sentence: "today", "yesterday", "on 3 March" */
export function onDay(at: number, now = Date.now()) {
  const said = day(at, now)
  return ["today", "yesterday"].includes(said) ? said : `on ${said}`
}

export function clock(at: number) {
  return exists(at) ? write(at, { hour: "2-digit", minute: "2-digit" }) : ""
}

export function ago(at: number, now = Date.now()) {
  const minutes = Math.floor((now - at) / 60_000)
  if (minutes < 1) return "just now"
  if (minutes < 60) return `${count(minutes, "minute")} ago`
  const hours = Math.floor(minutes / 60)
  if (hours < 12) return `${count(hours, "hour")} ago`
  return day(at, now)
}

/** What is odd about a computer that shares: that it has been silent for days. */
const isSilent = (seen: number, now: number) => now - seen >= 2 * DAY
export const silence = (seen: number, now = Date.now()) =>
  isSilent(seen, now) ? `Not heard from since ${date(seen, now)}` : null

/** The same about all others together, short enough for the line below the list. */
export function silences(computers: { name: string; seen: number; you: boolean }[], now = Date.now()) {
  const silent = computers.filter(({ you, seen }) => !you && isSilent(seen, now))
  if (silent.length > 1) return `Nothing from ${silent.length} of them for days`
  return silent[0] ? `Nothing from ${silent[0].name} since ${date(silent[0].seen, now, "short")}` : null
}

/** The other way round: when something comes. */
export function within(at: number, now = Date.now()) {
  const minutes = Math.ceil((at - now) / 60_000)
  if (minutes <= 1) return "in a moment"
  if (minutes < 60) return `in ${minutes} minutes`
  return `in ${count(Math.round(minutes / 60), "hour")}`
}

export function size(bytes: number) {
  if (bytes < 1e6) return `${bytes && Math.max(1, Math.round(bytes / 1e3))} KB`
  if (bytes < 1e9) return `${Math.round(bytes / 1e6)} MB`
  return `${(bytes / 1e9).toFixed(1)} GB`
}

/** Without a first sentence there is still something to click on. */
export const titleOf = ({ title }: { title: string }) => unmarked(title) || "A conversation without words"
export const messageOf = ({ text }: { text: string }) => unmarked(text) || "A message without words"

/** What there is in a project, or in anything else that has notes and conversations. */
export const holds = (notes: number, sessions: number) =>
  [notes && count(notes, "note"), sessions && count(sessions, "conversation")].filter(Boolean).join(", ") ||
  "Nothing in it"

/** Where chats outside of any project are kept. */
export const NO_PROJECT = "no project"

/** Short names for projects: the last part of the whole name, and the owner too where two would look the same. */
export function titles(projects: { name: string }[]) {
  const last = (name: string) => (name === NO_PROJECT ? "Other chats" : name.split("/").at(-1)!)
  const seen = new Map<string, number>()
  for (const { name } of projects) seen.set(last(name), (seen.get(last(name)) ?? 0) + 1)
  return (name: string) =>
    (seen.get(last(name)) ?? 0) > 1 ? name.split("/").slice(-2).join("/") : last(name)
}

/** What the program calls the projects of something it was asked about. It knows whether two would look the same. */
export const calledBy = (projects: { name: string; title: string }[]) => (name: string | null) =>
  name === null ? "everywhere" : (projects.find((one) => one.name === name)?.title ?? titles([])(name))

const BEGINNINGS = [
  /^(for|in|on|while|when|from) [^,]{3,60}, /i,
  /^(wants|would like|prefers|always|needs|decided that|finds|likes|uses|has|is) /i,
  /^(the|an?|to|every|all) /i,
]

/** Without the signs around `code` and **strong** words. Everything else stays, such as 2**10. src/api.rs does the same. */
function withoutPairs(line: string) {
  if (/^[\s*`]*$/.test(line)) return ""
  let out = ""
  let open = -1
  for (let at = 0; at < line.length;) {
    const end = line[at] === "`" ? line.indexOf("`", at + 1) : -1
    if (end > 0) {
      out += line.slice(at + 1, end)
      at = end + 1
    } else if (line.startsWith("**", at)) {
      const [before, after] = [line.slice(0, at), line.slice(at + 2)]
      if (open >= 0 && /\S$/.test(before) && !/^[a-z\d]/i.test(after)) {
        out = out.slice(0, open) + out.slice(open + 2)
        open = -1
      } else {
        if (!/[a-z\d]$/i.test(before) && /^[\p{L}\p{N}`"'([“‘]/u.test(after)) open = out.length
        out += "**"
      }
      at += 2
    } else {
      out += line[at++]
    }
  }
  return out
}

/** A note as one sentence, without the signs of Markdown. */
export const unmarked = (text: string) =>
  text
    .replace(/^\s*[-*] /, "")
    .replace(/^\s*#+ /gm, "")
    .split("\n")
    .map(withoutPairs)
    .join("\n")
    .replace(/([.:;!?,]?)\s*\n\s*[-*] /g, (_, end) => `${end || ";"} `)

/** What a note is called on the map: what tells it from others, without what most of them begin with. */
export function nameOf(sentence: string) {
  const plain = unmarked(sentence)
    .replace(/["“”]/g, "")
    .replace(/ ?\([^)]*\)/g, "")
  const name = BEGINNINGS.reduce((left, begin) => left.replace(begin, ""), plain.trim()).replace(/[.。]$/, "")
  if (name.length < 3) return unmarked(sentence)
  const isPlace = /^\S*[:/\\]\S/.test(name)
  return isPlace ? name : name.replace(/^./u, (first) => first.toUpperCase())
}

/** The end of a word that may go on. Chinese and Japanese can be cut anywhere. */
const OPEN_END = /(?:(?![\p{Script=Han}\p{Script=Hiragana}\p{Script=Katakana}])[\p{L}\p{N}])*$/u

/**
 * For each of these names, how much of its beginning another one has too. A shortened name that ends before that says
 * nothing, so then its beginning is left out instead.
 */
export function alike(names: string[]) {
  const sorted = names.map((name, at) => ({ name, at })).sort((a, b) => (a.name < b.name ? -1 : 1))
  const shared = new Array<number>(names.length).fill(0)
  sorted.slice(1).forEach(({ name, at }, i) => {
    const before = sorted[i]
    let same = 0
    while (same < name.length && name[same] === before.name[same]) same++
    if (/[\p{L}\p{N}]/u.test(name[same] ?? "") || /[\p{L}\p{N}]/u.test(before.name[same] ?? ""))
      same = name.slice(0, same).search(OPEN_END)
    shared[at] = Math.max(shared[at], same)
    shared[before.at] = Math.max(shared[before.at], same)
  })
  // One that is only a beginning of another has nothing else to show.
  return shared.map((same, at) => (same < names[at].length ? same : 0))
}

const words = new Intl.Segmenter(undefined, { granularity: "word" })
/** So many words say what a name is about, and with less than so many a name says nothing. */
const SUBJECT = 2
const LEAST = 3

/**
 * A name whose first `shared` letters another one has too, without most of these, "Offline charts… 25 kilometres around a
 * harbour". Less than its first `least` letters say no more than before. Null where nothing can be left out.
 */
export function apart(name: string, shared: number) {
  const common = wordsOf(name.slice(0, shared))
  const last = common.findIndex((word, i) => i >= SUBJECT - 1 && mayEnd(word))
  if (last < 0 || last === common.length - 1) return null
  const subject = name.slice(0, common[last].index + common[last].segment.length)
  return upTo(`${subject}… ${name.slice(shared)}`, Math.max(last + 1, LEAST - 1))
}

/** Only what the other one does not have, "…25 kilometres around a harbour". This is for names below each other. */
export const onlyItsOwn = (name: string, shared: number) => upTo(`…${name.slice(shared).trimStart()}`, 0)

const wordsOf = (text: string) => [...words.segment(text)].filter(({ isWordLike }) => isWordLike)

function upTo(text: string, word: number) {
  const enough = wordsOf(text).slice(word).find(mayEnd)
  return enough ? { text, least: enough.index + enough.segment.length } : null
}

/** After one of these a sentence sounds broken off. */
const LOOSE = /^(an?|the|of|in|on|at|to|by|for|from|with|and|or|is|are|as|that|than|its?|his|her|their|\d+)$/i

/** Whether a sentence may be cut after this piece of it. */
export const mayEnd = ({ segment, isWordLike }: Intl.SegmentData) =>
  isWordLike === undefined || (isWordLike && !LOOSE.test(segment))

/** The first words of a sentence, cut between words. */
export function short(text: string, max = 30) {
  if (text.length <= max) return text.replace(/\.$/, "")
  const cut = text.slice(0, max + 1)
  const end = cut.lastIndexOf(" ")
  return `${cut.slice(0, end > max / 2 ? end : max).replace(/[,;:.]$/, "")}…`
}
