import type { Activity } from "../api/types"

/** One lookup in this time is shown. */
const QUIET = 30_000
/** An agent that looks up more than this in that time is left alone for a while. */
const MANY = 3
const LEFT_ALONE = 60_000
const SAME_AGAIN = 5 * 60_000

/** What the window shows: all that was saved together, or what one call changed or found. */
export type Turn = { kind: "saved" | "found" | "change"; activities: Activity[] }

/** What something new changes: another turn, or more in this one. */
export type Change = "next" | "more" | null

/**
 * Decides what is worth a window, and in which order. What was saved, changed or removed always is. The rest is only shown
 * when there is nothing else, and not too often: an agent that sorts the memory moves dozens.
 */
export class Line {
  current: Turn | null = null
  private saved: Activity[] = []
  private changes: Activity[] = []
  private small: Activity | null = null
  private lastSmall = -Infinity
  private times: number[] = []
  private quietUntil = -Infinity
  private readonly results = new Map<string, number>()

  add(activity: Activity, now: number): Change {
    const { tool, plan, notes, near } = activity
    if (plan && tool !== "move") {
      this.changes.push(activity)
      return this.isBusy ? null : "next"
    }
    // What only may matter is in the chat's card, and no news.
    if (!notes.length || near) return null
    if (tool === "remember") {
      const isShown = this.current?.kind === "saved"
      const line = isShown ? this.current!.activities : this.saved
      if (line.some((one) => one.notes[0].id === notes[0].id)) return null
      line.push(activity)
      if (isShown) return "more"
      // A change comes only once, so it is not taken away before the person saw it.
      return this.isBusy ? null : "next"
    }
    if (!this.isWorthIt(activity, now)) return null
    this.small = activity
    this.lastSmall = now
    this.results.set(resultOf(activity), now)
    return "next"
  }

  next(): Turn | null {
    const { small, saved } = this
    this.small = null
    this.saved = []
    const change = saved.length ? undefined : (this.changes.shift() ?? (small?.plan && small))
    if (saved.length) this.current = { kind: "saved", activities: saved }
    else if (change) this.current = { kind: "change", activities: [change] }
    else this.current = small && { kind: "found", activities: [small] }
    return this.current
  }

  /** Something is shown that can be undone. */
  private get isBusy() {
    return this.current !== null && this.current.kind !== "found"
  }

  private isWorthIt(activity: Activity, now: number) {
    this.times = [...this.times.filter((at) => now - at < QUIET), now]
    if (this.times.length > MANY) this.quietUntil = now + LEFT_ALONE
    if (now < this.quietUntil || now - this.lastSmall < QUIET) return false
    if (this.current || this.small || this.changes.length || this.saved.length) return false
    return now - (this.results.get(resultOf(activity)) ?? -Infinity) >= SAME_AGAIN
  }
}

const resultOf = ({ tool, agent, notes }: Activity) =>
  JSON.stringify([tool, agent, notes.map(({ id }) => id).sort()])
