import { Icon } from "../parts/icon"
import { go, type Route } from "../route"

/** A line that leads to another page. */
export function Goes({ to, title, small }: { to: Route; title: string; small: string }) {
  return (
    <li className="line opens">
      <button className="line-open" onClick={() => go(to)}>
        <span className="line-text">
          <span dir="auto">{title}</span>
          <small>{small}</small>
        </span>
        <Icon name="open" size={16} />
      </button>
    </li>
  )
}
