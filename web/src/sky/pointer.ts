import type { Sky } from "./sky"

const STILL = 4

/** Drag moves the map, or the star that is under it. The wheel and two fingers zoom, a click picks. */
export function followPointer(canvas: HTMLCanvasElement, sky: Sky) {
  const down = new Map<number, { x: number; y: number }>()
  let dragged = false
  let holds = false
  let start = { x: 0, y: 0 }

  const at = (event: MouseEvent) => {
    const box = canvas.getBoundingClientRect()
    return { x: event.clientX - box.left, y: event.clientY - box.top }
  }
  const spread = () => {
    const [a, b] = [...down.values()]
    return { far: Math.hypot(a.x - b.x, a.y - b.y), x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 }
  }
  const letGo = () => {
    sky.drop()
    holds = false
    delete canvas.dataset.dragging
  }

  const listeners = {
    pointerdown(event: PointerEvent) {
      if (event.button !== 0) return
      canvas.setPointerCapture(event.pointerId)
      down.set(event.pointerId, at(event))
      if (down.size > 1) return letGo()
      dragged = false
      start = at(event)
      holds = sky.grab(start.x, start.y, event.pointerType === "touch")
    },
    pointermove(event: PointerEvent) {
      const now = at(event)
      const before = down.get(event.pointerId)
      if (!before) {
        if (event.pointerType !== "touch") sky.hover(now.x, now.y)
        return
      }
      dragged ||= Math.hypot(now.x - start.x, now.y - start.y) > STILL
      if (!dragged) return
      canvas.dataset.dragging = ""
      if (down.size === 2) {
        const old = spread()
        down.set(event.pointerId, now)
        const next = spread()
        sky.pan(next.x - old.x, next.y - old.y)
        // Two fingers can begin at the same point.
        sky.zoom(next.far / Math.max(1, old.far), next.x, next.y)
        return
      }
      down.set(event.pointerId, now)
      if (holds) sky.drag(now.x, now.y)
      else sky.pan(now.x - before.x, now.y - before.y)
    },
    pointerup(event: PointerEvent) {
      if (!down.delete(event.pointerId) || down.size) return
      letGo()
      if (!dragged) sky.click(start.x, start.y, event.pointerType === "touch")
    },
    pointercancel(event: PointerEvent) {
      down.delete(event.pointerId)
      letGo()
    },
    pointerleave() {
      if (!down.size) sky.point(null)
    },
    wheel(event: WheelEvent) {
      // Between messages the wheel belongs to the chat. A pinch still zooms.
      if (!event.ctrlKey && !event.metaKey && canvas.closest("[data-card]")) return
      event.preventDefault()
      const lines = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : 1
      // A pinch on a trackpad arrives as a wheel with ctrl held, in much smaller steps.
      const speed = event.ctrlKey ? 0.012 : 0.0018
      const { x, y } = at(event)
      sky.zoom(Math.exp(-event.deltaY * lines * speed), x, y)
      sky.hover(x, y)
    },
  }

  const names = Object.keys(listeners) as (keyof typeof listeners)[]
  for (const name of names)
    canvas.addEventListener(name, listeners[name] as EventListener, { passive: false })
  return () => {
    for (const name of names) canvas.removeEventListener(name, listeners[name] as EventListener)
  }
}
