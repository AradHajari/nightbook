import { App } from "../app"
import { askFor, useHost } from "../host/use-host"
import { go, keepStepsInside, type Route } from "../route"
import { useMemo } from "react"
import { readCall } from "./call"
import { CallCard } from "./card"
import { PlanCard } from "./plan-card"

/** A call in a chat: a card, and the whole window when it is opened. */
export function CallRoot({ again }: { again: () => void }) {
  const { card, call } = useHost()
  const read = useMemo(() => (call ? readCall(call) : null), [call])
  if (!card) return <App enter={async () => true} again={again} />

  const open = (route: Route) => {
    keepStepsInside()
    go(route)
    return askFor("fullscreen")
  }
  // What was saved is shown as such, also if the one that it takes the place of waits in a plan.
  const isPlan = read && (read.tool === "rearrange" || (read.plan && read.tool !== "remember"))
  if (isPlan) return <PlanCard call={read} onOpen={open} />
  return <CallCard told={call!} call={read} onOpen={open} />
}
