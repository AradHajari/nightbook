import { useDeferredValue, useEffect, useMemo, useRef, useState, useSyncExternalStore } from "react"
import { api, type Problem } from "./api/client"
import type { Memory, Pairing, Session } from "./api/types"
import { coversList } from "./details/covers"
import { Details, type DetailsRoute } from "./details/details"
import { Help } from "./help"
import { askFor, useHost } from "./host/use-host"
import { keep, useKept } from "./kept"
import { Column, TABS, type Tab } from "./list/column"
import { useNightbook } from "./nightbook"
import { media } from "./media"
import { IconButton, OPEN, Said } from "./parts/parts"
import { Toaster } from "./parts/toaster"
import { currentRoute, go, goBack, useRoute, type Route } from "./route"
import { useSearch } from "./search/use-search"
import { LostComputers } from "./settings/lost"
import { AddComputer, AddWay, JoinComputer } from "./settings/pairing"
import { Recovery } from "./settings/recovery"
import { Settings } from "./settings/settings"
import { needsYou } from "./needs-you"
import { mapOf, notesOn, subjectId, type Mark } from "./sky/graph"
import { SkyView } from "./sky/sky-view"
import { useRecent } from "./sky/use-recent"
import { FirstRun, isFirstRun } from "./start/first-run"
import { clock } from "./words"

export function Window({ offline }: { offline: Problem | null }) {
  const { state, memory } = useNightbook()
  const { embedded, card, canChange, canGrow, query } = useHost()
  const route = useRoute()
  const search = useSearch(memory.value, query)
  const field = useRef<HTMLInputElement>(null)
  const [tab, setTab] = useTab(memory.value)
  const [help, setHelp] = useState(false)
  const [first, setFirst] = useState<boolean | null>(null)
  const [step, setStep] = useState(1)
  /** New recovery words are asked for once each time the window opens. */
  const [later, setLater] = useState(false)
  /** The conversation that is being read. */
  const [session, setSession] = useState<Session | null>(null)

  const details = "id" in route ? (route as DetailsRoute) : null
  // Decided once: connecting an agent on the way does not end the first steps.
  if (first === null && state.value) setFirst(!embedded && isFirstRun(state.value))
  // They are over when the person has seen or skipped them, or another computer brought the memory.
  const isNew = useKept("started") !== true && first === true
  const starting = isNew && route.page === "home"
  const writing = !later && !embedded && route.page === "home" && state.value?.sharing.wordsWait === true
  const stage = starting || writing || ["add", "way", "join", "recovery", "lost"].includes(route.page)
  const away = stage || route.page === "settings"

  const open = useOpenStar(route, memory.value, session?.project ?? null)
  const isProject = memory.value?.projects.some((project) => project.name === open)
  const talks = useRecent(isProject ? open : null, session)
  const selected = route.page === "subject" ? subjectId(route.id) : (details?.id ?? null)
  // Letters and rows come first, and the map follows a frame later.
  const lit = useDeferredValue(search.lit)
  const look = useMemo(() => ({ selected, lit, open }), [selected, lit, open])
  const isNarrow = useSyncExternalStore(narrow.follow, narrow.matches)
  // Around an open star the map needs the room that the details would take beside the list.
  const isOver = !card && (isNarrow || (open !== null && route.page !== "session"))

  /** One step out: from a note to the star it was opened from, and from there to the whole map. */
  const close = () => {
    const star = memory.value && mapOf(memory.value).large.find((mark) => mark.id === open)
    if (!star || selected === open) go({ page: "home" })
    else go(routeTo(star))
  }
  /** Out of what was begun in the settings, or in the first steps. */
  const closeStage = () => go(isNew ? { page: "home" } : { page: "settings", at: "computers" })
  useGoOnAdding(embedded ? undefined : state.value?.pairing)
  useKeys({ field, away, setTab, close, closeStage, onHelp: () => setHelp((open) => !open) })

  const pick = (mark: Mark | null) => {
    if (!mark) return close()
    if (mark.kind === "session") return go({ page: "session", id: mark.id, message: null })
    go(mark.kind === "note" ? { page: "note", id: mark.id } : routeTo(mark))
  }
  // A search is about the whole memory, not about the star that was open.
  useEffect(() => {
    if (search.on && ["project", "subject"].includes(route.page)) go({ page: "home" })
  }, [search.on])

  const waiting = state.value === null || memory.value === null
  return (
    <div className="window">
      {offline && memory.value && <Offline problem={offline} />}
      <div className="inside">
        <div
          className="frame"
          data-card={card || undefined}
          data-details={details?.page}
          data-over={isOver || undefined}
          data-away={away || undefined}
          inert={away}
        >
          <Column
            tab={tab}
            setTab={setTab}
            search={search}
            field={field}
            open={isProject ? open : null}
            onHelp={() => setHelp(true)}
          />
          {details && <Details route={details} onSession={setSession} onClose={close} />}
          <SkyView
            graph={stage || waiting ? null : mapOf(memory.value!)}
            talks={talks}
            look={look}
            filling={state.value?.indexing.reading ?? false}
            canZoom={!canGrow}
            onPick={pick}
          />
          {canGrow && (
            <div className="grow" data-control>
              <IconButton icon="grow" label="Use the whole window" onClick={() => askFor("fullscreen")} />
            </div>
          )}
        </div>
        {starting && state.value && <FirstRun state={state.value} step={step} onStep={setStep} />}
        {route.page === "settings" && <Settings at={route.at} />}
        {route.page === "add" && <AddComputer onClose={closeStage} />}
        {route.page === "way" && <AddWay known={route.known} />}
        {route.page === "join" && <JoinComputer onClose={closeStage} />}
        {route.page === "lost" && state.value && (
          <LostComputers state={state.value} onDone={() => keep({ started: true })} />
        )}
        {route.page === "recovery" && <Recovery />}
        {writing && <Recovery onClose={() => setLater(true)} />}
      </div>
      <Toaster />
      {help && <Help canChange={canChange} onClose={() => setHelp(false)} />}
    </div>
  )
}

