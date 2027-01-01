import { useId, useLayoutEffect, useRef, useState, type KeyboardEvent, type ReactNode } from "react"
import { reveal } from "./scroll"

type Props<T> = {
  label: string
  text: string
  hint?: string
  autoFocus?: boolean
  /** To choose is all that there is to do here, so the list is always there. */
  stays?: boolean
  options: T[]
  show: (option: T) => ReactNode
  onType: (text: string) => void
  onPick: (option: T) => void
  /** Backspace in the empty field. */
  onBack?: () => void
  children?: ReactNode
}

/** Nothing is chosen before somebody writes or uses the arrow keys, so that Enter never takes what was not meant. */
const NONE = -1

const AIR = 4
const HIGHEST = 180

/**
 * Puts the list below its field, over everything else there, so that nothing moves. It opens upward where there is more
 * room, but never over the top line of the panel.
 */
function putBy(list: HTMLElement) {
  const field = list.previousElementSibling!.getBoundingClientRect()
  const top = list.closest(".panel")?.querySelector(".panel-top")?.getBoundingClientRect().bottom ?? 0
  const [above, below] = [field.top - top - 2 * AIR, innerHeight - field.bottom - 2 * AIR]
  const isUp = below < Math.min(HIGHEST, list.scrollHeight) && above > below
  Object.assign(list.style, {
    left: `${field.left}px`,
    width: `${field.width}px`,
    top: isUp ? "auto" : `${field.bottom + AIR}px`,
    bottom: isUp ? `${innerHeight - field.top + AIR}px` : "auto",
    maxHeight: `${Math.min(HIGHEST, isUp ? above : below)}px`,
  })
}

/** A field to write in, with what is there to choose from. */
export function Choice<T extends { id: string }>(props: Props<T>) {
  const { options, onPick, onType } = props
  const [isOpen, setOpen] = useState(false)
  const [at, setAt] = useState(NONE)
  const list = useRef<HTMLUListElement>(null)
  const id = useId()
  const isShown = (isOpen || props.stays === true) && options.length > 0
  const now = Math.min(at, options.length - 1)
  useLayoutEffect(() => {
    if (!isShown || props.stays) return
    const put = () => putBy(list.current!)
    put()
    addEventListener("resize", put)
    document.addEventListener("scroll", put, true)
    // The panel may still be on its way in.
    document.addEventListener("animationend", put)
    return () => {
      removeEventListener("resize", put)
      document.removeEventListener("scroll", put, true)
      document.removeEventListener("animationend", put)
    }
  }, [isShown, options.length, props.stays])

  const take = (option: T) => {
    setOpen(false)
    setAt(NONE)
    onPick(option)
  }
  const stand = (next: number) => {
    setAt(next)
    reveal(list.current!, list.current!.children[next])
  }
  const press = (event: KeyboardEvent) => {
    if (event.key === "ArrowDown" || event.key === "ArrowUp") {
      if (!isShown) setOpen(true)
      else if (event.key === "ArrowDown") stand((now + 1) % options.length)
      else stand(now > 0 ? now - 1 : options.length - 1)
    } else if (event.key === "Enter" && isShown && now > NONE && !event.metaKey && !event.ctrlKey)
      take(options[now])
    else if (event.key === "Escape" && isShown && !props.stays) setOpen(false)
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
      <div className="choice-box">
        <div className="choice-field">
          {props.children}
          <input
            id={id}
            role="combobox"
            aria-expanded={isShown}
            aria-controls={`${id}list`}
            aria-autocomplete="list"
            aria-activedescendant={isShown && now > NONE ? `${id}${now}` : undefined}
            autoComplete="off"
            spellCheck={false}
            autoFocus={props.autoFocus}
            placeholder={props.hint}
            value={props.text}
            onChange={(event) => {
              onType(event.target.value)
              setAt(event.target.value.trim() ? 0 : NONE)
              setOpen(true)
            }}
            onClick={() => setOpen(true)}
            onKeyDown={press}
          />
        </div>
        <ul
          ref={list}
          className="choice-list"
          data-stays={props.stays}
          id={`${id}list`}
          role="listbox"
          aria-label={props.label}
          hidden={!isShown}
        >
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
    </div>
  )
}
