import { useEffect, type RefObject } from "react"

/**
 * When the element with the focus goes away, the keyboard does not start over: the focus goes to the row that is now
 * in its place, or to the place itself.
 */
export function useFocusStays(place: RefObject<HTMLElement | null>, rows?: string) {
  useEffect(() => {
    const element = place.current!
    const all = () => (rows ? [...element.querySelectorAll<HTMLElement>(rows)] : [])
    let last: HTMLElement | null = null
    let index = 0

    const come = (event: FocusEvent) => {
      last = event.target as HTMLElement
      index = Math.max(0, rows ? all().findIndex((row) => row.closest("li")?.contains(last)) : 0)
    }
    // Leaving by itself is not going away.
    const leave = () =>
      queueMicrotask(() => {
        if (last?.isConnected && document.activeElement !== last) last = null
      })
    const watch = new MutationObserver(() => {
      if (!last || last.isConnected || document.activeElement !== document.body) return
      last = null
      const left = all()
      const next = left[Math.min(index, left.length - 1)] ?? element
      next.focus({ preventScroll: next === element })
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
