import { useEffect, useRef, useState, type ReactNode } from "react"
import { changedHere } from "../api/changes"
import { api, asProblem, type Problem } from "../api/client"
import type { State } from "../api/types"
import { useHost } from "../host/use-host"
import { useNightbook } from "../nightbook"
import { Failed, IconButton, Loading, Progress, Switch } from "../parts/parts"
import { bringIntoView } from "../parts/scroll"
import { go, type Part } from "../route"
import { setLook, useLook, type Look } from "../theme"
import { count, size, within } from "../words"
import { Agents } from "./agents"
import { Computers } from "./computers"
import { Repair } from "./repair"
import { Showing } from "./showing"

/** `at` is the part the person came for. */
export function Settings({ at }: { at: Part | null }) {
  const { state } = useNightbook()
  const { embedded } = useHost()
  const heading = useRef<HTMLHeadingElement>(null)
  const now = state.value
  const isThere = now !== null
  useEffect(() => {
    const part = document.querySelector<HTMLElement>(`#${at ?? "none"} h2`)
    if (part) bringIntoView(part)
    ;(part ?? heading.current)?.focus({ preventScroll: true })
  }, [at, isThere])
  return (
    <main className="page">
      <div className="page-body">
        <header className="page-top">
          <h1 ref={heading} tabIndex={-1}>
            Settings
          </h1>
          <IconButton icon="close" label="Close settings" onClick={() => go({ page: "home" })} />
        </header>
        {now ? (
          <>
            <Section title="Agents" lead="They can look things up here and save notes.">
              <Agents agents={now.agents} canStop />
            </Section>
            <Section title="When an agent uses the memory">
              <Showing settings={now.settings} />
            </Section>
            <Section id="search" title="Search">
              <Models models={now.models} />
            </Section>
            <Computers sharing={now.sharing} />
            {!embedded && (
              <Section title="Look">
                <Looks />
              </Section>
            )}
            <Section id="kept" title="Where it is kept">
              <Repair damage={now.damage} />
              <p className="kept">
                <code>{now.folder}</code>
                <small>
                  {size(now.bytes)}, version {now.version}
                </small>
              </p>
            </Section>
          </>
        ) : state.problem ? (
          <Failed problem={state.problem} again={state.again} />
        ) : (
          <Loading />
        )}
      </div>
    </main>
  )
}

type SectionProps = { id?: Part; title: string; lead?: string; action?: ReactNode; children: ReactNode }

export function Section(props: SectionProps) {
  return (
    <section className="section" id={props.id}>
      <header>
        <h2 tabIndex={props.id && -1}>{props.title}</h2>
        {props.action}
      </header>
      {props.lead && <p className="quiet">{props.lead}</p>}
      {props.children}
    </section>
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
    ready: models.waiting
      ? `Still reading, ${count(models.waiting, "passage")} to go`
      : "Runs on this computer",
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
  const names: Record<Look, string> = { auto: "Like the computer", light: "Light", dark: "Dark" }
  return (
    <fieldset className="looks">
      <legend className="unseen">Look</legend>
      {(Object.keys(names) as Look[]).map((name) => (
        <label key={name}>
          <input type="radio" name="look" checked={look === name} onChange={() => setLook(name)} />
          <span>{names[name]}</span>
        </label>
      ))}
    </fieldset>
  )
}
