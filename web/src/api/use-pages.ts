import { useRef } from "react"
import { useLive } from "./use-live"

const PAGE = 20
/** The program gives no more at once. */
const MOST = 500

type Page<T> = { items: T[]; more: boolean }

/** A long list, newest first, that grows on request. All of it that was asked for is read again when the memory changes. */
export function usePages<T>(
  key: string,
  ask: (page: { before?: number; limit: number }) => Promise<Page<T>>,
  time: (item: T) => number,
) {
  const wanted = useRef(PAGE)
  const { value, problem, again } = useLive<Page<T>>(key, ["memory"], async () => {
    const items: T[] = []
    let more = true
    let before: number | undefined
    while (more && items.length < wanted.current) {
      const page = await ask({ before, limit: Math.min(MOST, wanted.current - items.length) })
      items.push(...page.items)
      more = page.more && page.items.length > 0
      if (more) before = time(page.items.at(-1)!)
    }
    return { items, more }
  })
  const further = () => {
    wanted.current += PAGE
    again()
  }
  return { items: value?.items ?? null, more: value?.more ?? false, problem, again, further }
}
