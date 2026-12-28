import { useState } from "react"
import { api, asProblem, type Problem } from "../api/client"
import type { Toll } from "../api/types"
import { useLive } from "../api/use-live"
import { useNightbook } from "../nightbook"
import { Dialog, Failed, Loading } from "../parts/parts"
import { go } from "../route"
import { count, join } from "../words"
import { Written } from "./prose"

type Props = {
  id: string
  title: string
  /** What is erased when it is not a whole project. */
  what?: "note" | "conversation"
  /** The words themselves, so that nobody erases the wrong ones. */
  words?: string
  onClose: () => void
}

export function EraseDialog({ id, title, what, words, onClose }: Props) {
  const { actions, names } = useNightbook()
  const { value: toll, problem: unknown, again } = useLive(`toll:${id}`, ["memory"], () => api.toll(id))
  const [notes, setNotes] = useState(false)
  const [problem, setProblem] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)

  const erase = async () => {
    setBusy(true)
    setProblem(null)
    try {
      await actions.erase(id, notes, toll!.state)
      onClose()
      go({ page: "home" })
    } catch (cause) {
      setProblem(asProblem(cause))
      setBusy(false)
      again()
    }
  }
  const older = (notes ? toll?.againWithNotes : toll?.again) ?? []
  const where = names.manyComputers ? "on all your computers" : "on this computer"
  return (
    <Dialog title={title} onClose={onClose}>
      {problem && (
        <div ref={toTop}>
          <Failed problem={problem} />
        </div>
      )}
      {words && (
        <blockquote className="erased-words" dir="auto">
          <Written text={words} />
        </blockquote>
      )}
      {toll ? (
        <>
          <p>
            Erases {sayToll(toll, what)}, {where}. This cannot be undone.
          </p>
          {what !== "note" && (
            <p className="quiet">
              {what
                ? "If the conversation still goes on, the rest of it is not remembered either."
                : "New conversations there will be remembered, but not the rest of one that still goes on."}
            </p>
          )}
          {toll.taken.length > 0 && (
            <>
              <label className="check">
                <input type="checkbox" checked={notes} onChange={(event) => setNotes(event.target.checked)} />
                {what
                  ? `Also ${count(toll.taken.length, "note")} that came from this conversation and ${quote(toll.taken)} it`
                  : `Also ${count(toll.taken.length, "note")} elsewhere that came from these conversations and ${quote(toll.taken)} them`}
              </label>
              <Notes name="These notes" texts={toll.taken} />
            </>
          )}
          {toll.alike.length > 0 && (
            <>
              <p className="quiet">
                {toll.alike.length === 1
                  ? "Another note has some of the same words, and stays:"
                  : `${toll.alike.length} other notes have some of the same words, and stay:`}
              </p>
              <Notes name="These stay" texts={toll.alike} />
            </>
          )}
          {older.length > 0 && (
            <>
              <p className="quiet">
                {older.length === 1 ? "This older note counts again:" : "These older notes count again:"}
              </p>
              <Notes name="These count again" texts={older} />
            </>
          )}
        </>
      ) : unknown ? (
        <Failed problem={unknown} again={again} />
      ) : (
        <Loading />
      )}
      <div className="actions">
        <button className="button danger" disabled={busy || !toll} onClick={erase}>
          Erase for good
        </button>
        <button className="button" onClick={onClose} data-safe>
          Cancel
        </button>
      </div>
    </Dialog>
  )
}

/** What goes may have changed and be longer now. So the reason stands first, and is read before it. */
const toTop = (reason: HTMLElement | null) => reason?.closest("dialog")!.scrollTo(0, 0)

function Notes({ name, texts }: { name: string; texts: string[] }) {
  return (
    <ul className="erased-words" aria-label={name}>
      {texts.map((text, nth) => (
        <li key={nth} dir="auto">
          <Written text={text} />
        </li>
      ))}
    </ul>
  )
}

function quote(notes: string[]) {
  return notes.length === 1 ? "quotes" : "quote"
}

/** What goes in any case, in numbers. */
export function sayToll({ sessions, messages, notes }: Toll, what?: "note" | "conversation") {
  if (what === "note") return "this note"
  if (what === "conversation") return `this conversation with its ${count(messages, "message")}`
  const parts = [sessions && count(sessions, "conversation"), notes && count(notes, "note")]
  return join(parts.filter((part) => part !== 0)) || "everything in it"
}
