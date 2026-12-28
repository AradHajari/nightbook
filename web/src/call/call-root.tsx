import { App } from "../app"
import { askFor, useHost } from "../host/use-host"
import { go, keepStepsInside, type Route } from "../route"
import { CallCard } from "./card"

/** A call in a chat: a card, and the whole window when it is opened. */
export function CallRoot({ again }: { again: () => void }) {
  const { card, call } = useHost()
  if (!card) return <App enter={async () => true} again={again} />

  const open = (route: Route) => {
    keepStepsInside()
    go(route)
    return askFor("fullscreen")
  }
  return <CallCard told={call!} onOpen={open} />
}
