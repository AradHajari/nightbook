import { createContext, useCallback, useContext, useMemo, useRef, useState, type ReactNode } from "react"
import { changed, holdChanges } from "./api/changes"
import { api, asProblem } from "./api/client"
import type { Mark, Moved, Note, NoteChange, State } from "./api/types"
import { useLive } from "./api/use-live"
import { useHost } from "./host/use-host"
import { takeKept } from "./kept"
import { topicId, treeOf } from "./map/tree"
import { backFrom, withMarks } from "./marks"
import { count, wayOf } from "./words"

export type Toast = {
  key: number
  text: string
  help: string | null
  undo: (() => void) | null
  /** Something went wrong. */
  bad: boolean
}

const memories = (n: number) => count(n, "memory", "memories")

/** Everything the parts of the window share: what is saved, what things are called, and what can be done. */
function useEverything(isOffline: boolean) {
  const { embedded } = useHost()
  const state = useLive<State>("state", ["memory", "sharing", "models", "agents", "settings"], async () => {
    const now = await api.state()
    if (!embedded) takeKept(now.settings.window)
    return now
  })
  const notes = useLive<Note[]>("map", ["memory"], async () => (await api.map()).notes)
  const tree = useMemo(() => notes.value && treeOf(notes.value), [notes.value])
  const [toast, setToast] = useState<Toast | null>(null)
  const key = useRef(0)
  const last = useRef<Promise<unknown>>(Promise.resolve())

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

  const { change } = notes
  const actions = useMemo(() => {
    const show = (marks: Mark[]) => change((old) => withMarks(old, marks))

    /** One after the other, so that no click is lost when a person is faster than the program. */
    const inTurn = async <T,>(work: () => Promise<T>) => {
      const before = last.current
      const asked = holdChanges(async () => {
        await before
        return work()
      })
      last.current = asked.catch(() => {})
      const answer = await asked
      changed("memory")
      return answer
    }

    /** Shows at once what is wanted, before the program has done it. */
    const mark = async (marks: Mark[], said: string | null, back = marks, undone?: () => void) => {
      show(marks)
      try {
        const { hid = [] } = (await inTurn(() => api.mark(marks))) ?? {}
        show(hid.map((id) => ({ id, field: "hidden", on: true })))
        const undo = () => {
          setToast(null)
          void mark(backFrom(back, hid), null)
          undone?.()
        }
        if (said) tell(said, undo)
      } catch (cause) {
        show(backFrom(back, []))
        fail(cause)
      }
    }

    /** Answers whether all of them are where they were. */
    const putBack = (before: Moved["before"]) => async () => {
      setToast(null)
      try {
        const { left } = await inTurn(() => api.putBack(before))
        if (left) tell(`${memories(left)} changed since then, and stayed`)
        return !left
      } catch (cause) {
        fail(cause)
        return false
      }
    }

    return {
      /** `undone`, here and below: what to do when the person takes it back. */
      approve: (some: Note[], undone?: () => void) =>
        mark(
          some.map(({ id }) => ({ id, field: "confirmed", on: true })),
          some.length === 1 ? "Marked as right" : `${memories(some.length)} marked as right`,
          undefined,
          undone,
        ),

      /** Settles memories that disagree. The program forgets the others with it, and says which. */
      async keep(note: Note, undone?: () => void) {
        change((old) =>
          old
            .filter((other) => !note.conflictsWith.includes(other.id))
            .map((other) => (other.id === note.id ? { ...other, conflictsWith: [] } : other)),
        )
        const chosen: Mark = { id: note.id, field: "confirmed", on: true }
        // One that was approved before stays so when the choice is taken back.
        await mark([chosen], "Kept this one", note.confirmed ? [] : [chosen], undone)
      },

      forget: (id: string, undone?: () => void) =>
        mark([{ id, field: "hidden", on: true }], "Forgotten", undefined, undone),

      /** None of these is right. What they had replaced goes too, or it would count again. */
      forgetAll(some: Note[], undone?: () => void) {
        const ids = new Set(some.flatMap(({ id, replaces }) => [id, ...replaces.map((old) => old.id)]))
        const marks = [...ids].map((id): Mark => ({ id, field: "hidden", on: true }))
        return mark(marks, `${memories(some.length)} forgotten`, undefined, undone)
      },
      bringBack: (id: string) => mark([{ id, field: "hidden", on: false }], "Brought back"),

      /** What the person writes. Answers with the memory, or throws. */
      async add(text: string, place: string[]) {
        const saved = await inTurn(() => api.add(text, place))
        change((old) => [...old.filter(({ id }) => id !== saved.id), saved])
        return saved
      },

      /** Answers with the memory as it is now, or throws. */
      async edit(note: Note, next: NoteChange) {
        const saved = await inTurn(() => api.change(note.id, next))
        change((old) => [...old.filter(({ id }) => id !== note.id && id !== saved.id), saved])
        return saved
      },

      /** Takes an edit back: the old words count again, or the old title, place and topics. */
      async takeBack(note: Note, saved: Note) {
        setToast(null)
        if (saved.id !== note.id) return mark([{ id: saved.id, field: "hidden", on: true }], null)
        const { title, place, about } = note
        change((old) => old.map((one) => (one.id === note.id ? note : one)))
        const back = async () => {
          await api.change(note.id, { title, place, about })
          // The edit approved it.
          if (!note.confirmed) await api.mark([{ id: note.id, field: "confirmed", on: false }])
        }
        await inTurn(back).catch(fail)
      },

      /** Gives a topic with all in it another name or place. */
      async move(from: string[], to: string[], said: string) {
        const { moved, before } = await inTurn(() => api.move(from, to))
        const isIn = ({ place }: Note) => `${topicId(place)}/`.startsWith(`${topicId(from)}/`)
        change((old) =>
          old.map((note) =>
            isIn(note) ? { ...note, place: [...to, ...note.place.slice(from.length)] } : note,
          ),
        )
        tell(`${said}, with ${memories(moved)}`, putBack(before))
      },

      async moveNote(note: Note, place: string[]) {
        change((old) => old.map((one) => (one.id === note.id ? { ...one, place, placed: true } : one)))
        try {
          const { id, changed } = await inTurn(() => api.change(note.id, { place }))
          const back = putBack([{ id, place: note.placed ? note.place : [], changed }])
          tell(`Moved to ${wayOf(place)}`, async () => {
            // The move approved it.
            if ((await back()) && !note.confirmed) await mark([{ id, field: "confirmed", on: false }], null)
          })
        } catch (cause) {
          fail(cause)
        }
      },

      async erase(id: string, withNotes: boolean, state: string) {
        await api.erase(id, withNotes, state)
        change((old) => old.filter((note) => note.id !== id))
        changed("memory")
        tell("Erased for good")
      },
    }
  }, [change, fail, tell])

  const names = useMemo(() => {
    const agents = new Map(state.value?.agents.map((agent) => [agent.id, agent.name]))
    const { computer, sharing } = state.value ?? {}
    const here = [...(computer ? [computer] : []), ...(sharing?.computers ?? [])]
    const computers = new Map([...(sharing?.removed ?? []), ...here].map(({ id, name }) => [id, name]))
    // Brought in from a file with `nightbook import`.
    agents.set("import", "Imported")
    return {
      agent: (id: string) => agents.get(id) ?? id,
      /** Where something was written, if there ever was more than one computer and this one has a name. */
      on: (id: string) => (computers.size > 1 && computers.has(id) ? ` on ${computers.get(id)}` : ""),
      /** Whether what is done here is done on others too. After sharing stopped it is not. */
      manyComputers: Boolean(sharing?.on) && new Set(here.map(({ id }) => id)).size > 1,
    }
  }, [state.value])

  return { state, notes, tree, names, actions, isOffline, toast, setToast, tell, fail }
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
