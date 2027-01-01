import {
  useEffect,
  useLayoutEffect,
  useRef,
  useState,
  useSyncExternalStore,
  type PointerEvent,
  type RefObject,
} from "react"
import { useTheme } from "../theme"
import { ask } from "./native"

const OVER = "data-over"
/** Less than this is a click by an unsteady hand. */
const DRAG = 4
const FADE = 0.16

/** Asks for the window beside the app of this process, as high as the card is. */
export function useRoom(card: RefObject<HTMLElement | null>, process: number | null) {
  const dark = useTheme() === "dark"
  useLayoutEffect(() => {
    const still = matchMedia("(prefers-reduced-motion: reduce)").matches
    const height = () => Math.ceil(card.current!.getBoundingClientRect().height)
    const show = () => ask({ do: "show", process, height: height(), dark, fade: still ? 0 : FADE })
    show()
    const resized = new ResizeObserver(show)
    resized.observe(card.current!)
    return () => resized.disconnect()
  }, [process, dark])
}

function follow(tell: () => void) {
  document.addEventListener("visibilitychange", tell)
  return () => document.removeEventListener("visibilitychange", tell)
}

/** False while the window is hidden or makes room for somebody who types, and also behind a locked or sleeping screen. */
export function useVisible() {
  const [aside, setAside] = useState(false)
  useEffect(() => {
    window.aside = setAside
    return () => {
      delete window.aside
    }
  }, [])
  return useSyncExternalStore(follow, () => document.visibilityState === "visible") && !aside
}

/**
 * Whether the pointer is on the card. A window that never gets the focus hears of the pointer only when a button is
 * pressed, so the system tells us. What is under it is marked here, and hears of it as it always would.
 */
export function usePointer() {
  const [over, setOver] = useState(false)
  useEffect(() => {
    let under: Element | null = null
    window.pointer = (x, y) => {
      const now = x === undefined || y === undefined ? null : document.elementFromPoint(x, y)
      const button = now?.closest("button") ?? null
      setOver(now !== null)
      const tell = (what: string, from: Element | null, to: Element | null) =>
        from?.dispatchEvent(new PointerEvent(what, { bubbles: true, relatedTarget: to }))
      if (button !== under) {
        under?.removeAttribute(OVER)
        button?.setAttribute(OVER, "")
        if (under) tell("pointerout", under, button)
        else tell("pointerover", button, null)
      }
      tell("pointermove", button, null)
      under = button
    }
    return () => {
      delete window.pointer
    }
  }, [])
  return over
}

/** Lets the whole card be dragged. A drag that began on a button does not press it. */
export function useDrag() {
  const dragged = useRef(false)
  return {
    onPointerDown(start: PointerEvent) {
      if (start.button !== 0) return
      dragged.current = false
      const over = new AbortController()
      const { signal } = over
      const move = ({ screenX, screenY }: { screenX: number; screenY: number }) => {
        if (!dragged.current) {
          if (Math.hypot(screenX - start.screenX, screenY - start.screenY) < DRAG) return
          dragged.current = true
          ask({ do: "grab" })
        }
        ask({ do: "drag" })
      }
      const end = () => {
        over.abort()
        if (dragged.current) ask({ do: "drop" })
      }
      // Not on the card: a quick hand is outside it before the window follows.
      addEventListener("pointermove", move, { signal })
      addEventListener("pointerup", end, { signal })
      addEventListener("pointercancel", end, { signal })
    },
    onClickCapture(event: { stopPropagation: () => void; preventDefault: () => void }) {
      if (!dragged.current) return
      dragged.current = false
      event.stopPropagation()
      event.preventDefault()
    },
  }
}
