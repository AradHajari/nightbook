import type { Problem } from "../api/client"
import { useHost } from "../host/use-host"
import { Logo } from "../parts/logo"
import { CopyButton, OPEN } from "../parts/parts"
import { Stage } from "../parts/stage"

const Name = () => (
  <p className="name">
    <Logo />
    Nightbook
  </p>
)

/** Stands there until the program has answered. A quick answer never shows it. */
export function Connecting() {
  return (
    <main className="stage">
      <div className="stage-body connecting" role="status">
        <Name />
        <p className="lead">Connecting</p>
      </div>
    </main>
  )
}

/** Shown when there is no way in: not signed in, or the program is not running or says nothing. */
export function Door({ problem, again }: { problem: Problem | null; again: () => void }) {
  const { embedded } = useHost()
  const tryAgain = (strong: boolean) => (
    <button className={strong ? "button strong big" : "button big"} onClick={again}>
      Try again
    </button>
  )
  if (problem && (embedded || problem.late)) {
    return (
      <Stage above={<Name />} title={problem.message.replace(/\.$/, "")} lead={problem.help}>
        <div className="actions">{tryAgain(true)}</div>
      </Stage>
    )
  }
  const why = problem ? `${problem.message.replace(/\.$/, "")}. ` : ""
  return (
    <Stage
      above={<Name />}
      title={problem?.offline ? "Nightbook is not running" : "Open it from your terminal"}
      lead={
        problem?.offline ? "Start it with this command." : `${why}This keeps other programs and people out.`
      }
    >
      <p className="code">{OPEN}</p>
      <div className="actions">
        <CopyButton className="button strong big" text={OPEN} label="Copy" />
        {problem?.offline && tryAgain(false)}
      </div>
    </Stage>
  )
}
