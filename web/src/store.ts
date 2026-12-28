const inside = new Map<string, string>()

/**
 * What only this tab knows, until it is closed. Inside another app the browser gives no storage, and things are kept
 * while the page is there.
 */
export const store = {
  get(key: string): string | null {
    try {
      return sessionStorage.getItem(key)
    } catch {
      return inside.get(key) ?? null
    }
  },
  set(key: string, value: string) {
    try {
      sessionStorage.setItem(key, value)
    } catch {
      inside.set(key, value)
    }
  },
}
