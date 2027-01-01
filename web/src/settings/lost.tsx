import { useState, type FormEvent } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { Lost, State, Way } from "../api/types"
import { Failed, Loading, Said } from "../parts/parts"
import { Stage } from "../parts/stage"
import { go, goBack } from "../route"
import { count, join, onDay } from "../words"
import { LeftThere, Unread } from "./leaving"
import { WriteDown } from "./recovery"
import { useAct } from "./use-act"
import { Ways } from "./ways"

const WORDS = 24
/** What was found, and where. A computer that shares already looks where it shares. */
type Finding = { way: Way | null; found: Lost[] }

/**
 * With the recovery words another computer takes the place of the first one: a new one that has nothing yet, or one of
 * the others. It looks, says what is there, makes new words, and only then changes something. `onDone`: it did.
 */
export function LostComputers({ state: { sharing }, onDone }: { state: State; onDone: () => void }) {
  // It stays what it was at the beginning, also when this computer has taken over.
  const [first] = useState(() =>
    sharing.on ? sharing.computers.find((one) => one.owner && !one.you) : undefined,
  )
  const isMember = first !== undefined
  const [step, setStep] = useState<"words" | "place" | "found" | "new" | "back">("words")
  const [words, setWords] = useState("")
  const [finding, setFinding] = useState<Finding | null>(null)
  const [fresh, setFresh] = useState("")
  /** Where the files are that this computer shared before, and the computers that ask whether it may be the owner. */
  const [left, setLeft] = useState<string[]>([])
  const [asking, setAsking] = useState<string[]>([])
  const [problem, setProblem] = useState<Problem | null>(null)
  const all = isMember ? 3 : 4

  const look = async (words: string, way: Way | null) => {
    const { found } = await api.look(words, way)
    const others = (lost: Lost) => lost.computers.filter(({ you }) => !you)
    setFinding({ way, found: found.map((lost) => ({ ...lost, computers: others(lost) })) })
    setStep("found")
  }
  const lookThere = async (way: Way) => {
    try {
      await look(words, way)
    } catch (cause) {
      const failed = asProblem(cause)
      if (failed.needs !== "words") throw failed
      setProblem(failed)
      setStep("words")
    }
  }
  const takeWords = async (words: string) => {
    setProblem(null)
    setWords(words)
    await api.checkWords(words)
    if (isMember) await look(words, null)
    else setStep("place")
  }

  if (step === "words") {
    return (
      <Stage
        step={[1, all]}
        title={isMember ? `Take over from ${first.name}` : "Bring your memory back"}
        lead={
          isMember
            ? "You need your 24 recovery words. After that this computer adds and removes the others."
            : "You need your 24 recovery words. The memory comes back to this computer, and this computer becomes the one that adds others."
        }
        onClose={goBack}
      >
        <WordsForm before={words} problem={problem} onWords={takeWords} />
      </Stage>
    )
  }
  if (step === "place") {
    return (
      <Stage
        step={[2, all]}
        title="Where did they share?"
        lead="Choose a way your computers used. The memory is still there."
        onClose={goBack}
      >
        {/* On the tailnet the memory was only on the computers themselves. */}
        <Ways onUse={lookThere} doing="Looking there" without="tailscale" />
        <button className="link below" onClick={() => setStep("words")}>
          Change the words
        </button>
      </Stage>
    )
  }
  if (step === "found" && finding) {
    return (
      <FoundThere
        step={[all - 1, all]}
        found={finding.found}
        doing={isMember ? "Take over" : "Bring it back"}
        onBack={() => setStep(isMember ? "words" : "place")}
        onTake={async (vault, keep, anyway) => {
          const { words: fresh, stays } = await api.recover(words, finding.way, vault, keep, anyway)
          const all = finding.found.find((lost) => lost.vault === vault)?.computers ?? []
          setFresh(fresh)
          setLeft(stays)
          setAsking(all.filter(({ id }) => keep.includes(id)).map(({ name }) => name))
          setStep("new")
          onDone()
        }}
      />
    )
  }
  if (step === "new") {
    return (
      <WriteDown
        words={fresh}
        step={[all, all]}
        title="Write down your new words"
        lead="The old ones no longer work. Your computers share again as soon as you have these on paper."
        onDone={() => {
          changedHere("all")
          setStep("back")
        }}
      />
    )
  }
  return (
    <Stage
      title={isMember ? "This computer took over" : "Your memory is back"}
      lead={isMember ? "You add and remove computers here now." : "From now on you add other computers here."}
    >
      {asking.length > 0 && (
        <p className="lead small">
          {`Open Vixi Memory on ${join(asking)} too and choose “That was me”. Then ${asking.length > 1 ? "they share" : "it shares"} again.`}
        </p>
      )}
      <LeftThere places={left} />
      <div className="actions">
        <button className="button strong big" onClick={() => go({ page: "home" })}>
          Open the map
        </button>
        <button className="button big" onClick={() => go({ page: "add" })}>
          Add a computer
        </button>
      </div>
    </Stage>
  )
}

