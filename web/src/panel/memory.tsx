import type { ReactNode } from "react"
import { api, type Problem } from "../api/client"
import type { Note, NoteStory } from "../api/types"
import { useLive } from "../api/use-live"
import { useHost } from "../host/use-host"
import { inkOf } from "../map/colours"
import { aboutOf, type Leaf, type Tree } from "../map/tree"
import { needsYou } from "../needs-you"
import { useNightbook } from "../nightbook"
import { Elsewhere } from "../parts/elsewhere"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Loading } from "../parts/parts"
import { Written } from "../parts/written"
import { go } from "../route"
import { count, date, onDay } from "../words"
import { draftOf, setDraft, useDraft } from "./drafts"
import { EditMemory } from "./edit"
import { Way } from "./way"

type Props = {
  id: string
  tree: Tree
  onMove: () => void
  /** Going through those to check: what comes after the answer. */
  check: { later: () => void; next: () => void; more: ReactNode } | null
}

export function MemoryPanel({ id, tree, onMove, check }: Props) {
  const { isOffline } = useNightbook()
  const { canChange } = useHost()
  const { value: story, problem, again } = useLive(`note:${id}`, ["memory"], () => api.note(id))
  const draft = useDraft(id)
  const leaf = tree.byId.get(id) as Leaf | undefined
  // The map has it already, so its words are there at once.
  const note = leaf?.note ?? story?.note
  if (!note) return <Missing problem={problem} again={again} />
  if (canChange && draft) return <EditMemory key={id} note={note} draft={draft} tree={tree} />

  const others = tree.leaves.map((one) => one.note).filter((other) => note.conflictsWith.includes(other.id))
  return (
    <article className="memory">
      {others.length > 0 ? (
        <Which note={note} others={others} onKept={check?.next} />
      ) : (
        <>
          <h2 dir="auto">{note.title}</h2>
          {!isSame(note) && (
            <p className="sentence" dir="auto">
              <Written text={note.text} />
            </p>
          )}
        </>
      )}
      {!canChange ? (
        <Elsewhere />
      ) : note.hidden ? (
        <Hidden note={note} />
      ) : (
        <Actions note={note} isSettled={!needsYou(note)} onMove={onMove} check={check} />
      )}
      {check?.more}
      {!others.length && <Facts note={note} />}
      {leaf && !others.length && <AlsoAbout leaf={leaf} tree={tree} />}
      {!story && problem && !isOffline && <Failed problem={problem} again={again} />}
      {story?.newer && <Newer note={story.newer} />}
      {story && !others.length && <Said story={story} />}
      {story && <Before story={story} />}
    </article>
  )
}

/** A short sentence is its own title. */
const isSame = ({ title, text }: Note) => text.trim().replace(/\.$/, "") === title

function Missing({ problem, again }: { problem: Problem | null; again: () => void }) {
  if (problem?.gone) return <p className="quiet">This memory is not there any more.</p>
  return problem ? <Failed problem={problem} again={again} /> : <Loading />
}

type ActionsProps = Pick<Props, "onMove" | "check"> & { note: Note; isSettled: boolean }

function Actions({ note, isSettled, onMove, check }: ActionsProps) {
  const { actions } = useNightbook()
  const isDisputed = note.conflictsWith.length > 0
  const forget = () => {
    void actions.forget(note.id)
    if (check) check.next()
    else go({ page: "topic", place: note.place })
  }
  const yes = () => {
    void actions.approve([note])
    check?.next()
  }
  return (
    <div className="ask">
      {!isSettled && !isDisputed && <h3>Is this right?</h3>}
      <MemoryButtons>
        {!isSettled && !isDisputed && (
          <button className="button strong" data-key="y" onClick={yes}>
            Yes
          </button>
        )}
        {!isDisputed && (
          <button className="button" data-key="e" onClick={() => setDraft(note.id, draftOf(note))}>
            Edit
          </button>
        )}
        {isSettled && (
          <button className="button" data-key="m" onClick={onMove}>
            Move
          </button>
        )}
        {!isDisputed && (
          <button className="button" data-key="f" onClick={forget}>
            Forget
          </button>
        )}
        {check && (
          <button className="button" data-key="l" onClick={check.later}>
            Later
          </button>
        )}
      </MemoryButtons>
    </div>
  )
}

