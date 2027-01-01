import { useEffect, useState, type ClipboardEvent, type FormEvent } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { JoinHelp, Pairing, Way } from "../api/types"
import { useLive } from "../api/use-live"
import { keep } from "../kept"
import { useVixiMemory } from "../vixi-memory"
import { Command, CopyButton, Failed, Field, Loading, OPEN, Said, useFilled } from "../parts/parts"
import { Stage } from "../parts/stage"
import { go, goBack } from "../route"
import { clock, join } from "../words"
import { LeftThere, Unread } from "./leaving"
import { useAct } from "./use-act"
import { Ways, WHOLE_PATH } from "./ways"

function usePairing() {
  const live = useLive<Pairing>("pairing", ["sharing"], api.pairing)
  const [problem, setProblem] = useState<Problem | null>(null)
  const [busy, setBusy] = useState(false)

  /** Does something and shows the pairing it answers with at once. Answers with what went wrong. */
  const run = async (work: () => Promise<Pairing | null>) => {
    setProblem(null)
    setBusy(true)
    try {
      const pairing = await work()
      if (pairing) live.change(() => pairing)
      changedHere("sharing")
      return null
    } catch (cause) {
      const failed = asProblem(cause)
      setProblem(failed)
      return failed
    } finally {
      setBusy(false)
    }
  }
  // Whoever has two computers with one memory does not need the first steps any more.
  const isDone = live.value?.stage === "done"
  useEffect(() => {
    if (isDone) keep({ started: true })
  }, [isDone])
  return { pairing: live.value, problem: problem ?? live.problem, again: live.again, busy, run }
}

/** Somebody who adds a computer now means another one. */
const isOver = ({ stage }: Pairing) => stage === "failed" || stage === "done"

/** Gives up while the other computer has not answered, or says that the numbers differ. */
const refuse = async () => (await api.answer(false), null)

/** On the first computer: pick a way, give the code, compare the numbers. */
export function AddComputer({ onClose }: { onClose: () => void }) {
  const { pairing, problem, again, busy, run } = usePairing()
  const { state } = useVixiMemory()
  const [choosing, setChoosing] = useState(false)
  /** Where the files are that this computer shared before it began anew. */
  const [left, setLeft] = useState<string[]>([])
  /** The person went back from the code. That it does not work any more is no news, nor is what ended before. */
  const [isBack, setBack] = useState<boolean | null>(null)
  if (isBack === null && pairing) setBack(isOver(pairing))
  const sharing = state.value?.sharing
  if (!pairing || !sharing) {
    return (
      <NotYet problem={problem ?? state.problem} again={() => (again(), state.again())} onClose={onClose} />
    )
  }

  const invite = async () => {
    // What ended before is still there when no new code comes.
    const failed = await run(api.invite)
    setBack(failed !== null)
  }
  const start = async (way: Way) => {
    // The list stays until the code is there, although the way counts already.
    setChoosing(true)
    try {
      setLeft((await api.addRoute(way)).stays)
      await invite()
    } finally {
      setChoosing(false)
    }
  }
  if (pairing.role === "owner" && pairing.stage !== "none" && !isBack) {
    return (
      <PairingStage
        pairing={pairing}
        problem={problem}
        busy={busy}
        run={run}
        again={invite}
        saved={sharing.recoverySaved}
        left={left}
        onBack={() => (setBack(true), void run(refuse))}
        onClose={onClose}
      />
    )
  }
  if (choosing || !sharing.on) {
    return (
      <Stage
        step={[1, 3]}
        title="How should they reach each other?"
        lead="Pick one. Everything is encrypted before it leaves this computer."
        onClose={onClose}
      >
        <Ways onUse={start} />
      </Stage>
    )
  }
  return (
    <Stage
      step={[1, 3]}
      title="Add a computer"
      lead={`You get a code to paste there. It works once, and the two meet over ${join(sharing.routes.map(({ label }) => label))}.`}
      onClose={onClose}
    >
      {problem && <Failed problem={problem} />}
      <button className="link below" onClick={() => go({ page: "way", known: null })}>
        Add another way
      </button>
      <div className="actions">
        <button className="button strong big" onClick={invite}>
          Get a code
        </button>
      </div>
    </Stage>
  )
}

/** One more way for the same computers. What another one uses already is known, except for its key. */
export function AddWay({ known }: { known: string | null }) {
  const { state } = useVixiMemory()
  const theirs = state.value?.sharing.known.find(({ label }) => label === known)
  const add = async (way: Way) => {
    await api.addRoute(way)
    changedHere("sharing")
    goBack()
  }
  if (theirs) {
    const { kind, label, computer, endpoint, region, bucket } = theirs
    return (
      <Stage
        title={`Add ${label}`}
        lead={`${computer} uses it. Here it needs a key, because keys never leave a computer.`}
        onClose={goBack}
      >
        <KeyForm onUse={(key) => add({ kind, s3: { endpoint, region, bucket, ...key } })} />
      </Stage>
    )
  }
  return (
    <Stage title="Add another way" lead="Each one steps in when another does not work." onClose={goBack}>
      <Ways onUse={add} />
    </Stage>
  )
}