/** What was read stays readable, and nobody takes it for the present. */
function Offline({ problem }: { problem: Problem }) {
  const { embedded } = useHost()
  const [since] = useState(() => Date.now())
  const next = embedded || problem.late ? "" : ` To start it again, run \`${OPEN}\``
  return (
    <p className="offline" role="alert">
      <Said>{`${problem.message} You see how things were at ${clock(since)}.${next}`}</Said>
    </p>
  )
}

/** Where the list, the map and the details do not fit beside each other, the details lie over the list. */
const narrow = media("(max-width: 1239px)")

/** A subject goes by its name in the address, as a project does. */
const routeTo = ({ kind, id, name }: Mark): Route =>
  kind === "project" ? { page: "project", id } : { page: "subject", id: name }

/** The large star whose notes stand around it. It stays open while one of them is read. */
function useOpenStar(route: Route, memory: Memory | null, sessionProject: string | null) {
  const [last, setLast] = useState<string | null>(null)
  const isFromThere = (id: string) =>
    last !== null && memory !== null && notesOn(memory, last).some((note) => note.id === id)
  const open =
    route.page === "project"
      ? route.id
      : route.page === "subject"
        ? subjectId(route.id)
        : route.page === "session"
          ? (sessionProject ?? last)
          : route.page === "note" && isFromThere(route.id)
            ? last
            : null
  if (open !== last) setLast(open)
  return open
}

/** While a computer is being added both sides wait for the person. A window that was closed and opens again goes on there. */
function useGoOnAdding(stage: Pairing["stage"] | undefined) {
  const isFirst = useRef(true)
  useEffect(() => {
    if (!stage || !isFirst.current) return
    isFirst.current = false
    const isHome = () => currentRoute().page === "home"
    if (!isHome() || !["waiting", "compare", "finishing"].includes(stage)) return
    const goOn = ({ role }: Pairing) => isHome() && go({ page: role === "new" ? "join" : "add" })
    api.pairing().then(goOn, () => {})
  }, [stage])
}

/** Opens on what they chose, or else on what needs the person. As long as there is no note, on the conversations. */
function useTab(memory: Memory | null) {
  const tab = useKept("tab")
  const needs = memory?.notes.some(needsYou)
  const chosen = TABS.find((name) => name === tab)
  const hasOnlyTalks = memory?.projects.length && !memory.notes.length
  return [
    chosen ?? (needs ? "review" : hasOnlyTalks ? "sessions" : "notes"),
    (tab: Tab) => keep({ tab }),
  ] as const
}

type Keys = {
  field: React.RefObject<HTMLInputElement | null>
  /** Another page lies over the map and the list, and only Escape means something there. */
  away: boolean
  setTab: (tab: Tab) => void
  close: () => void
  closeStage: () => void
  onHelp: () => void
}

/** Keys for the map and the list, except while the person writes or a dialog is open. */
function useKeys(keys: Keys) {
  const { toast } = useNightbook()
  const latest = useRef({ ...keys, toast })
  useEffect(() => {
    latest.current = { ...keys, toast }
  })
  useEffect(() => {
    const press = (event: KeyboardEvent) => {
      const { field, away, setTab, close, closeStage, onHelp, toast } = latest.current
      const target = event.target as HTMLElement
      const writing = target.closest("input:not([type=radio], [type=checkbox]), textarea") !== null
      const command = event.metaKey || event.ctrlKey
      if (document.querySelector("dialog[open]") || (away && event.key !== "Escape")) return

      if (command && event.key === "k") field.current?.focus()
      else if (command && event.key === "z" && !writing && toast?.undo) toast.undo()
      else if (writing || command || event.altKey) return
      else if (event.key === "/") field.current?.focus()
      else if (event.key === "?") onHelp()
      else if (event.key === "m") document.querySelector<HTMLElement>(".sky-map")?.focus()
      else if (event.key === "Escape") leave(close, closeStage)
      else if (["1", "2", "3"].includes(event.key)) {
        setTab(TABS[Number(event.key) - 1])
        if (coversList()) go({ page: "home" })
      } else if (["a", "f", "e"].includes(event.key)) pressInDetails(event.key, target)
      else return
      event.preventDefault()
    }
    addEventListener("keydown", press)
    return () => removeEventListener("keydown", press)
  }, [])
}

/** One step out: from a computer flow to the settings, from the map to the chat. */
function leave(close: () => void, closeStage: () => void) {
  const { page } = currentRoute()
  if (page === "way" || page === "join") return goBack()
  if (page === "add" || page === "recovery") return closeStage()
  // Recovery words are long to type, so no key throws them away.
  if (page === "lost") return
  if (page === "home") askFor("inline")
  close()
}

/** The key means what is open, unless the focus is on something else in a list. */
function pressInDetails(key: string, focus: HTMLElement) {
  const row = focus.closest(".row")
  if (row && !row.hasAttribute("data-chosen")) return
  const name = { a: "Approve", f: "Forget", e: "Edit" }[key]
  const buttons = document.querySelectorAll<HTMLButtonElement>(".details .actions .button")
  ;[...buttons].find((button) => button.textContent === name && !button.closest("[inert]"))?.click()
}
