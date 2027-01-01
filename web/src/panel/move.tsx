import { useState } from "react"
import type { Note } from "../api/types"
import type { Topic, Tree } from "../map/tree"
import { Choice } from "../parts/choice"
import { PlaceOption } from "./edit"
import { DEEPEST, heightOf, placesFor, type Going } from "./place"

/** What is on its way to another topic. */
export type Moving = { kind: "note"; note: Note } | { kind: "topic"; topic: Topic }

export const goingOf = (moving: Moving): Going =>
  moving.kind === "note"
    ? { here: moving.note.place, room: DEEPEST, topic: null }
    : {
        here: moving.topic.place.slice(0, -1),
        room: DEEPEST - heightOf(moving.topic),
        topic: moving.topic,
      }

type Props = {
  moving: Moving
  tree: Tree
  /** The memories are shown as a list now, and not as a map. */
  isList: boolean
  onPick: (place: string[]) => void
  onCancel: () => void
}

export function MovePanel({ moving, tree, isList, onPick, onCancel }: Props) {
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
        hint={`Press a topic ${isList ? "in the list" : "on the map"}, or write one`}
        text={text}
        autoFocus
        stays
        options={placesFor(text, tree, goingOf(moving))}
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
