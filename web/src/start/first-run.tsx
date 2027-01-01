import type { State } from "../api/types"
import { keep } from "../kept"
import { Stage } from "../parts/stage"
import { go } from "../route"
import { Agents } from "../settings/agents"
import { FloatingLine } from "../settings/showing"

/** The first steps are for a program nothing is connected to yet. */
export function isFirstRun(state: State) {
  return !state.sharing.on && state.agents.every((agent) => !agent.connected)
}

type Props = { state: State; step: number; onStep: (step: number) => void }

/** Whoever goes away from here for a code, or to add a computer, comes back to the same step. */
export function FirstRun({ state, step, onStep }: Props) {
  const done = () => keep({ started: true })
  if (step === 1) {
    return (
      <Stage
        step={[1, 2]}
        title="Connect your agents"
        lead="Nightbook is one memory that all your coding agents share. They save here what they should remember about you."
      >
        <Agents agents={state.agents} />
        {state.settings.floating !== null && (
          <ul className="lines">
            <FloatingLine settings={state.settings} />
          </ul>
        )}
        <div className="actions">
          <button className="button big" onClick={done}>
            Skip
          </button>
          <button className="button strong big" onClick={() => onStep(2)}>
            Continue
          </button>
        </div>
      </Stage>
    )
  }
  return (
    <Stage
      step={[2, 2]}
      title="Your other computers"
      lead="They can all share this memory. You can do this any time."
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
        <button className="button big" onClick={() => onStep(1)}>
          Back
        </button>
        <button className="button strong big" onClick={done}>
          Open the map
        </button>
      </div>
    </Stage>
  )
}
