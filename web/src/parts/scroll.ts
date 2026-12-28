/**
 * Scrolls the list or the page that `part` is in, and nothing else. `scrollIntoView` would also move what is around
 * that: the whole window, or the chat of another app.
 */
export function bringIntoView(part: Element, place: "start" | "center" = "start") {
  const box = part.closest(".list, .page, .details")
  if (!box) return
  const [outer, inner] = [box.getBoundingClientRect(), part.getBoundingClientRect()]
  const pixels = (length: string) => Number.parseFloat(length) || 0
  const above =
    place === "center"
      ? (outer.height - inner.height) / 2
      : pixels(getComputedStyle(box).scrollPaddingTop) + pixels(getComputedStyle(part).scrollMarginTop)
  box.scrollTop += inner.top - outer.top - above
}
