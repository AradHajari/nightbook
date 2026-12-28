import type { Activity } from "../api/types"

/** One lookup in this time is shown. */
const QUIET = 30_000
/** An agent that looks up more than this in that time is left alone for a while. */
const MANY = 3
const LEFT_ALONE = 60_000
const SAME_AGAIN = 5 * 60_000

/** What the window shows: new notes, all those that came together, or one lookup. */
export type Turn = { kind: "notes" | "found"; activities: Activity[] }

/** What something new changes: another turn, or more in this one. */
export type Change = "next" | "more" | null

/**
 * Decides what is worth a window, and in which order. New notes always are. A lookup is only shown when nothing else is,
 * and not too often.
 */
export class Line {
  current: Turn | null = null
  private notes: Activity[] = []
  private found: Activity | null = null
  private lastFound = -Infinity
  private lookups: number[] = []
  private quietUntil = -Infinity
  private readonly results = new Map<string, number>()

  add(activity: Activity, now: number): Change {
    const isShowingNotes = this.current?.kind === "notes"
    if (activity.tool === "remember") {
      const line = isShowingNotes ? this.current!.activities : this.notes
      if (line.some((one) => one.notes[0] === activity.notes[0])) return null
      line.push(activity)
      return isShowingNotes ? "more" : "next"
    }
    if (!this.isWorthIt(activity, now)) return null
    this.found = activity
    this.lastFound = now
    this.results.set(resultOf(activity), now)
    return "next"
  }

  next(): Turn | null {
    const [notes, found] = [this.notes, this.found]
    this.notes = []
    this.found = null
    if (notes.length) this.current = { kind: "notes", activities: notes }
    else this.current = found && { kind: "found", activities: [found] }
    return this.current
  }

  private isWorthIt(activity: Activity, now: number) {
    if (activity.tool !== "recall") return false
    this.lookups = [...this.lookups.filter((at) => now - at < QUIET), now]
    if (this.lookups.length > MANY) this.quietUntil = now + LEFT_ALONE
    if (now < this.quietUntil || activity.weak) return false
    if (!activity.notes.length && !activity.sessions.length) return false
    if (this.current || this.notes.length || this.found || now - this.lastFound < QUIET) return false
    return now - (this.results.get(resultOf(activity)) ?? -Infinity) >= SAME_AGAIN
  }
}

const resultOf = ({ agent, project, notes, sessions }: Activity) =>
  JSON.stringify([agent, project, [...notes].sort(), [...sessions].sort()])
