import { useState } from "react"
import { asProblem, type Problem } from "../api/client"
import { useHost } from "../host/use-host"
import { SECTIONS, UNSORTED } from "../map/colours"
import { topicId, type Topic } from "../map/tree"
import { useVixiMemory } from "../vixi-memory"
import { MemoryButtons } from "../parts/memory-buttons"
import { Failed, Words } from "../parts/parts"
import { go } from "../route"
import { count } from "../words"
import { isInMustKnow, LONGEST_NAME, MOST_KNOWN } from "./place"

const ASK = "Sort my unsorted memories"

type Props = {
  topic: Topic
  /** The person writes a memory that goes here. */
  onWrite: () => void
  onMove: () => void
}

export function TopicPanel({ topic, onWrite, onMove }: Props) {
  const { canChange } = useHost()
  const [isNaming, setNaming] = useState(false)
  const isUnsorted = topic.id === topicId([UNSORTED])
  const isMustKnow = isInMustKnow(topic.place)
  // All AI apps know these by their names.
  const isKnown = isMustKnow || SECTIONS.some((name) => topic.id === topicId([name]))
  const inner = topic.topics.length
  if (isNaming) return <Rename topic={topic} onDone={() => setNaming(false)} />
  return (
    <div className="topic">
      <h2 dir="auto">{topic.name}</h2>
      <p className="quiet">
        {count(topic.count, "memory", "memories")}
        {inner > 0 && `, ${count(inner, "topic")}`}
      </p>
      {isMustKnow && (
        <p>
          Your AI apps get these with every answer. What an AI wrote comes only after you approve it, or in
          your own words. Only {MOST_KNOWN} come: the approved ones first, then the newest.
        </p>
      )}
      {isUnsorted ? (
        <div className="ask-agent">
          <p>Any of your AI apps can give them a place. Ask it:</p>
          <Words>{ASK}</Words>
        </div>
      ) : (
        canChange && (
          <MemoryButtons>
            <button className="button" onClick={onWrite}>
              Add
            </button>
            {!isKnown && (
              <button className="button" data-key="e" onClick={() => setNaming(true)}>
                Rename
              </button>
            )}
            {topic.depth > 1 && !isMustKnow && (
              <button className="button" data-key="m" onClick={onMove}>
                Move
              </button>
            )}
          </MemoryButtons>
        )
      )}
    </div>
  )
}

function Rename({ topic, onDone }: { topic: Topic; onDone: () => void }) {
  const { actions } = useVixiMemory()
  const [name, setName] = useState(topic.name)
  const [problem, setProblem] = useState<Problem | null>(null)
  const [isSaving, setSaving] = useState(false)
  const next = name.trim()
  const place = [...topic.place.slice(0, -1), next]
  const isSame = topicId(place) === topic.id
  const twin = !isSame && topic.up!.topics.find((one) => one.id === topicId(place))
  // A slash is what stands between two names.
  const mayNot = !next || /[/›]/.test(next)
  const save = async () => {
    if (mayNot || isSaving) return
    if (next === topic.name) return onDone()
    setSaving(true)
    try {
      await actions.move(topic.place, place, `${topic.name} is now ${next}`)
      go({ page: "topic", place })
      onDone()
    } catch (cause) {
      setProblem(asProblem(cause))
      setSaving(false)
    }
  }
  return (
    <form
      className="edit"
      aria-label={`Rename ${topic.name}`}
      onKeyDown={(event) => {
        if (event.key !== "Escape") return
        event.stopPropagation()
        onDone()
      }}
      onSubmit={(event) => {
        event.preventDefault()
        void save()
      }}
    >
      <label>
        Name
        <input
          dir="auto"
          value={name}
          maxLength={LONGEST_NAME}
          autoFocus
          autoComplete="off"
          onFocus={(event) => event.target.select()}
          onChange={(event) => setName(event.target.value)}
        />
      </label>
      {twin && <p className="quiet small">There is one with this name already. The two become one.</p>}
      {problem && <Failed problem={problem} />}
      <div className="actions">
        <button className="button strong" disabled={mayNot || isSaving}>
          {twin ? "Make them one" : "Rename"}
        </button>
        <button className="button" type="button" onClick={onDone}>
          Cancel
        </button>
      </div>
    </form>
  )
}
