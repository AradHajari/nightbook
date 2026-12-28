import { Fragment, useLayoutEffect, useRef, useState, type ReactNode } from "react"
import type { Problem } from "../api/client"
import type { Trouble } from "../api/types"
import { Icon, type IconName } from "./icon"

export function IconButton(props: { icon: IconName; label: string; onClick: () => void; size?: number }) {
  return (
    <button className="icon-button" aria-label={props.label} title={props.label} onClick={props.onClick}>
      <Icon name={props.icon} size={props.size} />
    </button>
  )
}

export function Switch(props: {
  label: string
  on: boolean
  disabled?: boolean
  onChange: (on: boolean) => void
}) {
  return (
    <button
      className="switch"
      role="switch"
      aria-checked={props.on}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.on)}
    />
  )
}

type FailedProps = {
  problem: Problem | Trouble
  again?: () => void
  /** Does it all the same, where something cannot be read that is missing here then. */
  anyway?: () => void
  children?: ReactNode
}

/** What went wrong, where it went wrong, and what to do. */
export function Failed({ problem, again, anyway, children }: FailedProps) {
  return (
    <div className="failed" role="alert">
      <p>
        <Said>{"text" in problem ? problem.text : problem.message}</Said>
      </p>
      {problem.help && (
        <p className="quiet">
          <Said>{problem.help}</Said>
        </p>
      )}
      {children}
      {again && (
        <button className="button small" onClick={again}>
          Try again
        </button>
      )}
      {anyway && (
        <button className="button small" onClick={anyway}>
          Go on anyway
        </button>
      )}
    </div>
  )
}

/** One word while something is on its way. It only shows when that takes a moment. */
export function Loading({ children = "Loading" }: { children?: string }) {
  return (
    <p className="loading quiet" role="status">
      {children}
    </p>
  )
}

export function Empty({ title, children }: { title: string; children?: ReactNode }) {
  return (
    <div className="empty">
      <h2>{title}</h2>
      {children && <p>{children}</p>}
    </div>
  )
}

export function Progress({ label, done, total }: { label: string; done: number; total: number }) {
  const part = total ? Math.min(1, done / total) : 0
  return (
    <div
      className="progress"
      role="progressbar"
      aria-label={label}
      aria-valuenow={Math.round(part * 100)}
      style={{ "--part": part } as React.CSSProperties}
    />
  )
}

/**
 * The browser's own dialog keeps the focus inside, closes on Escape and gives the focus back. It begins at the button
 * marked with `data-safe`, so that Enter never does harm.
 */
export function Dialog(props: { title: string; wide?: boolean; onClose: () => void; children: ReactNode }) {
  const dialog = useRef<HTMLDialogElement>(null)
  // Closed before it is taken away, or the focus would not go back to where it was.
  useLayoutEffect(() => {
    const element = dialog.current!
    element.showModal()
    element.querySelector<HTMLElement>("[data-safe]")?.focus({ preventScroll: true })
    return () => element.close()
  }, [])
  return (
    <dialog
      ref={dialog}
      className={props.wide ? "dialog wide" : "dialog"}
      aria-label={props.title}
      onCancel={(event) => {
        event.preventDefault()
        props.onClose()
      }}
      onClick={(event) => event.target === dialog.current && props.onClose()}
    >
      <div className="dialog-body">
        <h2>{props.title}</h2>
        {props.children}
      </div>
    </dialog>
  )
}

/** The same signs as on the map. */
export function NoteMark({ needs, twin }: { needs: boolean; twin?: boolean }) {
  return (
    <svg
      className={needs ? "mark needs" : "mark"}
      width="16"
      height="16"
      viewBox="0 0 16 16"
      aria-hidden="true"
    >
      <circle className="mark-dot" cx="8" cy="8" r="2.5" />
      {needs && (
        <circle className="mark-ring" cx="8" cy="8" r="6" strokeDasharray={twin ? undefined : "2.5 2.21"} />
      )}
    </svg>
  )
}

