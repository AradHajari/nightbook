// `scrollIntoView` would also move what is around the box: the whole window, or the chat of another app.

/** Scrolls the page that `part` is in, so that it begins at the top. */
export function bringIntoView(part: Element) {
  const box = part.closest(".page")
  if (!box) return
  const pixels = (length: string) => Number.parseFloat(length) || 0
  const above =
    pixels(getComputedStyle(box).scrollPaddingTop) + pixels(getComputedStyle(part).scrollMarginTop)
  box.scrollTop += part.getBoundingClientRect().top - box.getBoundingClientRect().top - above
}

/** Scrolls `box` only as far as it takes to see all of `part`. */
export function reveal(box: Element, part: Element | null | undefined) {
  if (!part) return
  const [outer, inner] = [box.getBoundingClientRect(), part.getBoundingClientRect()]
  if (inner.top < outer.top) box.scrollTop -= outer.top - inner.top
  else if (inner.bottom > outer.bottom) box.scrollTop += inner.bottom - outer.bottom
}
