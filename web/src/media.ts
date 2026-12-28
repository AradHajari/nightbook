/**
 * Whether something is true of this screen, and word of it when that changes. Chrome does not tell of a change if somebody
 * asks the same object for its state just before. So it is asked once, and from then on only listened to.
 */
export function media(query: string) {
  const screen = matchMedia(query)
  const listeners = new Set<() => void>()
  let { matches } = screen
  screen.addEventListener("change", (change) => {
    matches = change.matches
    for (const tell of listeners) tell()
  })
  return {
    matches: () => matches,
    follow(tell: () => void) {
      listeners.add(tell)
      return () => void listeners.delete(tell)
    },
  }
}
