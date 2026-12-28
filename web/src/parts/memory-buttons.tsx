import type { ReactNode } from "react"
import { useNightbook } from "../nightbook"

/** Buttons that change the memory. They rest while the program does not answer. */
export function MemoryButtons({
  className = "actions",
  children,
}: {
  className?: string
  children: ReactNode
}) {
  const { isOffline } = useNightbook()
  return (
    <div className={className} inert={isOffline}>
      {children}
    </div>
  )
}
