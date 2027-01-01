import type { Problem } from "../api/client"
import { useHost } from "../host/use-host"
import { Logo } from "../parts/logo"
import { OPEN, Words } from "../parts/parts"
import { Stage } from "../parts/stage"

const Name = () => (
  <p className="name">
    <Logo />
    Vixi Memory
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
  if (problem && (embedded || problem.late)) {
    return (
      <Stage above={<Name />} title={problem.message.replace(/\.$/, "")} lead={problem.help}>
        <div className="actions">
          <button className="button strong big" onClick={again}>
            Try again
          </button>
        </div>
      </Stage>
    )
  }
  const why = problem ? `${problem.message.replace(/\.$/, "")}. ` : ""
  return (
    <Stage
      above={<Name />}
      title={problem?.offline ? "Vixi Memory is not running" : "Open it from your terminal"}
      lead={
        problem?.offline ? "Start it with this command." : `${why}This keeps other programs and people out.`
      }
    >
      <div className="actions">
        <Words>{OPEN}</Words>
        {problem?.offline && (
          <button className="button" onClick={again}>
            Try again
          </button>
        )}
      </div>
    </Stage>
  )
}
