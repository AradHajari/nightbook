import { useLayoutEffect, useRef } from "react"

type Press = { key: string; isCommand: boolean; isWriting: boolean }

/** Presses the button in `place` that this key stands for. Answers whether there is one. */
export function pressButton(place: string, key: string) {
  const button = document.querySelector<HTMLButtonElement>(
    `${place} [data-key="${CSS.escape(key.toLowerCase())}"]`,
  )
  if (!button || button.disabled || button.closest("[inert]")) return false
  button.click()
  return true
}

/** Keys count while `isOn`, and no dialog is open. `press` says whether the key meant something. */
export function useKeys(isOn: boolean, press: (pressed: Press) => boolean) {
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
