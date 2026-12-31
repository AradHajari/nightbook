import { api } from "../api/client"

/** These memories and their neighbours, and also the ones they disagree with, because a card names them. */
export async function readAround(ids: string[]) {
  const around = await api.around(ids)
  const here = new Set([...around.notes.map(({ note }) => note), ...around.near].map(({ id }) => id))
  const rivals = around.notes.flatMap(({ note, newer }) => (newer ?? note).conflictsWith)
  const missing = [...new Set(rivals)].filter((id) => !here.has(id))
  if (!missing.length) return around
  const others = await api.around(missing)
  return { ...around, near: [...around.near, ...others.notes.map(({ note }) => note)] }
}
