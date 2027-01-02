import { useLayoutEffect, useRef, type ReactNode, type RefObject } from "react"
import { beSoHigh } from "../host/use-host"
import { useFocusStays } from "../parts/focus-stays"

type Props = {
  card: RefObject<HTMLElement | null>
  is?: string
  /** It is not lower than this. */
  least?: number
  /** Somebody looks at it. */
  onLook: () => void
  children: ReactNode
}

/** A card between the messages of a chat, and the app gives it as much room as it needs. */
export function CardFrame({ card, is, least = 0, onLook, children }: Props) {
  const body = useRef<HTMLDivElement>(null)
  useFocusStays(card)
  useLayoutEffect(() => {
    const tell = () => beSoHigh(Math.max(least, Math.ceil(body.current!.getBoundingClientRect().height)))
    const grown = new ResizeObserver(tell)
    grown.observe(body.current!)
    return () => grown.disconnect()
  }, [least])
  return (
    <article className="call" ref={card} tabIndex={-1} data-is={is} onPointerEnter={onLook} onFocus={onLook}>
      <div className="call-body" ref={body}>
        {children}
      </div>
    </article>
  )
}
