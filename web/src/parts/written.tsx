/** What was written, with `code` and **strong** words, and each point of a list on a line of its own. */
export function Written({ text }: { text: string }) {
  const plain = text.replace(/^#+ /gm, "").replace(/^\s*[-*] /gm, "• ")
  return plain.split(/(`[^`\n]+`|\*\*[^*\n]+\*\*)/).map((part, i) => {
    if (i % 2 === 0) return part
    return part.startsWith("`") ? (
      <code key={i}>{part.slice(1, -1)}</code>
    ) : (
      <strong key={i}>{part.slice(2, -2)}</strong>
    )
  })
}
