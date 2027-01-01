import { useState } from "react"
import type { Note } from "../api/types"
import type { Topic, Tree } from "../map/tree"
import { Choice } from "../parts/choice"
import { PlaceOption } from "./edit"
import { DEEPEST, heightOf, placesFor } from "./place"

/** What is on its way to another topic. */
export type Moving = { kind: "note"; note: Note } | { kind: "topic"; topic: Topic }

/** How many names the place may have that it goes to. */
export const roomFor = (moving: Moving) =>
  moving.kind === "note" ? DEEPEST : DEEPEST - heightOf(moving.topic)

/** Where it is now. */
export const placeOf = (moving: Moving) =>
  moving.kind === "note" ? moving.note.place : moving.topic.place.slice(0, -1)

type Props = { moving: Moving; tree: Tree; onPick: (place: string[]) => void; onCancel: () => void }

export function MovePanel({ moving, tree, onPick, onCancel }: Props) {
  const [text, setText] = useState("")
  return (
    <div
      className="edit"
      onKeyDown={(event) => {
        if (event.key !== "Escape") return
        event.stopPropagation()
        onCancel()
      }}
    >
      <h2 dir="auto">{moving.kind === "note" ? moving.note.title : moving.topic.name}</h2>
      <Choice
        label="Move to"
        hint="Press a topic on the map, or write one"
        text={text}
        autoFocus
        options={placesFor(text, tree, placeOf(moving), roomFor(moving))}
        show={(option) => <PlaceOption option={option} />}
        onType={setText}
        onPick={({ place }) => onPick(place)}
      />
      <div className="actions">
        <button className="button" onClick={onCancel}>
          Cancel
        </button>
      </div>
    </div>
  )
}
