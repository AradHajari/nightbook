import { useState } from "react"
import { api } from "../api/client"
import { useVixiMemory } from "../vixi-memory"
import { Failed } from "../parts/parts"
import { Stage } from "../parts/stage"
import { go } from "../route"
import { useAct } from "./use-act"

const toSettings = () => go({ page: "settings", at: "computers" })

/** The words are shown after the reason for them. New ones wait here until they are written down. */
export function Recovery({ onClose = toSettings }: { onClose?: () => void }) {
  const { state } = useVixiMemory()
  const { act, problem } = useAct()
  const [words, setWords] = useState<string | null>(null)
  const sharing = state.value?.sharing
  const isNew = sharing?.wordsWait

  if (words) {
    return <WriteDown words={words} onClose={onClose} onDone={() => go({ page: "home" })} />
  }
  return (
    <Stage
      title={isNew ? "You have new recovery words" : "If you lose every computer"}
      lead={
        isNew
          ? `The old ones no longer work. ${sharing?.on ? "Nothing is shared until the new ones are written down. " : ""}Take a pen.`
          : "These 24 words are the only way to bring your memory back. Nobody else has them. Take a pen."
      }
      onClose={onClose}
    >
      {problem && <Failed problem={problem} />}
      <div className="actions">
        <button
          className="button strong big"
          onClick={() => act(async () => setWords((await api.recovery()).words))}
        >
          Show the words
        </button>
        <button className="button big" onClick={onClose}>
          Later
        </button>
      </div>
    </Stage>
  )
}

const PAPER = "On paper, in this order. Keep them away from your computers."

type WriteProps = {
  words: string
  title?: string
  lead?: string
  step?: [now: number, all: number]
  onClose?: () => void
  onDone: () => void
}

/** Shows the words until the person says that they are on paper. */
export function WriteDown({
  words,
  title = "Write these down",
  lead = PAPER,
  step,
  onClose,
  onDone,
}: WriteProps) {
  const { act, problem, busy } = useAct()
  const saved = async () => {
    if (await act(api.recoverySaved)) onDone()
  }
  return (
    <Stage title={title} lead={lead} step={step} onClose={onClose}>
      <ol className="recovery-words" translate="no">
        {words
          .trim()
          .split(/\s+/)
          .map((word, i) => (
            <li key={i}>{word}</li>
          ))}
      </ol>
      {problem && <Failed problem={problem} />}
      <div className="actions">
        <button className="button strong big" disabled={busy} onClick={saved}>
          I wrote them down
        </button>
      </div>
    </Stage>
  )
}
