import { useRef, useState } from "react"
import { api } from "../api/client"
import type { Around, Mark, Note } from "../api/types"
import { backFrom } from "../marks"

/** `waits`: an answer was taken back, so now only the person decides. */
export type Answer = "approved" | "forgotten" | "waits" | "failed"
export type Answers = ReadonlyMap<string, Answer>

/** What the person, or the time that ran out, said about each memory of a card. */
export function useAnswers() {
  const [answers, setAnswers] = useState<Answers>(new Map())
  const back = useRef(new Map<string, Mark[]>())
  const last = useRef<Promise<unknown>>(Promise.resolve())
  const say = (id: string, answer: Answer) => setAnswers((old) => new Map(old).set(id, answer))
  /** One after the other, or an undo that is faster than the program would not know what to take back. */
  const next = <T>(work: () => Promise<T>): Promise<T> => {
    const done = last.current.then(work)
    last.current = done
    return done
  }

  const decide = ({ id, changed }: Note, field: "confirmed" | "hidden") => {
    say(id, field === "confirmed" ? "approved" : "forgotten")
    return next(async () => {
      try {
        const marks: Mark[] = [{ id, field, on: true, changed }]
        const { hid } = await api.mark(marks)
        back.current.set(id, backFrom(marks, hid))
      } catch {
        say(id, "failed")
      }
    })
  }
  /** Says whether it was approved. Another one may have come to disagree with it meanwhile, and then it was not. */
  const approveItself = (id: string) =>
    next(async () => {
      try {
        const marks: Mark[] = [{ id, field: "accepted", on: true }]
        await api.mark(marks)
        back.current.set(id, backFrom(marks, []))
        const { note } = await api.note(id)
        if (note.accepted) say(id, "approved")
        return note.accepted
      } catch {
        say(id, "failed")
        return true
      }
    })
  /** `theirs` takes back what the agent did, where the person said nothing yet. */
  const undo = (id: string, theirs?: Mark[]) => {
    say(id, "waits")
    return next(async () => {
      const marks = back.current.get(id) ?? theirs
      // What did not work has nothing to take back.
      if (!marks) return setAnswers((old) => (old.get(id) === "failed" ? new Map(old).set(id, "waits") : old))
      try {
        await api.mark(marks)
        back.current.delete(id)
      } catch {
        say(id, "failed")
      }
    })
  }
  return { answers, decide, approveItself, undo }
}

/** Everything looks as the person decided, before the program says so. */
export function answered(around: Around, answers: Answers): Around {
  const now = (note: Note): Note => {
    const answer = answers.get(note.id)
    if (answer === "waits") return { ...note, confirmed: false, accepted: false, hidden: false }
    if (answer === "approved") return { ...note, confirmed: true, hidden: false }
    return { ...note, hidden: note.hidden || answer === "forgotten" }
  }
  return {
    ...around,
    notes: around.notes.map(({ note, newer }) => ({ note: now(note), newer: newer && now(newer) })),
  }
}
