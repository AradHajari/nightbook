import { useEffect, useRef, type ReactNode } from "react"
import { useHost } from "../host/use-host"
import { IconButton } from "./parts"

type Props = {
  title: string
  lead?: ReactNode
  /** Stands over the title. */
  above?: ReactNode
  /** Which step this is, and of how many. */
  step?: [now: number, all: number]
  onClose?: () => void
  children?: ReactNode
}

/** One thing at a time, in the middle of the sky. */
export function Stage({ title, lead, above, step, onClose, children }: Props) {
  const heading = useRef<HTMLHeadingElement>(null)
  const body = useRef<HTMLDivElement>(null)
  const { embedded } = useHost()
  useEffect(() => {
    // A field that begins with the focus keeps it.
    if (body.current?.contains(document.activeElement)) return
    // Inside another app the person may be writing outside of this window.
    if (!embedded || document.hasFocus()) heading.current?.focus({ preventScroll: true })
  }, [title])
  return (
    <main className="stage">
      {onClose && (
        <div className="stage-close">
          <IconButton icon="close" label="Close" onClick={onClose} />
        </div>
      )}
      <div className="stage-body" key={title} ref={body}>
        {above}
        {step && (
          <p className="steps" aria-label={`Step ${step[0]} of ${step[1]}`} role="img">
            {Array.from({ length: step[1] }, (_, i) => (
              <span key={i} data-on={i < step[0] || undefined} />
            ))}
          </p>
        )}
        <h1 ref={heading} tabIndex={-1}>
          {title}
        </h1>
        {lead && <p className="lead">{lead}</p>}
        {children}
      </div>
    </main>
  )
}
