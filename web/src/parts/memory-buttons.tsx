import type { ReactNode } from "react"
import { useVixiMemory } from "../vixi-memory"

/** Buttons that change the memory. They rest while the program does not answer. */
export function MemoryButtons({
  className = "actions",
  children,
}: {
  className?: string
  children: ReactNode
}) {
  const { isOffline } = useVixiMemory()
  return (
    <div className={className} inert={isOffline}>
      {children}
    </div>
  )
}
