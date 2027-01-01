import type { Look } from "./look"
import { aboutOf, isIn, type Leaf, type Link, type Node, type Topic, type Tree } from "./tree"

/** Nearly gone: it only says that there is more. */
const FAINT = 0.07
const DIM = 0.32
/** The sections as long as nothing is in them. */
const EMPTY = 0.4
/** Beside what a plan changes. */
const SAME = 0.42
/** Beside a memory that is being read. */
const BESIDE = 0.7

/** The topics that share memories with this one or with what is in it, the one with the most first. */
export function linkedTo(topic: Topic, links: Link[]) {
  const shared = new Map<Topic, number>()
  for (const { from, to, shared: n } of links) {
    const [here, there] = isIn(from, topic) ? [from, to] : [to, from]
    if (!isIn(here, topic) || isIn(there, topic) || isIn(topic, there)) continue
    shared.set(there, (shared.get(there) ?? 0) + n)
  }
  return [...shared]
    .map(([topic, shared]) => ({ topic, shared }))
    .sort((a, b) => b.shared - a.shared || (a.topic.id < b.topic.id ? -1 : 1))
}

/** The topics of other memories that this one is about. */
export const linkedToLeaf = (leaf: Leaf, topics: Topic[]) =>
  aboutOf(leaf, topics).flatMap(({ topic }) => (topic ? [topic] : []))

/** The memory that is being read, with those that disagree with it: all of them are what the person is asked about. */
export function pairOf(chosen: string | null, { byId }: Tree): ReadonlySet<string> {
  const node = chosen === null ? undefined : byId.get(chosen)
  return new Set(node?.kind === "leaf" ? [node.id, ...node.note.conflictsWith] : [])
}

type Around = {
  /** What the pointer rests on. */
  pointed: Node | null
  /** The topics below an open one. Nothing else is to be seen beside it. */
  below: ReadonlySet<Topic>
}

/** How bright everything is, 0 to 1. */
export function brightness(
  tree: Tree,
  { open, chosen, lit, moving, changes }: Look,
  { pointed, below }: Around,
) {
  const topic = open === null ? null : (tree.byId.get(open) as Topic | undefined)
  if (!tree.leaves.length) return (node: Node) => (node === tree.root ? 1 : EMPTY)
  if (lit) {
    const paths = new Set<Node>()
    for (const id of lit) for (let at = tree.byId.get(id)?.up; at; at = at.up) paths.add(at)
    return (node: Node) => (lit.has(node.id) || node === tree.root ? 1 : paths.has(node) ? 0.8 : FAINT)
  }
  if (changes) return (node: Node) => (node.kind === "topic" || changes.has(node.id) ? 1 : SAME)
  if (moving) return ({ id, up }: Node) => (!up || moving.goals.has(id) || id === moving.id ? 1 : DIM)
  if (topic) {
    const pair = pairOf(chosen, tree)
    return (node: Node) => {
      if (isIn(node, topic)) return chosen && node.kind === "leaf" && !pair.has(node.id) ? BESIDE : 1
      if (isIn(topic, node as Topic)) return 1
      return below.has(node as Topic) ? 0.9 : 0
    }
  }
  if (pointed?.kind === "topic" && pointed !== tree.root) {
    const near = new Set(linkedTo(pointed, tree.links).map((one) => one.topic))
    return (node: Node) =>
      isIn(node, pointed) || isIn(pointed, node as Topic) || near.has(node as Topic) ? 1 : DIM
  }
  return () => 1
}
