/** What the page can ask of its window. src/float/window.rs grants it. */
type Wish =
  | { do: "show"; process: number | null; height: number; dark: boolean; fade: number }
  | { do: "hide"; fade: number }
  | { do: "grab" | "drag" | "drop" | "end" }
  | { do: "pictures"; show: boolean }
  | { do: "open"; url: string }

declare global {
  interface Window {
    ipc?: { postMessage: (wish: string) => void }
    /** Called by the window with where the pointer is on the page, or with nothing when it left. */
    pointer?: (x?: number, y?: number) => void
    /** Called by the window when the app it stood in was closed, hidden or minimised, and it went with it. */
    gone?: () => void
    /** Called by the window when it makes room for somebody who types, and when it is back. */
    aside?: (is: boolean) => void
  }
}

export const ask = (wish: Wish) => window.ipc?.postMessage(JSON.stringify(wish))
