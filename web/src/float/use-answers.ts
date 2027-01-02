import { useState } from "react"
import { api } from "../api/client"

/** What became of a memory on a card: taken back by the person, or approved because the time ran out. */
export type Answer = "undone" | "approved" | "failed"

export function useAnswers() {
  const [answers, setAnswers] = useState<ReadonlyMap<string, Answer>>(new Map())
  const say = (id: string, answer: Answer) => setAnswers((old) => new Map(old).set(id, answer))

  const undo = async (id: string) => {
    say(id, "undone")
    await api.mark([{ id, field: "hidden", on: true }]).catch(() => say(id, "failed"))
  }
  /** Says whether it was approved. Another one may have come to disagree with it meanwhile, and then it was not. */
  const approveItself = async (id: string) => {
    try {
      await api.mark([{ id, field: "accepted", on: true }])
      const { note } = await api.note(id)
      if (note.accepted) say(id, "approved")
      return note.accepted
    } catch {
      say(id, "failed")
      return true
    }
  }
  return { answers, undo, approveItself }
}
