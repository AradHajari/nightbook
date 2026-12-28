import type { ReactNode } from "react"
import { api, type Problem } from "../api/client"
import type { Former, Sharing } from "../api/types"
import { useNightbook } from "../nightbook"
import { Failed, Said } from "../parts/parts"
import { go } from "../route"
import { count, join } from "../words"
import { useAct } from "./use-act"

/** Whether something about the other computers waits for the person. */
export function asksSomething({ problems, former, newOwner, wordsWait, routes }: Sharing) {
  const needsWords = problems.length > 0 || former.length > 0 || newOwner !== null || wordsWait
  return { computers: needsWords, ways: routes.some(({ error }) => error) }
}

/** What waits for the person, the most important first. */
export function Questions({ sharing }: { sharing: Sharing }) {
  return (
    <>
      {sharing.newOwner && <NewOwner {...sharing.newOwner} sharing={sharing} />}
      {sharing.problems.length > 0 && (
        <div className="attention">
          {sharing.problems.map((text) => (
            <p key={text}>
              <Said>{text}</Said>
            </p>
          ))}
        </div>
      )}
      {sharing.former.map((former) => (
        <LeftBehind key={former.id} former={former} />
      ))}
      {sharing.hasWords && !sharing.recoverySaved && (
        <div className="attention">
          <p>
            {sharing.wordsWait
              ? `Your new recovery words are not written down yet.${sharing.on ? " Nothing is shared until they are." : ""}`
              : "Write down your recovery words. They bring everything back if you lose all your computers."}
          </p>
          <button className="button small" onClick={() => go({ page: "recovery" })}>
            Show the words
          </button>
        </div>
      )}
    </>
  )
}

/** Whoever has the words can take over, so this is always a question. */
function NewOwner({ name, known, sharing }: { name: string; known: boolean; sharing: Sharing }) {
  const { act, problem, busy } = useAct()
  const answer = (accept: boolean) => act(() => api.allowOwner(accept))
  return (
    <Question
      problem={problem}
      text={
        known
          ? `${name} took over with your recovery words. Was that you?`
          : `A computer that is new to this one took over with your recovery words. It calls itself “${name}”. Was that you?`
      }
    >
      <p className="quiet">
        If it was, you add and remove computers there from now on.
        {sharing.on
          ? " Until you answer, nothing new goes from here to the others."
          : sharing.routes.length > 0 && " Then sharing goes on here too."}
      </p>
      <div className="actions">
        <button className="button small" disabled={busy} onClick={() => answer(true)}>
          That was me
        </button>
        <button className="button small" disabled={busy} onClick={() => answer(false)}>
          That was not me
        </button>
      </div>
    </Question>
  )
}

function LeftBehind({ former }: { former: Former }) {
  const { tell } = useNightbook()
  const { act, problem, busy } = useAct()
  const { id, name, had, notes, sessions, erasures, files } = former
  const inside = [
    notes && count(notes, "note"),
    sessions && count(sessions, "conversation"),
    erasures && count(erasures, "thing that it erased", "things that it erased"),
  ].filter((part) => part !== 0)
  const left = inside.length ? join(inside) : count(files, "file")
  const them = (notes + sessions + erasures || files) === 1 ? "it" : "them"
  const decide = async (add: boolean) => {
    if (await act(() => api.former(id, add))) tell(`What ${name} left is ${add ? "added" : "deleted"}`)
  }
  return (
    <Question
      problem={problem}
      text={`${name} was removed, and still had something for you: ${left}. Add ${them}, or delete ${them}?`}
    >
      {!had && (
        <p className="quiet">
          {name} was not with you any more, so somebody else may have written {them}.
        </p>
      )}
      <div className="actions">
        <button className="button small" disabled={busy} onClick={() => decide(true)}>
          Add {them}
        </button>
        <button className="button small danger" disabled={busy} onClick={() => decide(false)}>
          Delete {them}
        </button>
      </div>
    </Question>
  )
}

function Question(props: { text: string; problem: Problem | null; children: ReactNode }) {
  return (
    <div className="attention" role="group" aria-label={props.text}>
      <p>{props.text}</p>
      {props.children}
      {props.problem && <Failed problem={props.problem} />}
    </div>
  )
}
