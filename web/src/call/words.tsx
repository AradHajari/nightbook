import { Facts, Shortened } from "../parts/shortened"
import type { Act, Saying } from "./say"

/** Longer sentences are written smaller. */
const LONG = 100
const LINES = { large: 3, small: 4 }

/** A sign of Chinese, Japanese or Korean is as wide as two letters. */
const width = (text: string) => text.replace(/[\u2e80-\u9fff\uac00-\ud7af\uf900-\uffef]/g, "xx").length

type Props = {
  saying: Saying
  /** All of it, however long it is. */
  whole?: boolean
  onAct?: (act: Act) => void
}

/** One sentence of the memory, large, and what there is to know about it, small. */
export function Words({ saying, whole, onAct }: Props) {
  const { main, facts, needs, acts, small, own } = saying
  const size = width(main) > LONG ? "small" : "large"
  const last = acts.length ? (
    <span className="call-acts">
      {acts.map((act) => (
        <button key={act.label} data-act={act.label} onClick={() => onAct?.(act)}>
          {act.label}
        </button>
      ))}
    </span>
  ) : (
    needs && <em>{needs}</em>
  )
  return (
    <div className="call-words" data-own={own || undefined} data-size={size}>
      <div className="call-main">
        <Shortened text={main} lines={whole ? Infinity : LINES[size]} />
      </div>
      {small ? (
        <small className="facts">
          <Shortened text={small} lines={1} />
        </small>
      ) : (
        <Facts facts={facts} last={last} />
      )}
    </div>
  )
}
