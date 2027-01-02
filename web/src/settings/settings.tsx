import { useEffect, useState } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { State } from "../api/types"
import { useHost } from "../host/use-host"
import { useVixiMemory } from "../vixi-memory"
import { Icon } from "../parts/icon"
import { Failed, Loading, Progress, Switch } from "../parts/parts"
import { bringIntoView } from "../parts/scroll"
import { go, type Part } from "../route"
import { setLook, useLook, type Look } from "../theme"
import { count, size, within } from "../words"
import { Agents } from "./agents"
import { Computers } from "./computers"
import { Page, Section } from "./page"
import { Repair } from "./repair"
import { Showing } from "./showing"

/** `at` is the part the person came for. */
export function Settings({ at, onHelp }: { at: Part | null; onHelp: () => void }) {
  const { state } = useVixiMemory()
  const { embedded } = useHost()
  const now = state.value
  const isThere = now !== null
  useEffect(() => {
    const part = at && document.querySelector<HTMLElement>(`#${at} h2`)
    if (!part) return
    bringIntoView(part)
    part.focus({ preventScroll: true })
  }, [at, isThere])
  return (
    <Page title="Settings">
      {now ? (
        <>
          <Section id="agents" title="AI apps" lead="They save memories here, and look things up.">
            <Agents agents={now.agents} canStop />
          </Section>
          <Section title="When your AI uses the memory">
            <Showing settings={now.settings} />
          </Section>
          <Computers sharing={now.sharing} />
          <Section id="search" title="Search">
            <Models models={now.models} />
          </Section>
          {!embedded && (
            <Section title="Appearance">
              <Looks />
            </Section>
          )}
          <Section id="kept" title="What is kept">
            <Repair damage={now.damage} />
            <ul className="lines">
              <Goes
                to="forgotten"
                title="Forgotten memories"
                small="Bring them back, or erase them for good."
              />
              <Goes
                to="chats"
                title="Past chats"
                small={`${count(now.counts.sessions, "chat")} read. Search, forget or erase them.`}
              />
            </ul>
            <p className="kept">
              <code>{now.folder}</code>
              <small>
                {size(now.bytes)}, version {now.version}
              </small>
            </p>
          </Section>
          <button className="link below" onClick={onHelp}>
            How to read the map, and keys
          </button>
        </>
      ) : state.problem ? (
        <Failed problem={state.problem} again={state.again} />
      ) : (
        <Loading />
      )}
    </Page>
  )
}

function Goes({ to, title, small }: { to: "forgotten" | "chats"; title: string; small: string }) {
  return (
    <li className="line opens">
      <button className="line-open" onClick={() => go({ page: to })}>
        <span className="line-text">
          {title}
          <small>{small}</small>
        </span>
        <Icon name="open" size={16} />
      </button>
    </li>
  )
}

function Models({ models }: { models: State["models"] }) {
  const [problem, setProblem] = useState<Problem | null>(null)
  const change = async (on: boolean) => {
    setProblem(null)
    try {
      await api.models(on)
      changedHere("models")
    } catch (cause) {
      setProblem(asProblem(cause))
    }
  }
  // They are wanted from the beginning, so they are on their way, or did not arrive.
  const failed = models.state === "missing" ? models.error : null
  const loading = models.state === "downloading" || (models.state === "missing" && !failed)
  const progress = models.done ? `${size(models.done)} of ${size(models.total)}` : "On the way"
  const small = {
    missing: failed ? "Not there yet. Until then search finds only the words you type." : progress,
    off: "Off. Search finds only the words you type.",
    downloading: progress,
    ready: models.waiting ? `Still reading, ${count(models.waiting, "text")} to go` : "Runs on this computer",
  }[models.state]
  return (
    <ul className="lines">
      <li className="line">
        <span className="line-text">
          Search by meaning
          <small>{small}</small>
        </span>
        <Switch label="Search by meaning" on={models.state !== "off"} onChange={change} />
        {loading && <Progress label="Download" done={models.done} total={models.total} />}
        {failed && (
          <Failed problem={failed} again={() => change(true)}>
            {models.next !== null && <p className="quiet">It tries again {within(models.next)}.</p>}
          </Failed>
        )}
        {problem && <Failed problem={problem} />}
      </li>
    </ul>
  )
}

function Looks() {
  const look = useLook()
  const names: Record<Look, string> = { auto: "System", light: "Light", dark: "Dark" }
  return (
    <fieldset className="looks">
      <legend className="unseen">Appearance</legend>
      {(Object.keys(names) as Look[]).map((name) => (
        <label key={name}>
          <input type="radio" name="look" checked={look === name} onChange={() => setLook(name)} />
          <span>{names[name]}</span>
        </label>
      ))}
    </fieldset>
  )
}
