import { useState } from "react"
import type { Problem } from "./api/client"
import type { State } from "./api/types"
import { useHost } from "./host/use-host"
import { OPEN, Said } from "./parts/parts"
import { go, type Part } from "./route"
import { asksSomething } from "./settings/questions"
import { clock } from "./words"

/** What the person has to know before the map, in one line over it: the most important alone, and mostly nothing. */
export function News({ state, offline }: { state: State | null; offline: Problem | null }) {
  const { canChange } = useHost()
  const [isLater, setLater] = useState(false)
  if (offline) return <Offline problem={offline} />
  if (state?.damage) {
    return (
      <p className="news bad" role="alert">
        <span>A part of your memory is damaged. All that can still be read is here.</span>
        {canChange && <Leads at="kept" name="What to do" />}
      </p>
    )
  }
  const asks = state && canChange && !isLater && asksSomething(state.sharing)
  if (!asks) return null
  return (
    <p className="news">
      <span>Your computers need a look.</span>
      <Leads at={asks} name="Show" />
      <button className="link" onClick={() => setLater(true)}>
        Later
      </button>
    </p>
  )
}

const Leads = ({ at, name }: { at: Part; name: string }) => (
  <button className="link" onClick={() => go({ page: "settings", at })}>
    {name}
  </button>
)

/** What was read stays readable, and nobody takes it for the present. */
function Offline({ problem }: { problem: Problem }) {
  const { embedded } = useHost()
  const [since] = useState(() => Date.now())
  const next = embedded || problem.late ? "" : ` To start it again, run \`${OPEN}\``
  return (
    <p className="news bad" role="alert">
      <span>
        <Said>{`${problem.message} You see how things were at ${clock(since)}.${next}`}</Said>
      </span>
    </p>
  )
}
