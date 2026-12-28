import { CopyButton, Command, OPEN } from "../parts/parts"

/** Stands where the buttons would be when the memory can only be read here. The window cannot be opened from here. */
export function Elsewhere({ children = "To change this, run" }: { children?: string }) {
  return (
    <p className="elsewhere">
      <span>
        {children} <Command>{OPEN}</Command>
      </span>
      <CopyButton className="link" text={OPEN} label="Copy" />
    </p>
  )
}
