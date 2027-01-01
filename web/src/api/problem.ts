/**
 * What the person has to add before trying again: where a shared folder is, the key of a bucket, the right words, or a yes
 * to going on without what cannot be read.
 */
export type Needs = "folder" | "key" | "words" | "anyway"

/** What the program answers when it could not do something. */
export type Refused = { error?: string; help?: string | null; needs?: Needs | null }

/** Something the person has to know about: what happened, and what to do. */
export class Problem extends Error {
  readonly help: string | null
  readonly status: number
  readonly needs: Needs | null

  constructor(message: string, help: string | null, status: number, needs: Needs | null = null) {
    super(message)
    this.help = help
    this.status = status
    this.needs = needs
  }

  static from(said: Refused | null | undefined, message: string, status: number) {
    if (!said?.error) return new Problem(message, "Try again in a moment.", status)
    return new Problem(said.error, said.help ?? null, status, said.needs)
  }

  get locked() {
    return this.status === 401
  }

  /** The program answered that there is no such thing. */
  get gone() {
    return this.status === 404
  }

  /** Somebody else changed it since it was read. */
  get conflict() {
    return this.status === 409
  }

  /** It cannot be reached, or `late`: it says nothing. */
  get offline() {
    return this.status === 0 || this.late
  }

  get late() {
    return this.status === 408
  }
}

export function asProblem(cause: unknown): Problem {
  if (cause instanceof Problem) return cause
  return new Problem("Something went wrong in this window.", "Reload it and try again.", -1)
}
