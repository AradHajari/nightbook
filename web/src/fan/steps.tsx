import { Icon } from "../parts/icon"
import type { FanOf } from "./fan-of"

/** `at` is -1 while something else is shown. */
type Props = {
  fan: FanOf
  at: number
  /** The one whose words are shown while the pointer is on it. The arrows go on from `at` all the same. */
  pointed: string | null
  did?: Did
  onStep: (by: 1 | -1) => void
}
/** What the agent did with them. */
type Did = "found" | "saved"

/** Which one of how many is shown, and the way to the others. */
export function Steps({ fan, at, pointed, did, onStep }: Props) {
  if (fan.of < 2) return null
  const other = fan.stars.findIndex(({ id }) => id === pointed)
  return (
    <div className="fan-steps" role="group" aria-label="Notes and conversations">
      <button className="icon-button" aria-label="Previous" onClick={() => onStep(-1)}>
        <Icon name="back" size={16} />
      </button>
      <span>{placeOf(fan, other < 0 ? at : other, did)}</span>
      <button className="icon-button" aria-label="Next" onClick={() => onStep(1)}>
        <Icon name="open" size={16} />
      </button>
    </div>
  )
}

/** What the agent touched is counted by itself, and what lies around it by itself. */
export function placeOf({ stars, of }: FanOf, at: number, did: Did = "found") {
  const own = stars.filter((star) => star.lit).length
  if (at < 0) return `${of} in all`
  if (at >= own) return `${at - own + 1} of ${of - own} nearby`
  return own === 1 ? `${of - 1} nearby` : `${at + 1} of ${own} ${did}`
}
