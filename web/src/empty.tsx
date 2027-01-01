import type { State } from "./api/types"
import { MapView } from "./map/map-view"
import { AT_REST } from "./map/look"
import { faintTree, type Node } from "./map/tree"
import { Words } from "./parts/parts"
import { useHost } from "./host/use-host"
import { go } from "./route"

const EXAMPLE = "I'm vegetarian. Remember that."

/** Nothing is saved yet: the person in the middle, and where things will go. */
export function EmptyMap({ state, onPick }: { state: State | null; onPick: (node: Node | null) => void }) {
  const { embedded } = useHost()
  // In a chat there is one already.
  const isAlone = !embedded && state !== null && !state.agents.some((agent) => agent.connected)
  return (
    <>
      <MapView tree={FAINT} look={AT_REST} onPick={onPick} onLeave={() => {}} />
      <section className="nothing" data-covers>
        {isAlone ? (
          <>
            <h1>Connect an AI app first</h1>
            <p className="quiet">Your AI saves here what it should remember about you.</p>
            <button className="button strong" onClick={() => go({ page: "settings", at: "agents" })}>
              Connect an AI app
            </button>
          </>
        ) : (
          <>
            <h1>Tell any of your AI apps something it should remember.</h1>
            <Words>{EXAMPLE}</Words>
          </>
        )}
      </section>
    </>
  )
}

const FAINT = faintTree()