/** A project and a conversation in a list of results, where notes have the sign above. */
export function KindMark({ kind }: { kind: "project" | "conversation" }) {
  return (
    <svg className="mark" width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
      {kind === "project" ? (
        <circle className="mark-dot" cx="8" cy="8" r="5" />
      ) : (
        <path className="mark-talk" d="M2 3.5h12v7.75H8.25L5 13.75v-2.5H2z" />
      )}
    </svg>
  )
}

/** What agents write for bold text and code is only noise in one line. */
const bare = (text: string) => text.replace(/\*\*|`/g, "")

/** Text with the matched parts marked. */
export function Marked({ text, marks }: { text: string; marks: [number, number][] }) {
  const parts: ReactNode[] = []
  let at = 0
  for (const [from, to] of marks) {
    if (from < at) continue
    parts.push(bare(text.slice(at, from)), <mark key={from}>{bare(text.slice(from, to))}</mark>)
    at = to
  }
  return (
    <>
      {parts}
      {bare(text.slice(at))}
    </>
  )
}

/** A line to write in, with its name beside it. */
export function Field(props: {
  name: string
  label: string
  hint?: string
  optional?: boolean
  secret?: boolean
  autoFocus?: boolean
}) {
  return (
    <label>
      {props.label}
      <input
        name={props.name}
        type={props.secret ? "password" : "text"}
        placeholder={props.hint}
        required={!props.optional}
        autoFocus={props.autoFocus}
        autoComplete="off"
        spellCheck={false}
      />
    </label>
  )
}

/** Whether everything that a form asks for is there. */
export function useFilled() {
  const form = useRef<HTMLFormElement>(null)
  const [isFilled, setFilled] = useState(false)
  const look = () => {
    const fields = [...(form.current?.querySelectorAll<HTMLInputElement>(":required") ?? [])]
    setFilled(fields.every((field) => field.value.trim() !== "") && (form.current?.checkValidity() ?? false))
  }
  // What is asked for can change.
  useLayoutEffect(look)
  return { isFilled, asForm: { ref: form, onInput: look } }
}

/** Every way into the window begins with this command. */
export const OPEN = "nightbook open"

/** What the program says. Commands in it are between backticks, and a long path goes on below after a slash. */
export function Said({ children }: { children: string }) {
  return children.split("`").map((part, i) =>
    i % 2 ? (
      <Command key={i}>{part}</Command>
    ) : (
      part.split(/(?<=\/)/).map((piece, n) => (
        <Fragment key={`${i} ${n}`}>
          {n > 0 && <wbr />}
          {piece}
        </Fragment>
      ))
    ),
  )
}

/** A command to run, ready to copy. */
export function Command({ children }: { children: string }) {
  return <code className="command">{children}</code>
}

/** Inside another app a window may be forbidden to copy, but not to answer when it is asked what is copied. */
function copyWhenAsked(text: string) {
  const answer = (event: ClipboardEvent) => {
    event.clipboardData?.setData("text/plain", text)
    event.preventDefault()
  }
  document.addEventListener("copy", answer, { once: true })
  // Safari copies only when something is selected.
  getSelection()?.selectAllChildren(document.body)
  const isCopied = document.execCommand("copy")
  getSelection()?.removeAllRanges()
  document.removeEventListener("copy", answer)
  return isCopied
}

type CopyProps = { text: string; label: string; className?: string }

export function CopyButton({ text, label, className = "button" }: CopyProps) {
  const [copied, setCopied] = useState(false)
  const copy = () =>
    navigator.clipboard.writeText(text).then(
      () => setCopied(true),
      () => setCopied(copyWhenAsked(text)),
    )
  return (
    <button
      className={`${className} copy`}
      data-copied={copied || undefined}
      onClick={copy}
      onBlur={() => setCopied(false)}
    >
      <span className="copy-ask">
        <Icon name="copy" size={18} />
        {label}
      </span>
      <span className="copy-done" role="status">
        {copied && (
          <>
            <Icon name="check" size={18} />
            Copied
          </>
        )}
      </span>
    </button>
  )
}
