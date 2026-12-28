import type { ReactNode } from "react"

type Block = { kind: "code" | "text" | "list"; lines: string[] }

/** Cuts a message into paragraphs, lists and code. Only what people and agents really write, not all of Markdown. */
export function blocks(text: string): Block[] {
  const result: Block[] = []
  let open: Block | null = null
  let inCode = false
  for (const line of text.split("\n")) {
    if (line.trimStart().startsWith("```")) {
      inCode = !inCode
      open = inCode ? { kind: "code", lines: [] } : null
      if (open) result.push(open)
      continue
    }
    const kind = inCode ? "code" : /^\s*([-*]|\d+\.)\s/.test(line) ? "list" : "text"
    if (!inCode && !line.trim()) {
      open = null
      continue
    }
    if (open?.kind !== kind) result.push((open = { kind, lines: [] }))
    open.lines.push(line)
  }
  return result
}

/** A note as it was written: code and what is strong stand out, and each point of a list has a line. */
export const Written = ({ text }: { text: string }) =>
  inline(text.replace(/^#+ /gm, "").replace(/^\s*[-*] /gm, "• "))

function inline(text: string): ReactNode[] {
  return text.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/).map((part, i) => {
    if (i % 2 === 0) return part
    return part.startsWith("`") ? (
      <code key={i}>{part.slice(1, -1)}</code>
    ) : (
      <strong key={i}>{part.slice(2, -2)}</strong>
    )
  })
}

export function Prose({ text }: { text: string }) {
  return (
    <div className="prose">
      {blocks(text).map(({ kind, lines }, i) => {
        if (kind === "code") {
          return (
            <pre key={i} tabIndex={0}>
              {lines.join("\n")}
            </pre>
          )
        }
        if (kind === "list") {
          return (
            <ul key={i}>
              {lines.map((line, n) => (
                <li key={n} dir="auto">
                  {inline(line.replace(/^\s*([-*]|\d+\.)\s/, ""))}
                </li>
              ))}
            </ul>
          )
        }
        return (
          <p key={i} dir="auto">
            {inline(lines.join("\n").replace(/^#+\s/, ""))}
          </p>
        )
      })}
    </div>
  )
}
