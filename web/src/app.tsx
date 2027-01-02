import { useCallback, useEffect, useState } from "react"
import { asProblem, followChanges, type Problem } from "./api/client"
import { VixiMemoryProvider } from "./vixi-memory"
import { Connecting, Door } from "./start/door"
import { Window } from "./window"

type In = "waiting" | "inside" | "outside"

/** `enter` says whether there is a way in, and `again` starts over. */
export function App({ enter, again }: { enter: () => Promise<boolean>; again: () => void }) {
  const [where, setWhere] = useState<In>("waiting")
  const [problem, setProblem] = useState<Problem | null>(null)

  const tryDoor = useCallback(() => {
    enter().then(
      (inside) => setWhere(inside ? "inside" : "outside"),
      (cause) => {
        setProblem(asProblem(cause))
        setWhere("outside")
      },
    )
  }, [])
  useEffect(tryDoor, [tryDoor])

  // The stream of changes is also how the window notices that the program stopped, or does not know it any more.
  const [reached, setReached] = useState(false)
  useEffect(() => {
    if (where !== "inside") return
    return followChanges((next) => {
      setProblem(next)
      if (!next) setReached(true)
      if (next?.locked) setWhere("outside")
    })
  }, [where])

  if (where === "waiting") return <Connecting />
  if (where === "outside" || (problem?.offline && !reached)) {
    return <Door problem={problem} again={again} />
  }
  return (
    <VixiMemoryProvider isOffline={problem?.offline ?? false}>
      {reached ? <Window offline={problem?.offline ? problem : null} /> : <Connecting />}
    </VixiMemoryProvider>
  )
}
