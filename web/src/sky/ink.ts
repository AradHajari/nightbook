export type Ink = {
  sky: string
  star: string
  /** The middle and the edge of a project. */
  core: string
  limb: string
  thread: string
  threadStrength: number
  chart: string
  chartStrength: number
  dust: number
  name: string
  quiet: string
  needs: string
  halo: number
  /** The same light around the one star in the floating window. */
  glow: number
  /** What is left of a mark that is not meant right now. */
  dim: number
}

/** Light in the dark. */
export const night: Ink = {
  sky: "#080910",
  star: "#f3f0ea",
  core: "#ffffff",
  limb: "#e3e0e2",
  thread: "#c9cbe0",
  threadStrength: 0.26,
  chart: "#aab0d8",
  chartStrength: 0.075,
  dust: 0.5,
  name: "#ebeaf2",
  quiet: "#a3a3b8",
  needs: "#9d90ff",
  halo: 0.5,
  glow: 0.28,
  dim: 0.2,
}

/** Not the night turned over but a printed chart: blue-black ink on pale paper. */
export const paper: Ink = {
  sky: "#f4f4f0",
  star: "#171c38",
  core: "#2a3160",
  limb: "#171c38",
  thread: "#2b3260",
  threadStrength: 0.36,
  chart: "#39427a",
  chartStrength: 0.11,
  dust: 0,
  name: "#171c38",
  quiet: "#565b78",
  needs: "#5b4ff5",
  halo: 0.3,
  glow: 0.18,
  dim: 0.24,
}
