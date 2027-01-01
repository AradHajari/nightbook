/** What of the map is open, and what else decides how it looks. */
export type Look = {
  /** A topic. */
  open: string | null
  /** The memory that is being read. */
  chosen: string | null
  /** What a search has found. Everything else fades. */
  lit: ReadonlySet<string> | null
  /** The one of them that Enter would open. */
  best: string | null
  /** A memory or a topic that is being moved: the next topic that is pressed gets it, if it is one of these. */
  moving: { id: string; goals: ReadonlySet<string> } | null
}

export const AT_REST: Look = { open: null, chosen: null, lit: null, best: null, moving: null }
