import { useEffect, useRef, type KeyboardEvent, type RefObject } from "react"
import type { Memory, State } from "../api/types"
import { coversList } from "../details/covers"
import { useHost } from "../host/use-host"
import { useNightbook } from "../nightbook"
import { Icon } from "../parts/icon"
import { Logo } from "../parts/logo"
import { useFocusStays } from "../parts/focus-stays"
import { Failed, IconButton, Loading, Progress } from "../parts/parts"
import { go, type Part } from "../route"
import type { Search } from "../search/use-search"
import { asksSomething } from "../settings/questions"
import { needsYou } from "../needs-you"
import { ago, count, silences } from "../words"
import { Notes } from "./notes"
import { Results } from "./results"
import { Review } from "./review"
import { Sessions } from "./sessions"

export type Tab = "review" | "notes" | "sessions"
export const TABS: Tab[] = ["review", "notes", "sessions"]
const TITLES = { review: "Review", notes: "Notes", sessions: "Conversations" }

const firstRow = () => document.querySelector<HTMLElement>("#list .row-open")

type Props = {
  tab: Tab
  setTab: (tab: Tab) => void
  search: Search
  field: RefObject<HTMLInputElement | null>
  open: string | null
  onHelp: () => void
}

export function Column({ tab, setTab, search, field, open, onHelp }: Props) {
  const { state, memory } = useNightbook()
  const { card, canChange } = useHost()
  const nothing = memory.value !== null && !memory.value.projects.length && !memory.value.notes.length
  // A card shows only the map, until something is searched for or there is no map to show.
  const listed = !card || search.on || nothing || memory.problem !== null

  const area = useRef<HTMLElement>(null)
  useFocusStays(area, "#list .row-open")
  return (
    <aside className="column" aria-label="List" ref={area}>
      <header className="top" data-control={card || undefined}>
        <h1 className="name">
          <Logo />
          Nightbook
        </h1>
        <SearchField search={search} field={field} />
        {!card && (
          <div className="top-tools">
            <button className="icon-button help-button" aria-label="Help" title="Help" onClick={onHelp}>
              ?
            </button>
            {canChange && (
              <IconButton
                icon="settings"
                label="Settings"
                onClick={() => go({ page: "settings", at: null })}
              />
            )}
          </div>
        )}
      </header>
      {listed && (
        <div className="list-area" data-panel>
          {!search.on && !card && (
            <Tabs tab={tab} setTab={setTab} waiting={memory.value?.notes.filter(needsYou).length ?? 0} />
          )}
          <div
            className="list"
            id="list"
            role={search.on || card ? undefined : "tabpanel"}
            aria-label={search.on || card ? undefined : TITLES[tab]}
            onKeyDown={walkRows}
            onScroll={({ currentTarget: list }) => list.toggleAttribute("data-scrolled", list.scrollTop > 0)}
          >
            {state.value?.damage && memory.value && !card && <Damaged canChange={canChange} />}
            {search.on ? (
              <Results search={search} state={state.value} />
            ) : memory.value ? (
              <View tab={tab} memory={memory.value} open={open} />
            ) : memory.problem ? (
              <Failed problem={memory.problem} again={memory.again} />
            ) : (
              <Loading />
            )}
          </div>
          {state.value && !card && !memory.problem && <Status state={state.value} canChange={canChange} />}
        </div>
      )}
    </aside>
  )
}

function View({ tab, memory, open }: { tab: Tab; memory: Memory; open: string | null }) {
  if (tab === "review") return <Review notes={memory.notes} />
  if (tab === "notes") return <Notes memory={memory} />
  return <Sessions memory={memory} open={open} />
}

