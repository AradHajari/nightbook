import { askWords } from "./list/results"
import { useNightbook } from "./nightbook"
import { Dialog } from "./parts/parts"

const COMMAND = /Mac|iP/.test(navigator.platform) ? "⌘" : "Ctrl "

const SEARCH = "Search"
const KEYS: [keys: string[], does: string, changes?: true][] = [
  [["/", `${COMMAND}K`], SEARCH],
  [["↑", "↓"], "Move in the list"],
  [["1", "2", "3"], "Switch lists"],
  [["A"], "Approve", true],
  [["F"], "Forget", true],
  [["E"], "Edit", true],
  [[`${COMMAND}Z`], "Undo", true],
  [["M"], "Go to the map"],
  [["+", "−", "0"], "Zoom the map"],
  [["Esc"], "Close"],
  [["?"], "This help"],
]

export function Help({ canChange, onClose }: { canChange: boolean; onClose: () => void }) {
  const { state } = useNightbook()
  const keys = KEYS.flatMap((key) =>
    key[1] === SEARCH ? [key, [["Enter"], askWords(state.value)] as typeof key] : [key],
  )
  return (
    <Dialog title="On the map" wide onClose={onClose}>
      <Signs />
      <h2 className="for-keys">With the keyboard</h2>
      <dl className="keys for-keys">
        {keys
          .filter(([, , changes]) => canChange || !changes)
          .map(([keys, does]) => (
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

function Signs() {
  return (
    <ul className="signs">
      <li>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="12" cy="12" r="7" />
        </svg>
        A project or a subject. Larger means more notes.
      </li>
      <li>
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
        </svg>
        A note, tied to what it is about. Brighter means that it was needed often or lately.
      </li>
      <li>
        <svg viewBox="0 0 24 24" className="needs" aria-hidden="true">
          <circle cx="12" cy="12" r="3" />
          <circle className="ring" cx="12" cy="12" r="7.5" strokeDasharray="3.1 2.8" />
        </svg>
        A note that waits for you.
      </li>
      <li>
        <svg viewBox="0 0 24 24" className="needs" aria-hidden="true">
          <circle cx="5.5" cy="17" r="2.2" />
          <circle className="ring" cx="5.5" cy="17" r="4.8" />
          <circle cx="18.5" cy="7" r="2.2" />
          <circle className="ring" cx="18.5" cy="7" r="4.8" />
          <path className="ring" d="M9.3 14.1l5.4-4.2" />
        </svg>
        Two notes that disagree. You say which one is right.
      </li>
      <li>
        <svg viewBox="0 0 24 24" className="open" aria-hidden="true">
          <circle cx="12" cy="12" r="3.5" />
        </svg>
        A conversation, around its open project.
      </li>
    </ul>
  )
}
