import { useId, useRef, useState, type KeyboardEvent, type ReactNode } from "react"

type Props<T> = {
  label: string
  text: string
  hint?: string
  autoFocus?: boolean
  options: T[]
  show: (option: T) => ReactNode
  onType: (text: string) => void
  onPick: (option: T) => void
  /** Backspace in the empty field. */
  onBack?: () => void
  children?: ReactNode
}

/** A field to write in, with what is there to choose from below it. */
export function Choice<T extends { id: string }>(props: Props<T>) {
  const { options, onPick, onType } = props
  const [isOpen, setOpen] = useState(false)
  const [at, setAt] = useState(0)
  const field = useRef<HTMLInputElement>(null)
  const id = useId()
  const isShown = isOpen && options.length > 0
  const now = Math.min(at, options.length - 1)

  const take = (option: T) => {
    setOpen(false)
    setAt(0)
    onPick(option)
  }
  const press = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      const by = event.key === "ArrowDown" ? 1 : -1
      if (isShown) setAt((now + by + options.length) % options.length)
      else setOpen(true)
    } else if (event.key === "Enter" && isShown && !event.metaKey && !event.ctrlKey) take(options[now])
    else if (event.key === "Escape" && isShown) setOpen(false)
    else if (event.key === "Backspace" && !props.text && props.onBack) props.onBack()
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  return (
    <div
      className="choice"
      onBlur={({ currentTarget, relatedTarget }) => {
        if (!currentTarget.contains(relatedTarget)) setOpen(false)
      }}
    >
      <label htmlFor={id}>{props.label}</label>
      <div className="choice-field">
        {props.children}
        <input
          ref={field}
          id={id}
          role="combobox"
          aria-expanded={isShown}
          aria-controls={`${id}list`}
          aria-autocomplete="list"
          aria-activedescendant={isShown ? `${id}${now}` : undefined}
          autoComplete="off"
          spellCheck={false}
          autoFocus={props.autoFocus}
          placeholder={props.hint}
          value={props.text}
          onChange={(event) => {
            onType(event.target.value)
            setAt(0)
            setOpen(true)
          }}
          onClick={() => setOpen(true)}
          onKeyDown={press}
        />
      </div>
      <ul className="choice-list" id={`${id}list`} role="listbox" aria-label={props.label} hidden={!isShown}>
        {options.map((option, i) => (
          <li
            key={option.id}
            id={`${id}${i}`}
            role="option"
            aria-selected={i === now}
            // The field keeps the focus.
            onPointerDown={(event) => event.preventDefault()}
            onPointerMove={() => i !== now && setAt(i)}
            onClick={() => take(option)}
          >
            {props.show(option)}
          </li>
        ))}
      </ul>
    </div>
  )
}
