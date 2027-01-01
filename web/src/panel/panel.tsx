import { useEffect, useLayoutEffect, useRef, type ReactNode } from "react"
import { useFocusStays } from "../parts/focus-stays"
import { IconButton } from "../parts/parts"

type Props = {
  /** What it is about. Something else begins at its top. */
  id: string
  label: string
  /** Over the title: where it is. */
  way: ReactNode
  /** The keyboard goes on in here. On a topic it stays on the map, where its memories are now. */
  takesFocus: boolean
  onClose: () => void
  children: ReactNode
}

/** What is open, at the right of the map. */
export function Panel({ id, label, way, takesFocus, onClose, children }: Props) {
  const panel = useRef<HTMLElement>(null)
  const before = useRef<HTMLElement | null>(null)
  useFocusStays(panel)
  useLayoutEffect(() => {
    panel.current!.scrollTo(0, 0)
  }, [id])
  useEffect(() => {
    const active = document.activeElement as HTMLElement | null
    if (!takesFocus || panel.current!.contains(active)) return
    if (!active?.matches(".map, .tree [role=treeitem], .search input")) return
    before.current = active
    panel.current!.focus({ preventScroll: true })
  }, [id, takesFocus])
  // And back to where it was.
  const giveBack = (own: HTMLElement) => {
    const active = document.activeElement
    if (active !== document.body && !own.contains(active)) return
    const back = before.current?.isConnected
      ? before.current
      : document.querySelector<HTMLElement>(".map, .tree")
    back?.focus({ preventScroll: true })
    before.current = null
  }
  useEffect(() => {
    if (!takesFocus && before.current) giveBack(panel.current!)
  }, [takesFocus])
  useLayoutEffect(() => {
    const own = panel.current!
    return () => {
      const isOurs = before.current !== null || own.contains(document.activeElement)
      queueMicrotask(() => isOurs && !own.isConnected && giveBack(own))
    }
  }, [])
  return (
    <aside ref={panel} className="panel" data-covers tabIndex={-1} aria-label={label}>
      <header className="panel-top">
        {way}
        <IconButton icon="close" label="Close" size={18} onClick={onClose} />
      </header>
      {children}
    </aside>
  )
}
