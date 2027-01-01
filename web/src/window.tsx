import { useEffect, useLayoutEffect, useMemo, useRef, useState, useSyncExternalStore } from "react"
import { api, type Problem } from "./api/client"
import type { Note, Pairing } from "./api/types"
import { EmptyMap } from "./empty"
import { Help } from "./help"
import { askFor, useHost } from "./host/use-host"
import { keep, useKept } from "./kept"
import { ListView } from "./list/list"
import { UNSORTED } from "./map/colours"
import { AT_REST, type Look } from "./map/look"
import { MapView } from "./map/map-view"
import { topicId, type Node, type Topic, type Tree } from "./map/tree"
import { media } from "./media"
import { News } from "./news"
import { useNightbook } from "./nightbook"
import { besides, useCheck } from "./panel/check"
import { MemoryPanel, MemoryWay } from "./panel/memory"
import { leaveOut, NEW, setDraft, useDraft } from "./panel/drafts"
import { EditMemory } from "./panel/edit"
import { goingOf, MovePanel, type Moving } from "./panel/move"
import { Panel } from "./panel/panel"
import { mayGoTo } from "./panel/place"
import { TopicPanel } from "./panel/topic"
import { Way } from "./panel/way"
import { MemoryButtons } from "./parts/memory-buttons"
import { Failed, IconButton, Loading } from "./parts/parts"
import { Toaster } from "./parts/toaster"
import { currentRoute, go, goBack, useRoute, type Route } from "./route"
import { SearchField } from "./search/search"
import { useSearch } from "./search/use-search"
import { Chats } from "./settings/chats"
import { Forgotten } from "./settings/forgotten"
import { LostComputers } from "./settings/lost"
import { AddComputer, AddWay, JoinComputer } from "./settings/pairing"
import { Recovery } from "./settings/recovery"
import { Settings } from "./settings/settings"
import { FirstRun, isFirstRun } from "./start/first-run"
import { wayOf } from "./words"

const STAGES = ["add", "way", "join", "recovery", "lost"]
const PAGES = ["settings", "chats", "forgotten"]

