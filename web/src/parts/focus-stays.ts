import { useEffect, type RefObject } from "react"

/** When the element with the focus goes away, the keyboard does not start over: the focus goes to what it was in. */
export function useFocusStays(place: RefObject<HTMLElement | null>) {
  useEffect(() => {
    const element = place.current!
    let last: Element | null = null
    const come = ({ target }: FocusEvent) => void (last = target as Element)
    // Leaving by itself is not going away.
    const leave = () =>
      queueMicrotask(() => {
        if (last?.isConnected && document.activeElement !== last) last = null
      })
    const watch = new MutationObserver(() => {
      if (!last || last.isConnected || document.activeElement !== document.body) return
      last = null
      element.focus({ preventScroll: true })
    })
    element.addEventListener("focusin", come)
    element.addEventListener("focusout", leave)
    watch.observe(element, { childList: true, subtree: true })
    return () => {
      element.removeEventListener("focusin", come)
      element.removeEventListener("focusout", leave)
      watch.disconnect()
    }
  }, [])
}
