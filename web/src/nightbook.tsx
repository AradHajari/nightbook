import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react"
import { changed, holdChanges } from "./api/changes"
import { api, asProblem } from "./api/client"
import type { Mark, Memory, Message, Note, Session, State } from "./api/types"
import { useLive } from "./api/use-live"
import { useHost } from "./host/use-host"
import { takeKept, takeMap } from "./kept"
import { backFrom, without, withMarks } from "./marks"
import { count, titles } from "./words"

export type Toast = {
  key: number
  text: string
  help: string | null
  undo: (() => void) | null
  /** Something went wrong. */
  bad: boolean
}

/** Everything the parts of the window share: what is remembered, what things are called, and what can be done. */
function useEverything(isOffline: boolean) {
  const { embedded } = useHost()
  const state = useLive<State>("state", ["memory", "sharing", "models", "agents", "settings"], async () => {
    const now = await api.state()
    const take = embedded ? takeMap : takeKept
    take(now.settings.window)
    return now
  })
  const memory = useLive<Memory>("memory", ["memory"], api.memory)
  const [toast, setToast] = useState<Toast | null>(null)
  const key = useRef(0)
  const last = useRef<Promise<unknown>>(Promise.resolve())
  /** What was forgotten or erased here, by its id, and projects by name too. Lists that were read before leave it out. */
  const [gone, setGone] = useState<ReadonlySet<string>>(new Set())

  const say = useCallback((told: Partial<Toast> & { text: string }) => {
    setToast({ undo: null, help: null, bad: false, ...told, key: ++key.current })
  }, [])
  const tell = useCallback((text: string, undo: (() => void) | null = null) => say({ text, undo }), [say])
  const fail = useCallback(
    (cause: unknown) => {
      const { message, help } = asProblem(cause)
      say({ text: message, help, bad: true })
      changed("all")
    },
    [say],
  )

  const { change } = memory
  const known = useRef(memory.value)
  known.current = memory.value
  const actions = useMemo(() => {
    const idAndName = (id: string) => {
      const name = known.current?.projects.find((project) => project.id === id)?.name
      return name === undefined ? [id] : [id, name]
    }
    /** Shows it at once, before the program has done it. */
    const show = (marks: Mark[]) => {
      change((old) => withMarks(old, marks))
      setGone((old) => {
        const next = new Set(old)
        for (const { id, field, on } of marks) {
          if (field === "hidden") for (const it of idAndName(id)) on ? next.add(it) : next.delete(it)
        }
        return next
      })
    }

    /** Shows at once what is wanted. Whoever is faster than the program waits their turn, and no click is lost. */
    const mark = async (marks: Mark[], said: string | null, back = marks) => {
      show(marks)
      const before = last.current
      const asked = holdChanges(async () => {
        await before
        const { hid = [] } = (await api.mark(marks)) ?? {}
        show(hid.map((id) => ({ id, field: "hidden", on: true })))
        return hid
      })
      last.current = asked.catch(() => {})
      try {
        const hid = await asked
        changed("memory")
        const undo = () => {
          setToast(null)
          void mark(backFrom(back, hid), null)
        }
        if (said) tell(said, undo)
      } catch (cause) {
        show(backFrom(back, []))
        fail(cause)
      }
    }

    return {
      approve: (notes: Note[]) =>
        mark(
          notes.map(({ id }) => ({ id, field: "confirmed", on: true })),
          notes.length === 1 ? "Approved" : `${count(notes.length, "note")} approved`,
        ),

      /** Settles notes that disagree. The program forgets the others with it, and says which. */
      async keep(note: Note) {
        change((old) => ({
          ...old,
          notes: old.notes
            .filter((other) => !note.conflictsWith.includes(other.id))
            .map((other) => (other.id === note.id ? { ...other, conflictsWith: [] } : other)),
        }))
        const chosen: Mark = { id: note.id, field: "confirmed", on: true }
        // One that was approved before stays so when the choice is taken back.
        await mark([chosen], "Kept this one", note.confirmed ? [] : [chosen])
      },

      forget: (id: string) => mark([{ id, field: "hidden", on: true }], "Forgotten"),
      bringBack: (id: string) => mark([{ id, field: "hidden", on: false }], "Brought back"),
      /** Undoes an edit: without the new note the old one counts again. */
      takeBack: (id: string) => mark([{ id, field: "hidden", on: true }], null),

      async erase(id: string, notes: boolean, state: string) {
        const names = idAndName(id)
        await api.erase(id, notes, state)
        change((old) => without(old, id))
        setGone((old) => new Set([...old, ...names]))
        changed("memory")
        tell("Erased for good")
      },
    }
  }, [change, fail, say, tell])

  const names = useMemo(() => {
    const agents = new Map(state.value?.agents.map((agent) => [agent.id, agent.name]))
    const { computer, sharing } = state.value ?? {}
    const here = [...(computer ? [computer] : []), ...(sharing?.computers ?? [])]
    const computers = new Map([...(sharing?.removed ?? []), ...here].map(({ id, name }) => [id, name]))
    const title = titles(memory.value?.projects ?? [])
    // Brought in from a file with `nightbook import`.
    agents.set("import", "Imported")
    const agent = (id: string) => agents.get(id) ?? id
    return {
      agent,
      speaker: ({ who }: { who: Message["who"] }, session: Session) =>
        ({ person: "You", agent: agent(session.agent), program: "A program" })[who],
      /** Where something was written, if there ever was more than one computer and this one has a name. */
      on: (id: string) => (computers.size > 1 && computers.has(id) ? ` on ${computers.get(id)}` : ""),
      project: (name: string | null) => (name === null ? "Everywhere" : title(name)),
      /** Whether what is done here is done on others too. After sharing stopped it is not. */
      manyComputers: Boolean(sharing?.on) && new Set(here.map(({ id }) => id)).size > 1,
    }
  }, [state.value, memory.value])

  return { state, memory, gone, names, actions, isOffline, toast, setToast, tell, fail }
}

type Everything = ReturnType<typeof useEverything>
const Context = createContext<Everything | null>(null)

/** `isOffline`: the program does not answer. */
export function NightbookProvider({ isOffline, children }: { isOffline: boolean; children: ReactNode }) {
  return <Context value={useEverything(isOffline)}>{children}</Context>
}

export function useNightbook() {
  return useContext(Context)!
}
