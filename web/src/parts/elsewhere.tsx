import { Command, CopyButton, OPEN } from "./parts"

/** Stands where the buttons would be when the memory can only be read here. The window cannot be opened from here. */
export function Elsewhere() {
  return (
    <p className="elsewhere">
      <span>
        To change this, run <Command>{OPEN}</Command>
      </span>
      <CopyButton className="link" text={OPEN} label="Copy" />
    </p>
  )
}
