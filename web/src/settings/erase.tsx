import { useState } from "react"
import { api, asProblem, type Problem } from "../api/client"
import type { Toll } from "../api/types"
import { useLive } from "../api/use-live"
import { useVixiMemory } from "../vixi-memory"
import { Dialog, Failed, Loading } from "../parts/parts"
import { Written } from "../parts/written"
import { count, join } from "../words"

/** What is erased for good: a memory, a message, a chat, or all chats of a folder. */
export type Erased = { id: string; what: "memory" | "message" | "chat" | "folder"; words: string }

const memories = (n: number) => count(n, "memory", "memories")

export function EraseDialog({ id, what, words, onClose }: Erased & { onClose: () => void }) {
  const { actions, names } = useVixiMemory()
  const { value: toll, problem: unknown, again } = useLive(`toll:${id}`, ["memory"], () => api.toll(id))
  const [withNotes, setWithNotes] = useState(false)
  const [problem, setProblem] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)
  // What was not erased is read once more, so that the second yes is to what goes now.
  const [refused, setRefused] = useState<Toll | null>(null)
  const isOld = toll === refused && !unknown

  const erase = async () => {
    setBusy(true)
    setProblem(null)
    try {
      await actions.erase(id, withNotes, toll!.state)
      onClose()
    } catch (cause) {
      setProblem(asProblem(cause))
      setBusy(false)
      setRefused(toll)
      again()
    }
  }
  const older = (withNotes ? toll?.againWithNotes : toll?.again) ?? []
  const where = names.manyComputers ? "on all your computers" : "on this computer"
  const title = {
    memory: "Erase this memory for good?",
    message: "Erase this message for good?",
    chat: "Erase this chat for good?",
    folder: "Erase these chats for good?",
  }[what]
  return (
    <Dialog title={title} onClose={onClose}>
      {problem && <Failed problem={problem} />}
      <blockquote className="erased-words" dir="auto" tabIndex={0}>
        <Written text={words} />
      </blockquote>
      {toll ? (
        <>
          <p>
            Erases {sayToll(toll, what)}, {where}. This cannot be undone.
          </p>
          {toll.goes.length > 0 && <Texts name="These go" texts={toll.goes} />}
          {toll.taken.length > 0 && (
            <>
              <label className="check">
                <input
                  type="checkbox"
                  checked={withNotes}
                  onChange={(event) => setWithNotes(event.target.checked)}
                />
                {`Also ${memories(toll.taken.length)} that came from it`}
              </label>
              <Texts name="These memories" texts={toll.taken} />
            </>
          )}
          {toll.alike.length > 0 && (
            <>
              <p className="quiet">
                {toll.alike.length === 1
                  ? "Another memory has some of the same words, and stays:"
                  : `${toll.alike.length} other memories have some of the same words, and stay:`}
              </p>
              <Texts name="These stay" texts={toll.alike} />
            </>
          )}
          {older.length > 0 && (
            <>
              <p className="quiet">
                {older.length === 1 ? "This older memory counts again:" : "These older memories count again:"}
              </p>
              <Texts name="These count again" texts={older} />
            </>
          )}
        </>
      ) : unknown ? (
        <Failed problem={unknown} again={again} />
      ) : (
        <Loading />
      )}
      <div className="actions">
        <button className="button danger" disabled={busy || !toll || isOld} onClick={erase}>
          Erase for good
        </button>
        <button className="button" onClick={onClose} data-safe>
          Cancel
        </button>
      </div>
    </Dialog>
  )
}

/** What is long scrolls, also with the keys. */
function Texts({ name, texts }: { name: string; texts: string[] }) {
  return (
    <ul className="erased-words" aria-label={name} tabIndex={0}>
      {texts.map((text, nth) => (
        <li key={nth} dir="auto">
          <Written text={text} />
        </li>
      ))}
    </ul>
  )
}

/** What goes in any case, in numbers. The memories stand below it. */
function sayToll({ sessions, messages, forgotten, goes }: Toll, what: Erased["what"]) {
  const some = forgotten > 0 && forgotten < sessions ? ` (${forgotten} forgotten)` : ""
  const itself = {
    memory: "this memory",
    message: "this message",
    chat: `this chat with its ${count(messages, "message")}`,
    folder: sessions > 0 && count(sessions, "chat") + some,
  }[what]
  const parts = [itself, goes.length > 0 && memories(goes.length)]
  return join(parts.filter((part) => part !== false)) || "everything in it"
}
