import { useEffect, useMemo, useState, type FormEvent } from "react"
import { api, asProblem, type Problem } from "../api/client"
import type { Bucket, Offer, RouteKind, SharingPage, Way } from "../api/types"
import { useLive } from "../api/use-live"
import { Icon } from "../parts/icon"
import { Failed, Field, Loading, Said, useFilled } from "../parts/parts"
import { Unread } from "./leaving"

type Row = {
  id: RouteKind | "repository"
  icon: RouteKind
  label: string
  small: string
  ready: boolean
  /** What has to be known first. Without it one click is enough. */
  asks?: "folder" | "address" | "bucket"
  choices: Offer["choices"]
}

/** GitHub is one click. Any other place for a git repository needs its address, and no sign-in here. */
const REPOSITORY: Row = {
  id: "repository",
  icon: "git",
  label: "Another git repository",
  small: "Any private one, by its address",
  ready: true,
  asks: "address",
  choices: [],
}
const ASKS: Partial<Record<RouteKind, Row["asks"]>> = { folder: "folder", s3: "bucket" }
const ORDER: Row["id"][] = ["git", "tailscale", "folder"]
/** These are always ready, but nobody should have to begin with them. */
const LAST: Row["id"][] = ["repository", "s3"]
/** What to write where a folder is asked for, on every system. */
export const WHOLE_PATH = "Its whole path, such as ~/Shared"

function toRows(offers: Offer[]): Row[] {
  const rows = offers.map(({ kind, label, ready, detail, help, choices }): Row => {
    // The address of another repository has a row of its own, so one thing to do is left.
    const todo = help
      ? `${detail.replace(/\.$/, "")}. ${help.replace(/, or give the address of .*/, ".")}`
      : detail
    return { id: kind, icon: kind, label, small: ready ? detail : todo, ready, asks: ASKS[kind], choices }
  })
  // Without git no address helps, and the row of GitHub says so.
  const hasGit = !offers.some(({ detail }) => detail === "Git is not installed.")
  return hasGit ? [...rows, REPOSITORY] : rows
}

type Props = {
  onUse: (way: Way) => Promise<void>
  /** What is said while it works. */
  doing?: string
  /** Ways that are of no use here. */
  without?: RouteKind
}

/** The ways computers can reach each other. Ready ones first, each with what was found or the one thing to do. */
export function Ways({ onUse, doing = "Checking that it works", without }: Props) {
  const { value: page, problem, again } = useLive<SharingPage>("offers", [], api.sharing)
  const [open, setOpen] = useState<string | null>(null)
  const [busy, setBusy] = useState<string | null>(null)
  const [failed, setFailed] = useState<{ row: Row; more: Omit<Way, "kind">; problem: Problem } | null>(null)

  // Signing in happens somewhere else, so this looks again when the person comes back.
  const unready = page?.offers.some((offer) => !offer.ready) ?? false
  useEffect(() => {
    if (!unready) return
    addEventListener("focus", again)
    return () => removeEventListener("focus", again)
  }, [unready, again])

  // The order stays when something becomes ready, so nothing moves under the pointer.
  const known = page !== null
  const order = useMemo(() => {
    const ready = new Set(toRows(page?.offers ?? []).flatMap((row) => (row.ready ? row.id : [])))
    return [...[...ORDER].sort((a, b) => Number(ready.has(b)) - Number(ready.has(a))), ...LAST]
  }, [known])

  if (!page) return problem ? <Failed problem={problem} again={again} /> : <Loading>Looking around</Loading>

  const use = async (row: Row, more: Omit<Way, "kind"> = {}) => {
    setBusy(row.id)
    setFailed(null)
    try {
      await onUse({ kind: row.icon, ...more })
    } catch (cause) {
      setFailed({ row, more, problem: asProblem(cause) })
    } finally {
      setBusy(null)
    }
  }
  const pick = (row: Row) => {
    setFailed(null)
    if (!row.asks) void use(row)
    setOpen(row.asks && open !== row.id ? row.id : null)
  }

  const rows = toRows(page.offers)
    .filter((row) => row.id !== without)
    .sort((a, b) => order.indexOf(a.id) - order.indexOf(b.id))
  return (
    <ul className="ways">
      {rows.map((row) => {
        const small = busy === row.id ? doing : row.small
        return (
          <li key={row.id} className="way" data-ready={row.ready || undefined}>
            {row.ready ? (
              <button
                className="way-pick"
                aria-expanded={row.asks && open === row.id}
                disabled={busy !== null}
                onClick={() => pick(row)}
              >
                <WayText row={row} small={small} />
                <Icon name="open" />
              </button>
            ) : (
              <div className="way-pick">
                <WayText row={row} small={small} />
              </div>
            )}
            {row.asks && open === row.id && (
              <More row={row} busy={busy !== null} onUse={(more) => use(row, more)} />
            )}
            {failed?.row.id === row.id && (
              <Unread
                problem={failed.problem}
                busy={busy !== null}
                go={(anyway) => use(failed.row, { ...failed.more, anyway })}
              />
            )}
          </li>
        )
      })}
    </ul>
  )
}

