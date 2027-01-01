import { Icon } from "../parts/icon"

type Props = { at: number; of: number; onStep: (by: 1 | -1) => void }

/** Which one of how many is shown, and the way to the others. */
export function Steps({ at, of, onStep }: Props) {
  if (of < 2) return null
  return (
    <div className="steps" role="group" aria-label="Memories">
      <button className="icon-button" aria-label="Previous" onClick={() => onStep(-1)}>
        <Icon name="back" size={16} />
      </button>
      <span>
        {at + 1} of {of}
      </span>
      <button className="icon-button" aria-label="Next" onClick={() => onStep(1)}>
        <Icon name="open" size={16} />
      </button>
    </div>
  )
}

/** The first one in view: the one before the current one, or else as many of the last ones as there is room for. */
export const firstInView = (at: number, of: number, room: number) => Math.max(0, Math.min(at - 1, of - room))