export function Window({ offline }: { offline: Problem | null }) {
  const { state, notes, tree } = useNightbook()
  const { embedded, card, canChange, canGrow } = useHost()
  const route = useRoute()
  const [help, setHelp] = useState(false)
  const [first, setFirst] = useState<boolean | null>(null)
  const [step, setStep] = useState(1)
  /** New recovery words are asked for once each time the window opens. */
  const [later, setLater] = useState(false)

  // Decided once: connecting an agent on the way does not end the first steps.
  if (first === null && state.value) setFirst(!embedded && isFirstRun(state.value))
  // They are over when the person has seen or skipped them, or another computer brought the memory.
  const isNew = useKept("started") !== true && first === true
  const starting = isNew && route.page === "home"
  const writing = !later && !embedded && route.page === "home" && state.value?.sharing.wordsWait === true
  const isStage = starting || writing || STAGES.includes(route.page)
  const isAway = isStage || PAGES.includes(route.page)
  /** Out of what was begun in the settings, or in the first steps. */
  const closeStage = () => go(isNew ? { page: "home" } : { page: "settings", at: "computers" })
  useKeys(isAway, ({ key, isWriting }) => key === "Escape" && !isWriting && leave(route.page, closeStage))
  useGoOnAdding(embedded ? undefined : state.value?.pairing)

  return (
    <div className="window">
      {notes.value && <News state={isAway ? null : state.value} offline={offline} />}
      <div className="inside">
        <div className="frame" data-card={card || undefined} data-away={isAway || undefined} inert={isAway}>
          {tree && !isStage ? (
            <Memory
              tree={tree}
              route={route}
              isAway={isAway}
              isGrowing={canGrow}
              onHelp={() => setHelp((open) => !open)}
            />
          ) : notes.problem && !offline ? (
            <div className="middle">
              <Failed problem={notes.problem} again={notes.again} />
            </div>
          ) : (
            !isStage && (
              <div className="middle">
                <Loading />
              </div>
            )
          )}
        </div>
        {starting && state.value && <FirstRun state={state.value} step={step} onStep={setStep} />}
        {route.page === "settings" && <Settings at={route.at} onHelp={() => setHelp(true)} />}
        {route.page === "chats" && <Chats />}
        {route.page === "forgotten" && <Forgotten />}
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

/** So narrow that a list says more than a map. */
const tiny = media("(max-width: 519px)")

type MemoryProps = {
  tree: Tree
  route: Route
  isAway: boolean
  isGrowing: boolean
  onHelp: () => void
}

/** The map or the list, what is open on it, and the search over it. */
function Memory({ tree, route, isAway, isGrowing, onHelp }: MemoryProps) {
  const { state, notes, actions, tell, fail, toast } = useNightbook()
  const { card, canChange, query } = useHost()
  const field = useRef<HTMLInputElement>(null)
  const search = useSearch(notes.value, query)
  const [isSearching, setSearching] = useState(query !== null)
  const [at, setAt] = useState(0)
  const [moving, setMoving] = useState<Moving | null>(null)
  /** The memory that the person writes. */
  const written = useDraft(NEW)
  const isTiny = useSyncExternalStore(tiny.follow, tiny.matches)
  const view = useKept("view")
  const isList = !card && (isTiny ? view !== "map" : view === "list")

  const id = route.page === "note" ? route.id : null
  const leaf = id === null ? undefined : tree.byId.get(id)
  const topic = route.page === "topic" ? (tree.byId.get(topicId(route.place)) as Topic | undefined) : leaf?.up
  const check = useCheck(tree, id)
  useNearest(tree, route)

  const isFinding = isSearching && search.on
  const best = isFinding ? (search.found[at]?.note.id ?? null) : null
  const look = useMemo((): Look => {
    if (moving) {
      const going = goingOf(moving)
      const goals = tree.topics.filter(({ depth, place }) => depth && mayGoTo(place, going))
      const { id } = moving.kind === "note" ? moving.note : moving.topic
      return { ...AT_REST, moving: { id, goals: new Set(goals.map((goal) => goal.id)) } }
    }
    if (isFinding) return { ...AT_REST, lit: search.lit, best }
    return { ...AT_REST, open: topic?.id ?? null, chosen: leaf && !written ? id : null }
  }, [tree, moving, isFinding, search.lit, best, topic?.id, leaf !== undefined, id, written !== null])

  /** One step out: from a memory to its topic, from there to where that grows, and at last to the whole map. */
  const close = () => {
    if (moving) return setMoving(null)
    if (written) return leaveOut(NEW, written, tell)
    if (leaf && topic && !check.isOn) return go({ page: "topic", place: topic.place })
    const up = !leaf && topic?.up
    go(up && up.depth ? { page: "topic", place: up.place } : { page: "home" })
  }
  const move = async (place: string[]) => {
    const what = moving!
    setMoving(null)
    if (what.kind === "note") return actions.moveNote(what.note, place)
    const to = [...place, what.topic.name]
    try {
      await actions.move(what.topic.place, to, `Moved ${what.topic.name} to ${wayOf(place)}`)
      go({ page: "topic", place: to })
    } catch (cause) {
      fail(cause)
    }
  }
  /** Something else begins, so nothing is moved any more, and no memory written. */
  const drop = () => {
    setMoving(null)
    if (written) leaveOut(NEW, written, tell)
  }
  /** The person writes a memory. It goes where they are now, until they say something else. */
  const write = () => {
    setMoving(null)
    setSearching(false)
    setDraft(NEW, { title: "", text: "", about: [], ...written, place: placeToWrite(topic) })
  }
  const pick = (node: Node | null) => {
    const goal = node?.kind === "leaf" ? node.up : node
    if (moving) {
      if (goal && look.moving!.goals.has(goal.id)) void move(goal.place)
      return
    }
    if (isFinding && !node) return
    setSearching(false)
    // Pressing a topic says where it goes, and shows what is there.
    if (written) {
      if (!goal?.up) return
      setDraft(NEW, { ...written, place: placeToWrite(goal) })
      // On the empty map there is nothing to open.
      if (tree.byId.has(goal.id)) go({ page: "topic", place: goal.place })
      return
    }
    if (!node) return close()
    // What is open already closes.
    if (node === topic && !leaf) return close()
    if (node.kind === "leaf") go({ page: "note", id: node.id })
    else go(node.up ? { page: "topic", place: node.place } : { page: "home" })
  }
  useKeys(!isAway, ({ key, isCommand, isWriting }) => {
    if (isCommand && key === "z" && !isWriting && toast?.undo) toast.undo()
    else if ((isCommand && key === "k") || (key === "/" && !isCommand && !isWriting)) {
      field.current?.focus()
      setSearching(true)
    } else if (isWriting || isCommand) return false
    else if (key === "?") onHelp()
    else if (key === "Escape") {
      if (route.page === "home") askFor("inline")
      close()
    } else {
      const button = document.querySelector<HTMLElement>(
        `.panel [data-key="${CSS.escape(key.toLowerCase())}"]`,
      )
      if (!button || button.closest("[inert]")) return false
      button.click()
    }
    return true
  })

  const others = check.isOn && leaf?.kind === "leaf" && !leaf.note.conflictsWith.length ? besides(leaf) : []
  const isEmpty = !tree.leaves.length
  const panel = moving ? (
    <Panel
      key="panel"
      id="move"
      label="Move"
      way={<Way place={wayBefore(moving)} />}
      takesFocus={false}
      onClose={close}
    >
      <MovePanel moving={moving} tree={tree} isList={isList} onPick={move} onCancel={close} />
    </Panel>
  ) : canChange && written ? (
    <Panel
      key="panel"
      id={NEW}
      label="A new memory"
      way={<p className="way">New memory</p>}
      takesFocus={false}
      onClose={close}
    >
      <EditMemory note={null} draft={written} tree={tree} />
    </Panel>
  ) : id !== null ? (
    <Panel
      key="panel"
      id={id}
      label="Memory"
      way={
        <>
          <MemoryWay id={id} tree={tree} />
          {check.isOn && <small className="nth">{check.said}</small>}
        </>
      }
      takesFocus
      onClose={check.isOn ? () => go({ page: "home" }) : close}
    >
      <MemoryPanel
        key={id}
        id={id}
        tree={tree}
        onMove={() => leaf?.kind === "leaf" && setMoving({ kind: "note", note: leaf.note })}
        check={
          check.isOn
            ? {
                next: () => check.past([id]),
                back: () => check.back([id]),
                more: leaf && others.length > 0 && (
                  <MemoryButtons className="all-of-these">
                    <button
                      className="link"
                      onClick={() => {
                        const all = [(leaf as { note: Note }).note, ...others]
                        const ids = all.map((note) => note.id)
                        void actions.approve(all, () => check.back(ids))
                        check.past(ids)
                      }}
                    >
                      All {others.length + 1} in {wayOf(leaf.up!.place)} are right
                    </button>
                  </MemoryButtons>
                ),
              }
            : null
        }
      />
    </Panel>
  ) : topic ? (
    <Panel
      key="panel"
      id={topic.id}
      label={topic.depth === 1 ? "Section" : "Topic"}
      way={topic.depth > 1 ? <Way place={topic.place.slice(0, -1)} /> : <p className="way">Section</p>}
      takesFocus={false}
      onClose={() => go({ page: "home" })}
    >
      <TopicPanel
        key={topic.id}
        topic={topic}
        onWrite={write}
        onMove={() => setMoving({ kind: "topic", topic })}
      />
    </Panel>
  ) : null

  return (
    <>
      <header className="bar">
        {!isEmpty && (
          <SearchField
            search={search}
            field={field}
            isOpen={isSearching}
            isList={isList}
            at={at}
            onAt={setAt}
            onOpen={setSearching}
            onPick={(id) => {
              setSearching(false)
              drop()
              go({ page: "note", id })
            }}
          />
        )}
        <div className="bar-tools" data-over>
          {canChange && check.count > 0 && !check.isOn && (
            <button
              className="button small to-check"
              onClick={() => {
                drop()
                check.start()
              }}
            >
              {check.count.toLocaleString("en")} to check
            </button>
          )}
          {!card && canChange && <IconButton icon="plus" label="Write a memory" onClick={write} />}
          {!card && !isEmpty && (
            <IconButton
              icon={isList ? "map" : "list"}
              label={isList ? "Show the map" : "Show as a list"}
              onClick={() => keep({ view: isList ? "map" : "list" })}
            />
          )}
          {!card && canChange && (
            <IconButton icon="settings" label="Settings" onClick={() => go({ page: "settings", at: null })} />
          )}
          {isGrowing && (
            <IconButton icon="grow" label="Use the whole window" onClick={() => askFor("fullscreen")} />
          )}
        </div>
      </header>
      <main className="main">
        {!isEmpty && <h1 className="unseen">Your memories</h1>}
        {isEmpty ? (
          <EmptyMap state={state.value} onPick={(node) => written && pick(node)} />
        ) : isList ? (
          <ListView tree={tree} look={look} isCovered={isFinding} onPick={pick} />
        ) : (
          <MapView tree={tree} look={look} onPick={pick} onLeave={() => pick(null)} onHelp={onHelp} />
        )}
      </main>
      {!isFinding && panel}
    </>
  )
}

const placeToWrite = (topic: Topic | null | undefined) =>
  !topic || topic.id === topicId([UNSORTED]) ? "" : wayOf(topic.place)

const wayBefore = (moving: Moving) => (moving.kind === "note" ? moving.note.place : moving.topic.place)

/** A topic is gone with the last memory in it. Then the map shows where it grew. */
function useNearest(tree: Tree, route: Route) {
  useEffect(() => {
    if (route.page !== "topic" || tree.byId.has(topicId(route.place))) return
    const above = route.place.slice(0, -1)
    go(above.length ? { page: "topic", place: above } : { page: "home" })
  }, [tree, route])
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

type Press = { key: string; isCommand: boolean; isWriting: boolean }

/** Keys count while `isOn`, and no dialog is open. `press` says whether the key meant something. */
function useKeys(isOn: boolean, press: (pressed: Press) => boolean) {
  const latest = useRef({ isOn, press })
  useLayoutEffect(() => {
    latest.current = { isOn, press }
  })
  useLayoutEffect(() => {
    const listen = (event: KeyboardEvent) => {
      const { isOn, press } = latest.current
      if (!isOn || event.altKey || document.querySelector("dialog[open]")) return
      const field = (event.target as Element).closest("input:not([type=radio], [type=checkbox]), textarea")
      const isCommand = event.metaKey || event.ctrlKey
      if (press({ key: event.key, isCommand, isWriting: field !== null })) event.preventDefault()
    }
    addEventListener("keydown", listen)
    return () => removeEventListener("keydown", listen)
  }, [])
}

/** One step out of a page that lies over the map. */
function leave(page: Route["page"], closeStage: () => void) {
  if (page === "way" || page === "join") goBack()
  else if (page === "add" || page === "recovery") closeStage()
  else if (page === "chats" || page === "forgotten") go({ page: "settings", at: "kept" })
  else if (page === "settings") go({ page: "home" })
  // Recovery words are long to type, so no key throws them away.
  else return false
  return true
}
