import { api } from "../api/client"
import type { Checkpoint } from "../api/types"
import { useLive } from "../api/use-live"
import { Failed, Loading } from "../parts/parts"
import { clock, count, day } from "../words"
import { Goes } from "./goes"
import { Page } from "./page"

/** What came after it is how a person knows it again. */
export const nameOf = ({ why }: Checkpoint) => (why ? `Before “${why}”` : "Before several changes at once")

/** How the map was before each larger change. */
export function Checkpoints() {
  const { value, problem, again } = useLive(
    "checkpoints",
    ["memory"],
    async () => (await api.checkpoints()).checkpoints,
  )
  return (
    <Page
      title="Checkpoints"
      lead={
        value?.length === 0
          ? "Before each larger change your map is kept here as it was. There was none yet."
          : "Your map as it was before each larger change. Look at it, and go back if you like."
      }
      isInner
    >
      {problem ? (
        <Failed problem={problem} again={again} />
      ) : !value ? (
        <Loading />
      ) : (
        <ul className="lines" aria-label="Checkpoints">
          {value.map((one) => (
            <Goes
              key={one.id}
              to={{ page: "checkpoint", id: one.id }}
              title={nameOf(one)}
              small={`${day(one.at)}, ${clock(one.at)} · ${count(one.memories, "memory", "memories")}`}
            />
          ))}
        </ul>
      )}
    </Page>
  )
}