function KeyForm({ onUse }: { onUse: (key: { key: string; secret: string }) => Promise<void> }) {
  const { act, problem, busy } = useAct()
  const { isFilled, asForm } = useFilled()
  const send = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const read = (name: string) => String(form.get(name)).trim()
    void act(() => onUse({ key: read("key"), secret: read("secret") }))
  }
  return (
    <form className="join" {...asForm} onSubmit={send}>
      <div className="fields">
        <Field name="key" label="Key" autoFocus />
        <Field name="secret" label="Secret" secret />
      </div>
      {problem && <Failed problem={problem} />}
      <button className="button strong big" disabled={busy || !isFilled}>
        Use it
      </button>
    </form>
  )
}

/** On the new computer: paste the code, compare the numbers. */
export function JoinComputer({ onClose }: { onClose: () => void }) {
  const { pairing, problem, again, busy, run } = usePairing()
  const [code, setCode] = useState("")
  const [asked, setAsked] = useState<Problem["needs"]>(null)
  const [help, setHelp] = useState<JoinHelp>({})
  const { isFilled, asForm } = useFilled()
  const [isBack, setBack] = useState<boolean | null>(null)
  if (isBack === null && pairing) setBack(pairing.stage === "done")
  // The program says that the memory changed only when it shares the next time.
  const done = pairing?.role === "new" && pairing.stage === "done"
  useEffect(() => {
    if (done) changedHere("memory")
  }, [done])
  if (!pairing) return <NotYet problem={problem} again={again} onClose={goBack} />

  if (pairing.role === "new" && pairing.stage !== "none" && pairing.stage !== "failed" && !isBack) {
    const another = () => {
      setCode("")
      setBack(true)
      void run(refuse)
    }
    return (
      <PairingStage
        pairing={pairing}
        problem={problem}
        busy={busy}
        run={run}
        again={another}
        saved
        left={pairing.stays}
        onBack={another}
        onClose={onClose}
      />
    )
  }

  const change = (next: string) => {
    setCode(next)
    setAsked(null)
    setHelp({})
  }
  const join = async (text: string, help: JoinHelp = {}) => {
    setHelp(help)
    const failed = await run(() => api.join(text.trim(), help))
    setBack(failed !== null)
    // What was asked for once stays, so that a wrong answer can be corrected.
    if (failed && failed.needs !== "anyway") setAsked((before) => failed.needs ?? before)
  }
  // A whole code takes the place of what was there, and needs no click.
  const paste = (event: ClipboardEvent) => {
    const text = event.clipboardData.getData("text").trim()
    if (!/^(vixi-memory|nightbook)1-/.test(text)) return
    event.preventDefault()
    change(text)
    void join(text)
  }
  const submit = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const read = (name: string) => String(form.get(name)).trim()
    // Whoever went on anyway is not asked that again.
    const { anyway } = help
    if (asked === "folder") void join(code, { anyway, value: read("folder") })
    else if (asked === "key") void join(code, { anyway, s3: { key: read("key"), secret: read("secret") } })
    else void join(code, { anyway })
  }
  return (
    <Stage
      step={[1, 3]}
      title="Paste the code"
      lead="You get it on your other computer: in Settings, under Computers, choose “Add a computer”."
      onClose={goBack}
    >
      <form className="join" {...asForm} onSubmit={submit}>
        <textarea
          aria-label="Code"
          rows={3}
          required
          value={code}
          autoFocus
          spellCheck={false}
          autoComplete="off"
          onPaste={paste}
          onChange={(event) => change(event.target.value)}
        />
        {problem ? (
          <Unread problem={problem} busy={busy} go={(anyway) => join(code, { ...help, anyway })} />
        ) : (
          pairing.role === "new" &&
          pairing.error &&
          !isBack && (
            <p className="failed" role="alert">
              <Said>{pairing.error}</Said>
            </p>
          )
        )}
        {asked === "folder" && (
          <div className="fields">
            <Field name="folder" label="Folder" hint={WHOLE_PATH} autoFocus />
          </div>
        )}
        {asked === "key" && (
          <div className="fields">
            <Field name="key" label="Key" autoFocus />
            <Field name="secret" label="Secret" secret />
          </div>
        )}
        <button className="button strong big" disabled={busy || !isFilled}>
          Continue
        </button>
      </form>
    </Stage>
  )
}

type PairingProps = {
  pairing: Pairing
  problem: Problem | null
  busy: boolean
  run: (work: () => Promise<Pairing | null>) => Promise<unknown>
  /** Begins with another code. */
  again: () => void
  /** The recovery words are written down, or belong to another computer. */
  saved: boolean
  /** Where the files are that this computer shared before. */
  left: string[]
  onBack: () => void
  onClose: () => void
}