function SearchField({ search, field }: { search: Search; field: RefObject<HTMLInputElement | null> }) {
  // Fingers are faster than the search: what was pressed before the results were there is done when they are.
  const early = useRef<"walk" | "open" | null>(null)
  const walk = () => {
    firstRow()?.focus()
    if (early.current === "open") firstRow()?.click()
    early.current = null
  }
  useEffect(() => {
    if (early.current && !search.waiting) walk()
  }, [search.waiting])

  // An open panel makes room for the results where it lies over them.
  const uncover = () => {
    if (coversList()) go({ page: "home" })
  }
  const press = (event: KeyboardEvent<HTMLInputElement>) => {
    // While characters are put together, as for Chinese, the keys belong to that.
    if (event.nativeEvent.isComposing || event.keyCode === 229) return
    if (event.key === "Enter" && early.current) early.current = "open"
    else if (event.key === "Enter") (uncover(), void search.ask())
    else if (event.key === "Escape" && search.text) search.clear()
    else if (event.key === "Escape") field.current?.blur()
    else if (event.key === "ArrowDown" && search.waiting && !firstRow()) early.current = "walk"
    else if (event.key === "ArrowDown") walk()
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  return (
    <div className="search" role="search">
      <Icon name="search" size={18} />
      <input
        ref={field}
        type="text"
        dir="auto"
        value={search.text}
        placeholder="Search"
        aria-label="Search"
        autoComplete="off"
        spellCheck={false}
        onChange={(event) => {
          early.current = null
          uncover()
          search.type(event.target.value)
        }}
        onKeyDown={press}
      />
      {search.text ? (
        <IconButton
          icon="close"
          label="Clear search"
          size={16}
          onClick={() => (search.clear(), field.current?.focus())}
        />
      ) : (
        <kbd>/</kbd>
      )}
    </div>
  )
}

function Tabs({ tab, setTab, waiting }: { tab: Tab; setTab: (tab: Tab) => void; waiting: number }) {
  const buttons = useRef<HTMLDivElement>(null)
  const press = (event: KeyboardEvent) => {
    const step = event.key === "ArrowRight" ? 1 : event.key === "ArrowLeft" ? -1 : 0
    if (!step) return
    const next = (TABS.indexOf(tab) + step + TABS.length) % TABS.length
    setTab(TABS[next])
    ;(buttons.current!.children[next] as HTMLElement).focus()
  }
  return (
    <div className="tabs" role="tablist" aria-label="Show" ref={buttons} onKeyDown={press}>
      {TABS.map((name) => (
        <button
          key={name}
          role="tab"
          aria-selected={tab === name}
          aria-controls="list"
          tabIndex={tab === name ? 0 : -1}
          onClick={() => setTab(name)}
        >
          {TITLES[name]}
          {name === "review" && waiting > 0 && <span className="badge">{waiting.toLocaleString("en")}</span>}
        </button>
      ))}
    </div>
  )
}

/** Up and down, or k and j, walk through whatever the list shows. */
function walkRows(event: KeyboardEvent<HTMLElement>) {
  const step =
    event.key === "ArrowDown" || event.key === "j" ? 1 : event.key === "ArrowUp" || event.key === "k" ? -1 : 0
  if (!step || event.metaKey || event.ctrlKey || event.altKey) return
  const rows = [
    ...event.currentTarget.querySelectorAll<HTMLElement>(
      ".row-open, .fold, .more, .ask, .group-title .link, .forgotten summary",
    ),
  ]
  const row =
    (event.target as HTMLElement).closest("li")?.querySelector<HTMLElement>(".row-open") ?? event.target
  const next = rows[rows.indexOf(row as HTMLElement) + step]
  if (!next) return
  next.focus()
  event.preventDefault()
}

/** One damaged page takes only a part away. The rest stays in the lists. */
function Damaged({ canChange }: { canChange: boolean }) {
  const said = { text: "A part of your memory is damaged.", help: "All that can still be read is here." }
  return (
    <Failed problem={said}>
      {canChange && (
        <button className="button small" onClick={() => go({ page: "settings", at: "kept" })}>
          What to do
        </button>
      )}
    </Failed>
  )
}

/** One quiet line about what goes on in the background, the most important first. */
function Status({ state, canChange }: { state: State; canChange: boolean }) {
  const { indexing, models, sharing } = state
  const needs = (text: string, at: Part) =>
    canChange ? (
      <button className="status needs" onClick={() => go({ page: "settings", at })}>
        {text}
      </button>
    ) : (
      <p className="status needs">{text}</p>
    )
  const asks = asksSomething(sharing)
  if (canChange && asks.computers) return needs("Your computers need a look", "computers")
  if (canChange && asks.ways) return needs("Your computers need a look", "ways")
  if (indexing.reading && indexing.done < indexing.total) {
    return (
      <div className="status">
        Reading {indexing.done.toLocaleString("en")} of {count(indexing.total, "conversation")}
        <Progress label="Reading conversations" done={indexing.done} total={indexing.total} />
      </div>
    )
  }
  if (models.state === "downloading") {
    return (
      <div className="status">
        Getting the search models
        <Progress label="Getting the search models" done={models.done} total={models.total} />
      </div>
    )
  }
  const shared = Math.max(0, ...sharing.routes.map((route) => route.ok ?? 0))
  if (!sharing.on || !shared) return null
  const silent = silences(sharing.computers)
  const text = (
    <>
      {count(sharing.computers.length, "computer")}, shared {ago(shared)}
      {silent && <small>{silent}</small>}
    </>
  )
  if (!canChange) return <p className="status">{text}</p>
  return (
    <button className="status" onClick={() => go({ page: "settings", at: "computers" })}>
      {text}
    </button>
  )
}
