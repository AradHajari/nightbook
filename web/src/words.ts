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

export function date(at: number, now = Date.now()) {
  if (!exists(at)) return "an unknown day"
  const sameYear = new Date(at).getFullYear() === new Date(now).getFullYear()
  return write(at, { day: "numeric", month: "long", ...(!sameYear && { year: "numeric" }) })
}

/** "today", "yesterday", "3 March", "3 March 2025" */
export function day(at: number, now = Date.now()) {
  if (!exists(at)) return date(at)
  const days = daysBefore(at, now)
  if (days === 0) return "today"
  return days === 1 ? "yesterday" : date(at, now)
}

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
export const titleOf = ({ title }: { title: string }) => unmarked(title) || "A chat without words"
export const messageOf = ({ text }: { text: string }) => unmarked(text) || "A message without words"

/** A short sentence is its own title, with its full stop or without. */
export const isOwnTitle = ({ title, text }: { title: string; text: string }) =>
  withoutStop(text) === withoutStop(title)
const withoutStop = (text: string) => text.trim().replace(/\.$/, "")

/** Where a memory is, as people read it. */
export const wayOf = (place: string[]) => place.join(" › ")

/** Where chats outside of any project took place. */
export const NO_PROJECT = "no project"

/** Short names for projects: the last part of the whole name, and the owner too where two would look the same. */
export function titles(projects: { name: string }[]) {
  const last = (name: string) => (name === NO_PROJECT ? "Other chats" : name.split("/").at(-1)!)
  const seen = new Map<string, number>()
  for (const { name } of projects) seen.set(last(name), (seen.get(last(name)) ?? 0) + 1)
  return (name: string) =>
    (seen.get(last(name)) ?? 0) > 1 ? name.split("/").slice(-2).join("/") : last(name)
}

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

/** The first words of a sentence, cut between words. */
export function short(text: string, max = 30) {
  if (text.length <= max) return text.replace(/\.$/, "")
  const cut = text.slice(0, max + 1)
  const end = cut.lastIndexOf(" ")
  return `${cut.slice(0, end > max / 2 ? end : max).replace(/[,;:.]$/, "")}…`
}
