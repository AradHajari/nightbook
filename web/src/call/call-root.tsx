import { App } from "../app"
import { askFor, useHost } from "../host/use-host"
import { go, keepStepsInside, type Route } from "../route"
import { useMemo, useRef } from "react"
import { readCall } from "./call"
import { CallCard } from "./card"
import { ChangeCard } from "./change-card"
import { isChange } from "./say"

const JUST_NOW = 15_000

/** A call in a chat: a card, and the whole window when it is opened. */
export function CallRoot({ again }: { again: () => void }) {
  const { card, call } = useHost()
  const read = useMemo(() => (call ? readCall(call) : null), [call])
  const isNew = useRef(false)
  if (!card) return <App enter={async () => true} again={again} />

  const open = (route: Route) => {
    keepStepsInside()
    go(route)
    return askFor("fullscreen")
  }
  // That it is new turns out with its result, and stays so while it is shown.
  isNew.current ||= call!.live || (read?.at ?? 0) > Date.now() - JUST_NOW
  const shown = { isNew: isNew.current, onOpen: open }
  return read && isChange(read) ? <ChangeCard call={read} {...shown} /> : <CallCard call={read} {...shown} />
}