function WayText({ row, small }: { row: Row; small: string }) {
  return (
    <>
      <Icon name={row.icon} size={22} />
      <span className="line-text">
        {row.label}
        <small>
          <Said>{small}</Said>
        </small>
      </span>
    </>
  )
}

type MoreProps = { row: Row; busy: boolean; onUse: (more: Omit<Way, "kind">) => void }

function More({ row, busy, onUse }: MoreProps) {
  if (row.asks === "bucket") return <BucketForm busy={busy} onUse={(s3) => onUse({ s3 })} />
  if (row.asks === "folder") return <Folders row={row} busy={busy} onUse={onUse} />
  return (
    <AskOne
      label="Address"
      hint="https://git.example.com/me/memory"
      busy={busy}
      onAnswer={(value) => onUse({ value })}
    />
  )
}

function Folders({ row, busy, onUse }: MoreProps) {
  const [another, setAnother] = useState(!row.choices.length)
  return (
    <>
      {row.choices.length > 0 && (
        <ul className="way-more choices">
          {row.choices.map(({ label, value }) => (
            <li key={value}>
              <button className="button small" disabled={busy} onClick={() => onUse({ value })}>
                {label}
              </button>
            </li>
          ))}
          {!another && (
            <li>
              <button className="button small" disabled={busy} onClick={() => setAnother(true)}>
                Another folder
              </button>
            </li>
          )}
        </ul>
      )}
      {another && (
        <AskOne label="Folder" hint={WHOLE_PATH} busy={busy} onAnswer={(value) => onUse({ value })} />
      )}
    </>
  )
}

type AskProps = { label: string; hint: string; busy: boolean; onAnswer: (value: string) => void }

function AskOne({ label, hint, busy, onAnswer }: AskProps) {
  const [value, setValue] = useState("")
  const send = (event: FormEvent) => {
    event.preventDefault()
    onAnswer(value.trim())
  }
  return (
    <form className="way-more ask-one" onSubmit={send}>
      <input
        aria-label={label}
        placeholder={hint}
        value={value}
        autoFocus
        autoComplete="off"
        spellCheck={false}
        onChange={(event) => setValue(event.target.value)}
      />
      <button className="button strong" disabled={busy || !value.trim()}>
        Use it
      </button>
    </form>
  )
}

function BucketForm({ busy, onUse }: { busy: boolean; onUse: (bucket: Bucket) => void }) {
  const { isFilled, asForm } = useFilled()
  const send = (event: FormEvent<HTMLFormElement>) => {
    event.preventDefault()
    const form = new FormData(event.currentTarget)
    const read = (name: keyof Bucket) => String(form.get(name)).trim()
    onUse({
      endpoint: read("endpoint"),
      region: read("region") || "auto",
      bucket: read("bucket"),
      key: read("key"),
      secret: read("secret"),
    })
  }
  return (
    <form className="way-more fields" {...asForm} onSubmit={send}>
      <p className="quiet">You find all of these where you make a key for your storage.</p>
      <Field name="endpoint" label="Address" hint="https://…, often called “endpoint”" autoFocus />
      <Field name="region" label="Region" hint="Leave it out if you were given none" optional />
      <Field name="bucket" label="Bucket" />
      <Field name="key" label="Key" />
      <Field name="secret" label="Secret" secret />
      <button className="button strong" disabled={busy || !isFilled}>
        Use it
      </button>
    </form>
  )
}
