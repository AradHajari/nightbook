import { useState } from "react"
import { api } from "../api/client"
import type { Note } from "../api/types"
import { usePages } from "../api/use-pages"
import { inkOf } from "../map/colours"
import { useVixiMemory } from "../vixi-memory"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Loading } from "../parts/parts"
import { unmarked, wayOf } from "../words"
import { EraseDialog } from "./erase"
import { Page } from "./page"

/** Every memory that was forgotten, with the way back and the way out. */
export function Forgotten() {
  const { actions } = useVixiMemory()
  const [erased, setErased] = useState<Note | null>(null)
  const { items, more, problem, again, further } = usePages<Note>(
    "forgotten memories",
    async (page) => {
      const { notes, more } = await api.forgotten(page)
      return { items: notes, more }
    },
    (note) => note.made,
  )
  return (
    <Page
      title="Forgotten"
      lead={
        items?.length === 0
          ? "You have not forgotten anything."
          : "Your AI does not see these any more. You can bring them back."
      }
      isInner
    >
      {problem ? (
        <Failed problem={problem} again={again} />
      ) : !items ? (
        <Loading />
      ) : (
        <ul className="lines" aria-label="Forgotten memories">
          {items.map((note) => (
            <li className="line old" key={note.id}>
              <span className="line-text">
                <span dir="auto">{note.title}</span>
                <small dir="auto">{unmarked(note.text)}</small>
                <small style={{ color: inkOf(note.place[0]) }}>{wayOf(note.place)}</small>
              </span>
              <MemoryButtons>
                <button className="button small" onClick={() => actions.bringBack(note.id)}>
                  Bring back
                </button>
                <button className="button small" onClick={() => setErased(note)}>
                  Erase for good
                </button>
              </MemoryButtons>
            </li>
          ))}
        </ul>
      )}
      {more && (
        <button className="link more" onClick={further}>
          Show earlier ones
        </button>
      )}
      {erased && (
        <EraseDialog id={erased.id} what="memory" words={erased.text} onClose={() => setErased(null)} />
      )}
    </Page>
  )
}
