import { useEffect, useLayoutEffect, useMemo, useRef, useState, type KeyboardEvent } from "react"
import { inkOf } from "../map/colours"
import type { Look } from "../map/look"
import { byStrength, isIn, pathTo, type Node, type Topic, type Tree } from "../map/tree"
import { needsYou } from "../needs-you"
import { reveal } from "../parts/scroll"

type Props = { tree: Tree; look: Look; onPick: (node: Node | null) => void }

/** With so few everything is open from the beginning. */
const FEW = 30

type Row = { node: Node; level: number; nth: number; of: number; isOpen: boolean }

/** The same tree as on the map, in lines below each other. */
export function ListView({ tree, look, onPick }: Props) {
  const box = useRef<HTMLUListElement>(null)
  const [open, setOpen] = useState<ReadonlySet<string>>(
    () =>
      new Set(
        tree.topics.filter(({ depth }) => depth === 1 || tree.leaves.length <= FEW).map(({ id }) => id),
      ),
  )
  const [at, setAt] = useState<string | null>(null)
  const chosen = look.chosen ?? look.open
  const node = chosen === null ? undefined : tree.byId.get(chosen)

  // What was opened somewhere else opens here too.
  const way = node ? pathTo(node).map(({ id }) => id) : []
  useLayoutEffect(() => {
    if (way.length) setOpen((old) => new Set([...old, ...way]))
  }, [way.join("\n")])
  const rows = useMemo(() => rowsOf(tree, open), [tree, open])
  const isThere = rows.some(({ node }) => node.id === chosen)
  useLayoutEffect(() => {
    if (!isThere) return
    setAt(chosen)
    // What is open takes some of the height, and more when all of it is there.
    const show = () => {
      // First the end of what is in it, then itself, so that it is never only the last line to be seen.
      const inside = node?.kind === "topic" ? rows.filter((row) => isIn(row.node, node)).at(-1) : undefined
      if (inside) reveal(box.current!, rowOf(box.current!, inside.node.id))
      reveal(box.current!, rowOf(box.current!, chosen))
    }
    const resized = new ResizeObserver(show)
    resized.observe(box.current!)
    show()
    return () => resized.disconnect()
  }, [chosen, isThere])
  const here = rows.find(({ node }) => node.id === at) ?? rows[0]
  const toggle = (topic: Topic, isOpen: boolean) =>
    setOpen((old) => {
      const next = new Set(old)
      if (isOpen) next.add(topic.id)
      else next.delete(topic.id)
      return next
    })
  const stand = (row: Row | undefined) => {
    if (!row) return
    setAt(row.node.id)
    const line = rowOf(box.current!, row.node.id)
    line?.focus({ preventScroll: true })
    reveal(box.current!, line)
  }
  // Someone who opened something comes back to its line.
  useEffect(() => {
    if (box.current!.matches(":focus")) stand(here)
  }, [])
  const press = ({ node, isOpen }: Row) => {
    setAt(node.id)
    if (node.kind === "leaf") return onPick(node)
    toggle(node, !isOpen)
    onPick(isOpen ? (node.depth > 1 ? node.up : null) : node)
  }
  const key = (event: KeyboardEvent) => {
    if (event.metaKey || event.ctrlKey || event.altKey || !here) return
    const i = rows.indexOf(here)
    const { node, isOpen } = here
    if (event.key === "ArrowDown") stand(rows[i + 1])
    else if (event.key === "ArrowUp") stand(rows[i - 1])
    else if (event.key === "Home") stand(rows[0])
    else if (event.key === "End") stand(rows.at(-1))
    else if (event.key === "ArrowRight" && node.kind === "topic")
      isOpen ? stand(rows[i + 1]) : toggle(node, true)
    else if (event.key === "ArrowLeft") {
      if (node.kind === "topic" && isOpen) toggle(node, false)
      else stand(rows.find((row) => row.node === node.up))
    } else if (event.key === "Enter" || event.key === " ") press(here)
    else return
    event.preventDefault()
    event.stopPropagation()
  }
  return (
    <ul className="tree" ref={box} role="tree" aria-label="Your memories" tabIndex={-1} onKeyDown={key}>
      {rows.map((row) => (
        <Line
          key={row.node.id}
          row={row}
          isHere={row === here}
          isChosen={row.node.id === chosen}
          onPress={() => press(row)}
        />
      ))}
    </ul>
  )
}

const rowOf = (box: HTMLElement, id: string | null) =>
  id === null ? null : box.querySelector<HTMLElement>(`[data-id="${CSS.escape(id)}"]`)

type LineProps = { row: Row; isHere: boolean; isChosen: boolean; onPress: () => void }

function Line({ row: { node, level, nth, of, isOpen }, isHere, isChosen, onPress }: LineProps) {
  const isTopic = node.kind === "topic"
  const section = isTopic ? node.place[0] : node.note.place[0]
  const needs = !isTopic && needsYou(node.note)
  return (
    <li
      className={isTopic ? "tree-topic" : "tree-leaf"}
      data-id={node.id}
      data-level={level}
      role="treeitem"
      aria-level={level}
      aria-posinset={nth}
      aria-setsize={of}
      aria-expanded={isTopic ? isOpen : undefined}
      aria-selected={isChosen}
      tabIndex={isHere ? 0 : -1}
      style={{ "--level": level - 1, "--ink": inkOf(section) } as React.CSSProperties}
      onClick={onPress}
    >
      <span className={needs ? "dot ring" : "dot"} />
      <span className="tree-name" dir="auto">
        {isTopic ? node.name : node.note.title}
      </span>
      {isTopic && <small>{node.count.toLocaleString("en")}</small>}
      {needs && <span className="unseen">, to check</span>}
    </li>
  )
}

/** Only those whose topics are all open. */
export function rowsOf({ root }: Tree, open: ReadonlySet<string>): Row[] {
  const rows: Row[] = []
  const add = (topic: Topic, level: number) => {
    const inside: Node[] = [...topic.topics, ...[...topic.leaves].sort(byStrength)]
    inside.forEach((node, i) => {
      const isOpen = node.kind === "topic" && open.has(node.id)
      rows.push({ node, level, nth: i + 1, of: inside.length, isOpen })
      if (isOpen) add(node, level + 1)
    })
  }
  add(root, 1)
  return rows
}
