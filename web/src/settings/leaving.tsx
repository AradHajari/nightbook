import { useState } from "react"
import { api, type Problem } from "../api/client"
import type { Computer, Sharing, SharingRoute } from "../api/types"
import { useVixiMemory } from "../vixi-memory"
import { Dialog, Failed, Loading, Said } from "../parts/parts"
import { join } from "../words"
import { useAct } from "./use-act"

type RemoveProps = { computer: Computer; sharing: Sharing; onClose: () => void }

/** Removes a computer. One that is still there is read once more, and a lost one has to be signed out elsewhere. */
export function RemoveComputer({ computer, sharing, onClose }: RemoveProps) {
  const { act, problem, busy } = useAct()
  const [reads, setReads] = useState(false)
  const [signOut, setSignOut] = useState<string[]>([])
  const { id, name } = computer
  // Tailscale keeps no files, so only a computer that is on can answer.
  const needsAnswer = sharing.routes.every(({ kind }) => kind === "tailscale")
  const hasOthers = sharing.computers.length > 2

  const remove = async (have: boolean) => {
    setReads(have)
    let places: string[] = []
    const done = await act(async () => (places = (await api.removeComputer(id, have)).signOut ?? []))
    if (!done) return
    if (places.length) setSignOut(places)
    else onClose()
  }

  if (signOut.length) {
    return (
      <Dialog key="done" title={`${name} is removed`} onClose={onClose}>
        <p>It can still open the places where your computers share. Take its access away there:</p>
        <Places all={signOut} />
        <div className="actions">
          <button className="button strong" onClick={onClose} data-safe>
            Done
          </button>
        </div>
      </Dialog>
    )
  }
  return (
    <Dialog title={`Remove ${name}?`} onClose={onClose}>
      <p>It keeps what it already has and gets nothing new. Do you still have it?</p>
      {needsAnswer && (
        <p className="quiet">
          If you do, turn it on first.{hasOthers && " If not, turn on another of your computers."}
        </p>
      )}
      {problem && <Failed problem={problem} />}
      {busy && <Loading>{reads ? `Reading what ${name} wrote last` : `Removing ${name}`}</Loading>}
      <div className="actions">
        <button className="button danger" disabled={busy} onClick={() => remove(true)}>
          Yes, remove it
        </button>
        <button className="button danger" disabled={busy} onClick={() => remove(false)}>
          No, it is gone
        </button>
        <button className="button" onClick={onClose} data-safe>
          Cancel
        </button>
      </div>
    </Dialog>
  )
}

type StopProps = { route: SharingRoute; isLast: boolean; onClose: () => void }

/** Stops using a way. The other computers may still need what is there, so it stays. */
export function StopRoute({ route, isLast, onClose }: StopProps) {
  const { act, problem, busy } = useAct()
  const { state } = useVixiMemory()
  const [stays, setStays] = useState<string | null>(null)
  const { id, label, only } = route
  const others = (state.value?.sharing.computers.length ?? 1) - 1
  const after =
    only.length < others
      ? "After this they hear from each other only if another one of your computers shares with both."
      : others > 1
        ? "After this nothing new comes from them to this computer, or goes to them from here."
        : "After this they hear nothing new from each other."

  const stop = async (anyway: boolean) => {
    let place: string | null = null
    if (!(await act(async () => (place = (await api.removeRoute(id, anyway)).stays ?? null)))) return
    if (place) setStays(place)
    else onClose()
  }

  if (stays !== null) {
    return (
      <Dialog key="done" title={`This computer stopped using ${label}`} onClose={onClose}>
        <p>
          What is there stays, encrypted. When none of your computers uses it any more, delete it yourself:
        </p>
        <Places all={[stays]} />
        <div className="actions">
          <button className="button strong" onClick={onClose} data-safe>
            Done
          </button>
        </div>
      </Dialog>
    )
  }
  return (
    <Dialog title={`Stop using ${label}?`} onClose={onClose}>
      <p>
        {isLast
          ? "It is the only way, so this computer shares nothing until you add another one."
          : only.length
            ? `This computer and ${join(only)} have no other way in common. ${after}`
            : "Your other ways go on. Nothing is deleted."}
      </p>
      {problem && <Unread problem={problem} busy={busy} go={stop} />}
      <div className="actions">
        <button className="button danger" disabled={busy} onClick={() => stop(false)}>
          Stop
        </button>
        <button className="button" onClick={onClose} data-safe>
          Cancel
        </button>
      </div>
    </Dialog>
  )
}

type UnreadProps = { problem: Problem; busy: boolean; go: (anyway: boolean) => unknown }

/** What went wrong. If something cannot be read before this computer leaves it, the person says whether to go without it. */
export function Unread({ problem, busy, go }: UnreadProps) {
  if (problem.needs !== "anyway" || busy) return <Failed problem={problem} />
  return <Failed problem={problem} again={() => go(false)} anyway={() => go(true)} />
}

/** Said when this computer has come to another memory, or began a new one. */
export function LeftThere({ places }: { places: string[] }) {
  if (!places.length) return null
  return (
    <div className="left-there">
      <p className="quiet">
        What this computer shared before is still there, encrypted. Delete it only when none of your computers
        shares there any more:
      </p>
      <Places all={places} />
    </div>
  )
}

function Places({ all }: { all: string[] }) {
  return (
    <ul className="places">
      {all.map((place) => (
        <li key={place}>
          <Said>{place}</Said>
        </li>
      ))}
    </ul>
  )
}
