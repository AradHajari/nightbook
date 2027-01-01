import type { Point } from "./layout"
import type { MemoryMap } from "./map"

/** So little is still a click. */
const STILL = 4

/** Dragging moves the map, the wheel and two fingers zoom, and a click opens. */
export function followPointer(canvas: HTMLCanvasElement, map: MemoryMap) {
  const down = new Map<number, Point>()
  let start: Point = { x: 0, y: 0 }
  let isDragged = false

  const at = (event: MouseEvent): Point => {
    const box = canvas.getBoundingClientRect()
    return { x: event.clientX - box.left, y: event.clientY - box.top }
  }
  const spread = () => {
    const [a, b] = [...down.values()]
    return { far: Math.hypot(a.x - b.x, a.y - b.y), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
  }
  const letGo = () => delete canvas.dataset.dragging

  const listeners = {
    pointerdown(event: PointerEvent) {
      if (event.button !== 0) return
      canvas.setPointerCapture(event.pointerId)
      down.set(event.pointerId, at(event))
      if (down.size > 1) return
      isDragged = false
      start = at(event)
    },
    pointermove(event: PointerEvent) {
      const now = at(event)
      const before = down.get(event.pointerId)
      if (!before) {
        if (event.pointerType !== "touch") map.hover(now)
        return
      }
      isDragged ||= Math.hypot(now.x - start.x, now.y - start.y) > STILL
      if (!isDragged) return
      canvas.dataset.dragging = ""
      if (down.size === 2) {
        const old = spread()
        down.set(event.pointerId, now)
        const next = spread()
        map.pan(next.x - old.x, next.y - old.y)
        // Two fingers can begin at the same point.
        map.zoom(next.far / Math.max(1, old.far), next)
        return
      }
      down.set(event.pointerId, now)
      map.pan(now.x - before.x, now.y - before.y)
    },
    pointerup(event: PointerEvent) {
      if (!down.delete(event.pointerId) || down.size) return
      letGo()
      if (!isDragged) map.press(start, event.pointerType === "touch")
    },
    pointercancel(event: PointerEvent) {
      down.delete(event.pointerId)
      letGo()
    },
    pointerleave() {
      if (!down.size) map.hover(null)
    },
    wheel(event: WheelEvent) {
      const isPinch = event.ctrlKey || event.metaKey
      // Between messages the wheel belongs to the chat. A pinch still zooms.
      if (!isPinch && canvas.closest("[data-card]")) return
      event.preventDefault()
      const lines = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : 1
      // A pinch on a trackpad arrives as a wheel with ctrl held, in much smaller steps.
      if (isPinch) map.zoom(Math.exp(-event.deltaY * lines * 0.012), at(event))
      else map.wheel(event.deltaX * lines, event.deltaY * lines, at(event))
    },
  }

  const names = Object.keys(listeners) as (keyof typeof listeners)[]
  for (const name of names)
    canvas.addEventListener(name, listeners[name] as EventListener, { passive: false })
  return () => {
    for (const name of names) canvas.removeEventListener(name, listeners[name] as EventListener)
  }
}
