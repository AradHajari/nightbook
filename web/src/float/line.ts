import type { Activity } from "../api/types"

/** One lookup in this time is shown. */
const QUIET = 30_000
/** An agent that looks up more than this in that time is left alone for a while. */
const MANY = 3
const LEFT_ALONE = 60_000
const SAME_AGAIN = 5 * 60_000

/** What the window shows: all that was saved or forgotten together, or one plan, one lookup, or one that was moved. */
export type Turn = { kind: "saved" | "forgotten" | "found" | "moved" | "plan"; activities: Activity[] }

const KIND = {
  remember: "saved",
  forget: "forgotten",
  recall: "found",
  move: "moved",
  rearrange: "plan",
} as const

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
  private plans: Activity[] = []
  private small: Activity | null = null
  private lastSmall = -Infinity
  private times: number[] = []
  private quietUntil = -Infinity
  private readonly results = new Map<string, number>()

  add(activity: Activity, now: number): Change {
    const { tool, plan } = activity
    const kind = KIND[tool]
    // One that was only added to a plan is not news.
    const isNew = plan && (tool === "rearrange" || plan.groups.length === 1)
    if (isNew) this.plans.push(activity)
    // What was saved is shown as such, and then the plan with the one that it takes the place of.
    if (plan && kind !== "saved") return isNew && !this.isBusy ? "next" : null
    // What only may matter is in the chat's card, and no news.
    if (!activity.notes.length || activity.near) return null
    if (kind === "saved" || kind === "forgotten") {
      const isShown = this.current?.kind === kind
      const line = isShown ? this.current!.activities : this[kind]
      if (line.some((one) => one.notes[0].id === activity.notes[0].id)) return null
      line.push(activity)
      if (isShown) return "more"
      // A plan comes only once, so it is not taken away before the person saw it.
      return this.current?.kind === "plan" ? null : "next"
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
    const plan = this.plans.shift()
    if (plan) this.current = { kind: "plan", activities: [plan] }
    else if (small) this.current = { kind: KIND[small.tool], activities: [small] }
    return this.current
  }

  /** Something is shown that waits for an answer. */
  private get isBusy() {
    return this.current !== null && this.current.kind !== "found" && this.current.kind !== "moved"
  }

  private isWorthIt(activity: Activity, now: number) {
    this.times = [...this.times.filter((at) => now - at < QUIET), now]
    if (this.times.length > MANY) this.quietUntil = now + LEFT_ALONE
    if (now < this.quietUntil || now - this.lastSmall < QUIET) return false
    if (this.current || this.small || this.plans.length || this.saved.length || this.forgotten.length)
      return false
    return now - (this.results.get(resultOf(activity)) ?? -Infinity) >= SAME_AGAIN
  }
}

const resultOf = ({ tool, agent, notes }: Activity) =>
  JSON.stringify([tool, agent, notes.map(({ id }) => id).sort()])
