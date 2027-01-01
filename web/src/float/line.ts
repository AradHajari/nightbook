import type { Activity } from "../api/types"

/** One lookup in this time is shown. */
const QUIET = 30_000
/** An agent that looks up more than this in that time is left alone for a while. */
const MANY = 3
const LEFT_ALONE = 60_000
const SAME_AGAIN = 5 * 60_000

/** What the window shows: all that was saved or forgotten together, or one lookup, or one that was moved. */
export type Turn = { kind: "saved" | "forgotten" | "found" | "moved"; activities: Activity[] }

const KIND = { remember: "saved", forget: "forgotten", recall: "found", move: "moved" } as const

/** What something new changes: another turn, or more in this one. */
export type Change = "next" | "more" | null

/**
 * Decides what is worth a window, and in which order. What was saved or forgotten always is. The rest is only shown
 * when there is nothing else, and not too often: an agent that sorts the memory moves dozens.
 */
export class Line {
  current: Turn | null = null
  private saved: Activity[] = []
  private forgotten: Activity[] = []
  private small: Activity | null = null
  private lastSmall = -Infinity
  private times: number[] = []
  private quietUntil = -Infinity
  private readonly results = new Map<string, number>()

  add(activity: Activity, now: number): Change {
    const kind = KIND[activity.tool]
    // What only may matter is in the chat's card, and no news.
    if (!activity.notes.length || activity.near) return null
    if (kind === "saved" || kind === "forgotten") {
      const isShown = this.current?.kind === kind
      const line = isShown ? this.current!.activities : this[kind]
      if (line.some((one) => one.notes[0].id === activity.notes[0].id)) return null
      line.push(activity)
      return isShown ? "more" : "next"
    }
    if (!this.isWorthIt(activity, now)) return null
    this.small = activity
    this.lastSmall = now
    this.results.set(resultOf(activity), now)
    return "next"
  }

  next(): Turn | null {
    const small = this.small
    this.small = null
    this.current = null
    for (const kind of ["saved", "forgotten"] as const) {
      if (!this[kind].length) continue
      this.current = { kind, activities: this[kind] }
      this[kind] = []
      return this.current
    }
    if (small) this.current = { kind: KIND[small.tool], activities: [small] }
    return this.current
  }

  private isWorthIt(activity: Activity, now: number) {
    this.times = [...this.times.filter((at) => now - at < QUIET), now]
    if (this.times.length > MANY) this.quietUntil = now + LEFT_ALONE
    if (now < this.quietUntil || now - this.lastSmall < QUIET) return false
    if (this.current || this.small || this.saved.length || this.forgotten.length) return false
    return now - (this.results.get(resultOf(activity)) ?? -Infinity) >= SAME_AGAIN
  }
}

const resultOf = ({ tool, agent, notes }: Activity) =>
  JSON.stringify([tool, agent, notes.map(({ id }) => id).sort()])
