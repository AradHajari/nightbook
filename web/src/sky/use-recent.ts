import { useMemo } from "react"
import { api } from "../api/client"
import type { Session } from "../api/types"
import { useLive } from "../api/use-live"

const RECENT = 12

/** The conversations that stand around the open project: the newest, and the one that is being read. */
export function useRecent(open: string | null, read: Session | null) {
  const recent = useLive(`recent:${open}`, ["memory"], async () =>
    open ? (await api.sessions({ project: open, limit: RECENT })).sessions : [],
  )
  return useMemo(() => {
    const newest = recent.value ?? []
    if (read?.project !== open || newest.some(({ id }) => id === read.id)) return newest
    return [read, ...newest]
  }, [recent.value, open, read])
}