function PairingStage(props: PairingProps) {
  const { pairing, problem, busy, run, again, saved, left, onBack, onClose } = props
  const other = pairing.other ?? "the other computer"
  const trouble = problem && <Failed problem={problem} />
  const showComputers = problem && (
    <button className="button big" onClick={() => go({ page: "settings", at: "computers" })}>
      Show the computers
    </button>
  )

  switch (pairing.stage) {
    case "waiting":
      if (pairing.role === "new") {
        return (
          <Stage
            step={[2, 3]}
            title="Looking for your other computer"
            lead="Keep both open."
            onClose={onClose}
          >
            <Loading>Waiting</Loading>
            {trouble}
            <div className="actions">
              <button className="button big" onClick={again}>
                Use another code
              </button>
            </div>
          </Stage>
        )
      }
      return (
        <Stage step={[2, 3]} title="Paste this on the new computer" onClose={onClose}>
          <p className="code" translate="no">
            {pairing.code}
          </p>
          <div className="actions">
            <button className="button big" onClick={onBack}>
              Back
            </button>
            <CopyButton className="button strong big" text={pairing.code ?? ""} label="Copy the code" />
          </div>
          <p className="lead small">
            There, run <Command>{OPEN}</Command> and choose “I have a code”. If Vixi Memory is set up there
            already, you find that in its Settings, under Computers. It has to be version 0.3 or newer.
          </p>
          <Loading>
            {`Waiting for the other computer${pairing.expires ? ` until ${clock(pairing.expires)}` : ""}. Keep this open.`}
          </Loading>
          <LeftThere places={left} />
          {trouble}
        </Stage>
      )

    case "compare":
      return (
        <Stage
          step={[3, 3]}
          title="Same three numbers?"
          lead={`Look at ${other}. It must show exactly these.`}
        >
          <p className="numbers">
            {pairing.numbers?.map((number, i) => (
              <span key={i}>{number}</span>
            ))}
          </p>
          {pairing.replaces && (
            <p className="lead small">This takes the place of {pairing.replaces} in your list.</p>
          )}
          <div className="actions">
            <button
              className="button strong big"
              disabled={busy}
              onClick={() => run(async () => (await api.answer(true), null))}
            >
              {pairing.replaces ? "Yes, both are right" : "They are the same"}
            </button>
            <button className="button big" disabled={busy} onClick={() => run(refuse)}>
              {pairing.replaces ? "No" : "They differ"}
            </button>
          </div>
          {trouble}
        </Stage>
      )

    case "finishing":
      return (
        <Stage step={[3, 3]} title="Almost there" lead={`Say yes on ${other} too.`} onClose={onClose}>
          <Loading>Joining</Loading>
          {trouble}
          <div className="actions">
            <button className="button big" disabled={busy} onClick={() => run(refuse)}>
              Stop
            </button>
          </div>
        </Stage>
      )

    // Whoever wanted to stop, but too late, still reads here what to do about it.
    case "done":
      if (!saved) {
        return (
          <Stage
            title={`${pairing.other ?? "It"} is in`}
            lead="Both computers now remember the same. One thing is left to do."
          >
            <LeftThere places={left} />
            {trouble}
            <div className="actions">
              <button className="button strong big" onClick={() => go({ page: "recovery" })}>
                Write down the recovery words
              </button>
              {showComputers ?? (
                <button className="button big" onClick={onClose}>
                  Later
                </button>
              )}
            </div>
          </Stage>
        )
      }
      return (
        <Stage
          title={pairing.role === "new" ? "This computer is in" : `${pairing.other ?? "It"} is in`}
          lead={
            pairing.role === "new"
              ? `It now remembers the same as ${other}.`
              : "Both computers now remember the same."
          }
        >
          <LeftThere places={left} />
          {trouble}
          <div className="actions">
            <button className="button strong big" onClick={() => go({ page: "home" })}>
              Open the map
            </button>
            {showComputers}
          </div>
        </Stage>
      )

    default:
      return (
        <Stage
          title="That did not work"
          lead={pairing.error && <Said>{pairing.error}</Said>}
          onClose={onClose}
        >
          <div className="actions">
            <button className="button strong big" onClick={again}>
              Get a new code
            </button>
          </div>
          {trouble}
        </Stage>
      )
  }
}

type NotYetProps = { problem: Problem | null; again: () => void; onClose: () => void }

function NotYet({ problem, again, onClose }: NotYetProps) {
  if (problem) {
    return (
      <Stage title="That did not work" onClose={onClose}>
        <Failed problem={problem} again={again} />
      </Stage>
    )
  }
  return (
    <main className="stage">
      <Loading />
    </main>
  )
}
