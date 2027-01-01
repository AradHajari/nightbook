import { Dialog } from "./parts/parts"

const COMMAND = /Mac|iP/.test(navigator.platform) ? "⌘" : "Ctrl "

const KEYS: [keys: string[], does: string, changes?: true][] = [
  [["/", `${COMMAND}K`], "Search"],
  [["←", "↑", "↓", "→"], "Move around"],
  [["Enter"], "Open"],
  [["Esc"], "Back"],
  [["+", "−", "0"], "Zoom"],
  [["Y"], "Yes, this is right", true],
  [["E"], "Edit or rename", true],
  [["M"], "Move", true],
  [["F"], "Forget", true],
  [["L"], "Later", true],
  [["R"], "Refuse a plan", true],
  [[`${COMMAND}Z`], "Undo", true],
]

export function Help({ canChange, onClose }: { canChange: boolean; onClose: () => void }) {
  return (
    <Dialog title="How to read the map" wide onClose={onClose}>
      <ul className="signs">
        <li>
          <Sign r={3.4} />A memory. What is used more is larger and brighter.
        </li>
        <li>
          <Sign r={3.4} isRing />
          Your AI saved it, and you have not said yet that it is right.
        </li>
        <li>
          <Sign r={7} />A topic. Press it, and it opens.
        </li>
        <li>
          <svg viewBox="0 0 24 24" aria-hidden="true">
            <path className="dashed" d="M2 17Q12 3 22 11" />
          </svg>
          Two topics that share memories.
        </li>
      </ul>
      <h2 className="for-keys">With the keyboard</h2>
      <dl className="keys for-keys">
        {KEYS.filter(([, , changes]) => canChange || !changes).map(([keys, does]) => (
          <div key={does}>
            <dt>
              {keys.map((key) => (
                <kbd key={key}>{key}</kbd>
              ))}
            </dt>
            <dd>{does}</dd>
          </div>
        ))}
      </dl>
      <div className="actions">
        <button className="button" onClick={onClose} data-safe>
          Close
        </button>
      </div>
    </Dialog>
  )
}

function Sign({ r, isRing }: { r: number; isRing?: boolean }) {
  return (
    <svg viewBox="0 0 24 24" aria-hidden="true">
      <circle className={isRing ? "ring" : undefined} cx="12" cy="12" r={r} />
    </svg>
  )
}
