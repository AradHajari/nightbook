import type { ReactNode } from "react"
import { api } from "../api/client"
import type { Settings } from "../api/types"
import { useVixiMemory } from "../vixi-memory"
import { Switch } from "../parts/parts"
import { clock } from "../words"

/** Only what the small window showed can be approved automatically, so these two go together. */
function useChange() {
  const { state, fail } = useVixiMemory()
  return async (next: Partial<Settings>) => {
    const take = (now: Partial<Settings>) =>
      state.change((old) => ({ ...old, settings: { ...old.settings, ...now } }))
    if (next.autoApprove) next = { ...next, floating: true }
    if (next.floating === false) next = { ...next, autoApprove: false }
    take(next)
    await api.settings(next).then(take, fail)
  }
}

/** What the person sees of an agent's work with the memory, and whether that is enough to approve it. */
export function Showing({ settings }: { settings: Settings }) {
  const change = useChange()
  return (
    <ul className="lines">
      <SwitchLine title="Show a card in the chat" on={settings.cards} onChange={(cards) => change({ cards })}>
        What it saved or found, right where it happened.
      </SwitchLine>
      <FloatingLine settings={settings} />
      {settings.floating && (
        <SwitchLine
          title="Show it in screenshots"
          inside
          on={settings.floatingInPictures}
          onChange={(floatingInPictures) => change({ floatingInPictures })}
        >
          Off: only you see it. On: so does everybody you share your screen with.
        </SwitchLine>
      )}
      {settings.floating !== null && (
        <SwitchLine
          title="Approve new memories automatically"
          inside
          on={settings.autoApprove}
          onChange={(autoApprove) => change({ autoApprove })}
        >
          You see each one for a few seconds. Say nothing and it is approved. You can still change it later.
          {!settings.floating && " Turns on the small window."}
        </SwitchLine>
      )}
    </ul>
  )
}

/** Asked in the first steps too, because it is off until the person wants it. */
export function FloatingLine({ settings }: { settings: Settings }) {
  const change = useChange()
  const { floating, floatingAfter } = settings
  const what = "What your AI saves or finds, for a few seconds in the corner of the app it works in."
  return (
    <SwitchLine title="Show a small window" on={floating} onChange={(floating) => change({ floating })}>
      {floating === null ? (
        "There is none on Linux."
      ) : floating && floatingAfter > Date.now() ? (
        <>
          Hidden until {clock(floatingAfter)}.{" "}
          <button className="link" onClick={() => change({ floating: true })}>
            Show again
          </button>
        </>
      ) : (
        what
      )}
    </SwitchLine>
  )
}

function SwitchLine(props: {
  title: string
  /** It belongs to the line above. */
  inside?: boolean
  /** `null`: it cannot be on. */
  on: boolean | null
  onChange: (on: boolean) => void
  children: ReactNode
}) {
  return (
    <li className="line" data-inside={props.inside || undefined}>
      <span className="line-text">
        {props.title}
        <small>{props.children}</small>
      </span>
      {props.on !== null && <Switch label={props.title} on={props.on} onChange={props.onChange} />}
    </li>
  )
}
