import { StrictMode, type ReactNode } from "react"
import { createRoot } from "react-dom/client"
import { travelBy } from "./api/client"
import { enter } from "./api/direct"
import { embedded } from "./api/embedded"
import { App } from "./app"
import { CallRoot } from "./call/call-root"
import { CARD_HEIGHT } from "./call/card"
import { Host } from "./host/host"
import { liveIn } from "./host/use-host"
import { Broken } from "./parts/broken"
import { keepStepsInside } from "./route"
import "@fontsource-variable/inter/wght.css"
import "@fontsource-variable/inter-tight/wght.css"
import "./styles/base.css"
import "./styles/frame.css"
import "./styles/panel.css"
import "./styles/search.css"
import "./styles/tree.css"
import "./styles/pages.css"
import "./styles/change.css"
import "./styles/plan.css"
import "./styles/card.css"
import "./styles/call.css"
import "./styles/branch.css"
import { Connecting } from "./start/door"
import { applyTheme, followHostLook } from "./theme"

const PATIENCE = 1000
/** The card that `show` puts into a chat. */
const WINDOW_HEIGHT = 420
/** The program marks the page that belongs to one call of an agent. */
const isCall = "call" in document.documentElement.dataset
const root = createRoot(document.getElementById("root")!)
let starts = 0

function show(what: (again: () => void) => ReactNode) {
  const again = () => show(what)
  root.render(
    <StrictMode key={++starts}>
      <Broken again={again}>{what(again)}</Broken>
    </StrictMode>,
  )
}

const showOwnWindow = () => show((again) => <App enter={enter} again={again} />)
const showEmbedded = () =>
  show((again) => (isCall ? <CallRoot again={again} /> : <App enter={async () => true} again={again} />))

/** In a frame the window asks who shows it. Without an answer it goes its own way, until one comes after all. */
function showInFrame() {
  if (!isCall) root.render(<Connecting />)
  const host = new Host()
  const alone = setTimeout(showOwnWindow, PATIENCE)
  const moveIn = () => {
    clearTimeout(alone)
    travelBy(embedded(host))
    keepStepsInside()
    followHostLook(host)
    liveIn(host, isCall ? CARD_HEIGHT : WINDOW_HEIGHT)
    showEmbedded()
  }
  host.meet().then(moveIn, () => {})
}

applyTheme()
if (window.parent === window) showOwnWindow()
else showInFrame()
