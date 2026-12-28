import { useEffect, useLayoutEffect, useRef } from "react"
import { useNightbook, type Toast } from "../nightbook"
import { IconButton } from "./parts"

const STAYS = 9000

/** Says what was just done, with a way back. It waits while the pointer or the focus is on it. */
export function Toaster() {
  const { toast, setToast } = useNightbook()
  // What went wrong interrupts a screen reader, and what was done waits its turn.
  return (
    <div className="toaster" role={toast?.bad ? undefined : "status"}>
      {toast && <ToastLine key={toast.key} toast={toast} onDone={() => setToast(null)} />}
    </div>
  )
}

function ToastLine({ toast, onDone }: { toast: Toast; onDone: () => void }) {
  const line = useRef<HTMLDivElement>(null)
  const cameFrom = useRef<HTMLElement | null>(null)
  // The list ends above it.
  useLayoutEffect(() => {
    const { style } = document.documentElement
    style.setProperty("--toast", `${line.current!.offsetHeight}px`)
    return () => void style.removeProperty("--toast")
  }, [])
  // When it goes with the focus, the keyboard goes on where it was before, or in the list.
  useLayoutEffect(
    () => () => {
      if (!line.current?.contains(document.activeElement)) return
      const { current: before } = cameFrom
      const place = before?.isConnected ? before : document.querySelector<HTMLElement>("#list .row-open")
      place?.focus({ preventScroll: true })
    },
    [],
  )
  useEffect(() => {
    const leave = () => {
      if (line.current?.matches(":hover, :focus-within")) timer = window.setTimeout(leave, 2000)
      else onDone()
    }
    let timer = window.setTimeout(leave, STAYS)
    return () => clearTimeout(timer)
  }, [])
  return (
    <div
      className="toast"
      role={toast.bad ? "alert" : undefined}
      ref={line}
      onFocus={({ currentTarget, relatedTarget }) => {
        if (!currentTarget.contains(relatedTarget)) cameFrom.current = relatedTarget as HTMLElement | null
      }}
    >
      <p>
        {toast.text}
        {toast.help && <small>{toast.help}</small>}
      </p>
      {toast.undo && (
        <button className="link" onClick={toast.undo}>
          Undo
        </button>
      )}
      <IconButton icon="close" label="Dismiss" size={16} onClick={onDone} />
    </div>
  )
}
