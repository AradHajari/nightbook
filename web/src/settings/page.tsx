import { useEffect, useRef, type ReactNode } from "react"
import { IconButton } from "../parts/parts"
import { go, type Part } from "../route"

type PageProps = {
  title: string
  lead?: ReactNode
  /** It was opened from the settings, and leads back there. */
  isInner?: boolean
  children: ReactNode
}

/** One page over the map. */
export function Page({ title, lead, isInner, children }: PageProps) {
  const heading = useRef<HTMLHeadingElement>(null)
  useEffect(() => heading.current?.focus({ preventScroll: true }), [])
  return (
    <main className="page">
      <div className="page-body">
        <header className="page-top">
          {isInner && (
            <IconButton
              icon="back"
              label="Back to the settings"
              onClick={() => go({ page: "settings", at: "kept" })}
            />
          )}
          <h1 ref={heading} tabIndex={-1}>
            {title}
          </h1>
          <IconButton
            icon="close"
            label={`Close ${title.toLowerCase()}`}
            onClick={() => go({ page: "home" })}
          />
        </header>
        {lead && <p className="page-lead quiet">{lead}</p>}
        {children}
      </div>
    </main>
  )
}

type SectionProps = { id?: Part; title: string; lead?: string; action?: ReactNode; children: ReactNode }

export function Section(props: SectionProps) {
  return (
    <section className="section" id={props.id}>
      <header>
        <h2 tabIndex={props.id && -1}>{props.title}</h2>
        {props.action}
      </header>
      {props.lead && <p className="quiet">{props.lead}</p>}
      {props.children}
    </section>
  )
}
