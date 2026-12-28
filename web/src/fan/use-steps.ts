import { useMemo, useState } from "react"
import type { Around } from "../api/types"
import { fanOf } from "./fan-of"

/**
 * Goes through what a card is about, one after the other and around. The current one is known by its id, because others
 * can come and go meanwhile. `all` reads those of a large project that are not here yet.
 */
export function useSteps(around: Around | null, all: () => Promise<Around | null>) {
  const [current, show] = useState<string | null>(null)
  const fan = useMemo(() => around && fanOf(around), [around])
  const at = Math.max(0, fan?.stars.findIndex(({ id }) => id === current) ?? 0)
  const step = async (by: 1 | -1) => {
    if (!fan) return
    const everything = fan.of > fan.stars.length ? await all() : null
    const { stars } = everything ? fanOf(everything) : fan
    show(stars.at((at + by) % stars.length)!.id)
  }
  return { fan, at, star: fan?.stars[at] ?? null, show, step }
}