type FormProps = { before: string; problem: Problem | null; onWords: (words: string) => Promise<void> }

function WordsForm({ before, problem, onWords }: FormProps) {
  const { act, problem: failed, busy } = useAct()
  const [text, setText] = useState(before)
  // Whoever wrote the words down with their numbers may copy them like that.
  const words = text.toLowerCase().match(/[a-z]+/g) ?? []
  const shown = failed ?? problem
  const next = (event: FormEvent) => {
    event.preventDefault()
    void act(() => onWords(words.join(" ")))
  }
  return (
    <form className="join" onSubmit={next}>
      <textarea
        aria-label="Recovery words"
        aria-describedby="word-count"
        rows={4}
        value={text}
        autoFocus
        spellCheck={false}
        autoComplete="off"
        autoCapitalize="none"
        onChange={(event) => setText(event.target.value)}
      />
      <p className="quiet" id="word-count">
        {words.length} of {WORDS} words
      </p>
      {shown && <Failed problem={shown} />}
      <button className="button strong big" disabled={busy || words.length !== WORDS}>
        Continue
      </button>
    </form>
  )
}

type FoundProps = {
  step: [now: number, all: number]
  found: Lost[]
  doing: string
  onBack: () => void
  onTake: (vault: string, keep: string[], anyway: boolean) => Promise<void>
}

/** What the words open. Nothing has changed yet, there or here. */
function FoundThere({ step, found, doing, onBack, onTake }: FoundProps) {
  const { act, problem, busy } = useAct()
  const [picked, setPicked] = useState<Lost | null>(found.length === 1 ? found[0] : null)
  /** The computers that are still there. `null`: not said yet, and without that nobody is removed. */
  const [keep, setKeep] = useState<string[] | null>(null)

  if (!picked) {
    return (
      <Stage step={step} title="Which memory is it?" lead="These words open more than one." onClose={goBack}>
        <div className="choices-big">
          {found.map((lost) => (
            <button key={lost.vault} onClick={() => setPicked(lost)}>
              {inside(lost)}
              <small>{join(lost.computers.map(({ name }) => name))}</small>
            </button>
          ))}
        </div>
      </Stage>
    )
  }
  const { vault, computers, missing } = picked
  const gone = keep ? computers.filter(({ id }) => !keep.includes(id)).map(({ name }) => name) : []
  const tick = (id: string) => {
    const others = keep?.filter((other) => other !== id) ?? []
    const next = keep?.includes(id) ? others : [...others, id]
    setKeep(next.length ? next : null)
  }
  const take = (anyway: boolean) => act(() => onTake(vault, keep ?? [], anyway))
  const isNone = keep?.length === 0
  const back = () => {
    if (found.length === 1) return onBack()
    setPicked(null)
    setKeep(null)
  }
  return (
    <Stage
      step={step}
      title={inside(picked)}
      lead="This is what is there. Nothing has changed yet."
      onClose={goBack}
    >
      {missing.length > 0 && (
        <div className="attention">
          {missing.map((text) => (
            <p key={text}>
              <Said>{text}</Said>
            </p>
          ))}
          <p className="quiet">What is only there does not come back.</p>
        </div>
      )}
      {computers.length > 0 && (
        <fieldset className="keep">
          <legend>Which computers do you still have?</legend>
          {computers.map(({ id, name, seen }) => (
            <label className="check" key={id}>
              <input type="checkbox" checked={keep?.includes(id) ?? false} onChange={() => tick(id)} />
              <span>
                {name}
                <small>Last heard from {onDay(seen)}</small>
              </span>
            </label>
          ))}
          <label className="check">
            <input type="checkbox" checked={isNone} onChange={() => setKeep(isNone ? null : [])} />
            None of them
          </label>
          <small>The others are removed. They get nothing new from now on.</small>
        </fieldset>
      )}
      {problem && <Unread problem={problem} busy={busy} go={take} />}
      {busy && <Loading>Making new recovery words</Loading>}
      <div className="actions">
        <button className="button big" disabled={busy} onClick={back}>
          Back
        </button>
        <button
          className="button strong big"
          disabled={busy || (keep === null && computers.length > 0)}
          onClick={() => take(false)}
        >
          {gone.length ? `${doing}, and remove ${join(shorter(gone))}` : doing}
        </button>
      </div>
    </Stage>
  )
}

/** So many names fit on a button. */
const NAMED = 3
const shorter = (names: string[]) =>
  names.length > NAMED
    ? [...names.slice(0, NAMED - 1), count(names.length - NAMED + 1, "other computer")]
    : names

const inside = ({ sessions, notes }: Lost) =>
  [notes && count(notes, "memory", "memories"), sessions && count(sessions, "past chat")]
    .filter(Boolean)
    .join(", ") || "An empty memory"
