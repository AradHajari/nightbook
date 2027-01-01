import { inkOf } from "../map/colours"
import { go } from "../route"

/** Where something is, in its colour. Each name can be pressed. */
export function Way({ place, isLast = false }: { place: string[]; isLast?: boolean }) {
  return (
    <p className="way" style={{ color: inkOf(place[0]) }}>
      {place.map((name, i) => (
        <span key={i}>
          {i > 0 && <span aria-hidden="true"> › </span>}
          {isLast && i === place.length - 1 ? (
            name
          ) : (
            <button onClick={() => go({ page: "topic", place: place.slice(0, i + 1) })}>{name}</button>
          )}
        </span>
      ))}
    </p>
  )
}