/** Memories that disagree, and one of them stays. */
function Which({ note, others, onKept }: { note: Note; others: Note[]; onKept?: () => void }) {
  const { actions } = useNightbook()
  const { canChange } = useHost()
  const all = [note, ...others].sort((a, b) => b.made - a.made)
  const keep = (one: Note) => {
    void actions.keep(one)
    if (onKept) onKept()
    else go({ page: "note", id: one.id })
  }
  return (
    <>
      <h2>{canChange ? "Which one is right?" : "These disagree"}</h2>
      {all.map((one) => (
        <section className="side" key={one.id} aria-label={one.title}>
          <h3 dir="auto">{one.title}</h3>
          {!isSame(one) && (
            <p className="sentence" dir="auto">
              <Written text={one.text} />
            </p>
          )}
          <WhoSaved note={one} />
          {canChange && (
            <MemoryButtons>
              <button
                className={one === all[0] ? "button strong" : "button"}
                aria-label={`This one: ${one.title}`}
                onClick={() => keep(one)}
              >
                This one
              </button>
            </MemoryButtons>
          )}
        </section>
      ))}
      {canChange && (
        <p className="quiet small">The other {others.length > 1 ? "ones are" : "one is"} forgotten.</p>
      )}
    </>
  )
}

function WhoSaved({ note }: { note: Note }) {
  const { names } = useNightbook()
  const who =
    note.agent === null
      ? "You wrote this"
      : note.agent === "import"
        ? "Imported"
        : `${names.agent(note.agent)} saved this`
  return (
    <small>
      {who} {onDay(note.made)}
      {names.on(note.computer)}.
    </small>
  )
}

function Facts({ note }: { note: Note }) {
  const { used } = note
  return (
    <p className="facts">
      <WhoSaved note={note} />{" "}
      <small>
        {!used
          ? "Not used yet."
          : used.times === 1
            ? `Used once, ${onDay(used.at)}.`
            : `Used ${used.times.toLocaleString("en")} times, last ${onDay(used.at)}.`}
      </small>
    </p>
  )
}

function AlsoAbout({ leaf, tree }: { leaf: Leaf; tree: Tree }) {
  const about = aboutOf(leaf, tree.topics)
  if (!about.length) return null
  return (
    <section className="part">
      <h3>Also about</h3>
      <ul className="chips">
        {about.map(({ name, topic }) => (
          <li key={name}>
            {topic ? (
              <button
                className="chip"
                style={{ color: inkOf(topic.place[0]) }}
                onClick={() => go({ page: "topic", place: topic.place })}
              >
                {name}
              </button>
            ) : (
              <span className="chip">{name}</span>
            )}
          </li>
        ))}
      </ul>
    </section>
  )
}

/** The person's own words, if it came from them. */
function Said({ story: { note, message } }: { story: NoteStory }) {
  const text = message?.text ?? note.quote
  if (!text || text === note.text) return null
  return (
    <section className="part">
      <h3>{message ? `You said ${onDay(message.said)}` : "In your words"}</h3>
      <blockquote dir="auto">{text}</blockquote>
    </section>
  )
}

function Newer({ note }: { note: Note }) {
  return (
    <section className="part">
      <h3>Replaced {onDay(note.made)} by</h3>
      <button className="link" dir="auto" onClick={() => go({ page: "note", id: note.id })}>
        {note.title}
      </button>
    </section>
  )
}

function Before({ story: { history } }: { story: NoteStory }) {
  if (!history.length) return null
  return (
    <details className="part before">
      <summary>
        Replaced {history.length === 1 ? "an earlier one" : count(history.length, "earlier one")}
      </summary>
      <ol>
        {history.map(({ note: old, until }) => (
          <li key={old.id}>
            <p dir="auto">
              <Written text={old.text} />
            </p>
            <small>Until {date(until)}</small>
          </li>
        ))}
      </ol>
    </details>
  )
}

function Hidden({ note }: { note: Note }) {
  const { actions } = useNightbook()
  return (
    <div className="ask">
      <h3>You forgot this.</h3>
      <MemoryButtons>
        <button className="button strong" onClick={() => actions.bringBack(note.id)}>
          Bring back
        </button>
      </MemoryButtons>
    </div>
  )
}

export function MemoryWay({ id, tree }: { id: string; tree: Tree }) {
  const leaf = tree.byId.get(id) as Leaf | undefined
  return leaf ? <Way place={leaf.up.place} /> : <span />
}
