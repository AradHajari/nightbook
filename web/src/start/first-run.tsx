import type { State } from "../api/types"
import { Progress } from "../parts/parts"
import { Stage } from "../parts/stage"
import { go } from "../route"
import { keep } from "../kept"
import { Agents } from "../settings/agents"
import { FloatingLine } from "../settings/showing"
import { count, join } from "../words"

/** The first steps are for a program nothing is connected to yet. */
export function isFirstRun(state: State) {
  return !state.sharing.on && state.agents.every((agent) => !agent.connected)
}

type Props = { state: State; step: number; onStep: (step: number) => void }

/** Whoever goes away from here for a code, or to add a computer, comes back to the same step. */
export function FirstRun({ state, step, onStep }: Props) {
  const done = () => keep({ started: true })
  const next = () => onStep(step + 1)
  const back = () => onStep(step - 1)
  if (step === 1) return <Found state={state} onNext={next} onSkip={done} />
  if (step === 2) {
    return (
      <Stage
        step={[2, 3]}
        title="Connect your agents"
        lead="They can then look things up here and save notes."
      >
        <Agents agents={state.agents} />
        {state.settings.floating !== null && (
          <ul className="lines">
            <FloatingLine settings={state.settings} />
          </ul>
        )}
        <div className="actions">
          <button className="button big" onClick={back}>
            Back
          </button>
          <button className="button strong big" onClick={next}>
            Continue
          </button>
        </div>
      </Stage>
    )
  }
  return (
    <Stage
      step={[3, 3]}
      title="Your other computers"
      lead="They can all share one memory. You can do this any time."
    >
      <div className="choices-big">
        <button onClick={() => go({ page: "add" })}>
          Add a computer
          <small>This one has the memory</small>
        </button>
        <button onClick={() => go({ page: "join" })}>
          I have a code
          <small>Another one has it already</small>
        </button>
      </div>
      <button className="link below" onClick={() => go({ page: "lost" })}>
        I lost my other computers
      </button>
      <div className="actions">
        <button className="button big" onClick={back}>
          Back
        </button>
        <button className="button strong big" onClick={done}>
          Open Nightbook
        </button>
      </div>
    </Stage>
  )
}

/** For somebody who has never seen it. */
const WHAT = "Nightbook is a memory that all your coding agents share."

type FoundProps = { state: State; onNext: () => void; onSkip: () => void }

function Found({ state, onNext, onSkip }: FoundProps) {
  const { indexing, counts } = state
  const found = state.agents.filter((agent) => agent.installed)
  const from = state.agents.filter((agent) => agent.sessions).map((agent) => agent.name)
  const sessions = Math.max(indexing.total, counts.sessions)
  const { title, lead } = sessions
    ? {
        title: count(sessions, "conversation"),
        lead: from.length
          ? `It found these in ${join(from)}, and they stay on this computer.`
          : "What you and they said stays on this computer.",
      }
    : indexing.reading
      ? {
          title: "Looking around",
          lead: "It looks for what you and they have talked about on this computer.",
        }
      : {
          title: "No conversations yet",
          lead: found.length
            ? `${join(found.map((agent) => agent.name))} ${found.length === 1 ? "is" : "are"} here, and what you talk about appears by itself.`
            : "None was found on this computer. Install one, and it appears here.",
        }
  return (
    <Stage step={[1, 3]} title={title} lead={`${WHAT} ${lead}`}>
      {sessions > 0 && indexing.reading && (
        <div className="reading">
          <Progress label="Reading conversations" done={indexing.done} total={indexing.total} />
          <small>Reading them now. You can go on.</small>
        </div>
      )}
      {!counts.sessions && !counts.notes && !indexing.reading && (
        <div className="links">
          <button className="link" onClick={() => go({ page: "join" })}>
            I have a code from another computer
          </button>
          <button className="link" onClick={() => go({ page: "lost" })}>
            I lost my other computers
          </button>
        </div>
      )}
      <div className="actions">
        <button className="button big" onClick={onSkip}>
          Skip setup
        </button>
        <button className="button strong big" onClick={onNext}>
          Continue
        </button>
      </div>
    </Stage>
  )
}
