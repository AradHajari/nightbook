import type { Problem } from "./problem"
import type { Topic } from "./types"

/** How the window reaches the program: by itself, or through the app it is shown in. */
export interface Transport {
  /** Asks for something in docs/API.md. Fails with a Problem. */
  request(method: string, path: string, body?: unknown, signal?: AbortSignal): Promise<unknown>
  /** Tells what changed and whether the program can be reached, until it is stopped. */
  changes(changed: (what: Topic | "all") => void, onLink: (problem: Problem | null) => void): () => void
}
