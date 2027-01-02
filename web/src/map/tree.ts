import type { Note } from "../api/types"
import { SECTIONS, UNSORTED } from "./colours"

/** A section, a topic, or a topic in a topic. It exists while something is in it. The root is the person. */
export type Topic = {
  kind: "topic"
  id: string
  name: string
  /** All names from the section on. Empty for the root. */
  place: string[]
  /** 0 for the root, 1 for a section. */
  depth: number
  up: Topic | null
  topics: Topic[]
  leaves: Leaf[]
  /** How many memories are in it, also further down. */
  count: number
  /** When the first memory came here, also further down. */
  since: number
}

/** A memory at the tip of a branch. */
export type Leaf = { kind: "leaf"; id: string; note: Note; up: Topic; since: number }
export type Node = Topic | Leaf

/** Two topics that share memories, and how many. */
export type Link = { from: Topic; to: Topic; shared: number }

export type Tree = {
  root: Topic
  /** The root too, and each before those in it. */
  topics: Topic[]
  leaves: Leaf[]
  byId: Map<string, Node>
  links: Link[]
  ground?: Ground
}

/**
 * What several maps have in common, such as one before and after a change, so that everything keeps its place on all of
 * them: the tree with all that is on any of them, and which node of that one of these stands for.
 */
export type Ground = { tree: Tree; seatOf: (node: Node) => string }

const plain = (name: string) => name.trim().toLowerCase()

/** The same for `Projects/Harbor` and `projects/harbor`. No memory has an id like it. */
export const topicId = (place: string[]) => `/${place.map(plain).join("/")}`

/** One that was edited is as old as the first one it replaced, so that its place on the map stays. */
const sinceOf = ({ made, replaces }: Note) => Math.min(made, ...replaces.map((old) => old.made))

const rank = (name: string) => {
  if (plain(name) === plain(UNSORTED)) return SECTIONS.length + 1
  const at = SECTIONS.findIndex((known) => plain(known) === plain(name))
  return at < 0 ? SECTIONS.length : at
}

export function treeOf(notes: Note[]): Tree {
  const root = newTopic([], null)
  const topics = new Map([[root.id, root]])
  const leaves: Leaf[] = []
  for (const note of notes) {
    let at = root
    for (const i of note.place.keys()) {
      const place = note.place.slice(0, i + 1)
      const id = topicId(place)
      let next = topics.get(id)
      if (!next) {
        next = newTopic(place, at)
        topics.set(id, next)
        at.topics.push(next)
      }
      at = next
    }
    const leaf: Leaf = { kind: "leaf", id: note.id, note, up: at, since: sinceOf(note) }
    at.leaves.push(leaf)
    leaves.push(leaf)
    for (let up: Topic | null = at; up; up = up.up) {
      up.count++
      up.since = Math.min(up.since, leaf.since)
    }
  }
  root.topics.sort((a, b) => rank(a.name) - rank(b.name) || byAge(a, b))
  const all = inOrder(root)
  for (const topic of all) {
    topic.leaves.sort(byAge)
    if (topic !== root) topic.topics.sort(byAge)
  }
  const byId = new Map<string, Node>([...all, ...leaves].map((node) => [node.id, node]))
  return { root, topics: all, leaves, byId, links: linksOf(all, leaves) }
}

/** Only the person and the known sections, with nothing in them yet. */
export function faintTree(): Tree {
  const tree = treeOf([])
  const topics = SECTIONS.map((name) => newTopic([name], tree.root))
  tree.root.topics.push(...topics)
  tree.topics.push(...topics)
  for (const topic of topics) tree.byId.set(topic.id, topic)
  return tree
}

const newTopic = (place: string[], up: Topic | null): Topic => ({
  kind: "topic",
  id: topicId(place),
  name: place.at(-1) ?? "You",
  place,
  depth: place.length,
  up,
  topics: [],
  leaves: [],
  count: 0,
  since: Infinity,
})

const byAge = (a: Node, b: Node) => a.since - b.since || (a.id < b.id ? -1 : 1)

/** What matters most first, as a list shows it. */
export const byStrength = (a: Leaf, b: Leaf) => b.note.strength - a.note.strength || byAge(a, b)
export const bySize = (a: Topic, b: Topic) => b.count - a.count || byAge(a, b)

const inOrder = (topic: Topic): Topic[] => [topic, ...topic.topics.flatMap(inOrder)]

/** Whether a node is in a topic, or is it. */
export function isIn(node: Node, topic: Topic) {
  for (let at: Node | null = node; at; at = at.up) if (at === topic) return true
  return false
}

/** From the section down to the node itself. */
export function pathTo(node: Node): Node[] {
  const path: Node[] = []
  for (let at: Node | null = node; at?.up; at = at.up) path.unshift(at)
  return path
}

/** The names that a memory is also about, each with its topic if there is one that it is not in already. */
export function aboutOf(leaf: Leaf, topics: Topic[]) {
  const seen = new Set<Topic>()
  return leaf.note.about.flatMap((name): { name: string; topic: Topic | null }[] => {
    const there = topics.filter((topic) => topic.depth && plain(topic.name) === plain(name))
    if (there.some((topic) => isIn(leaf, topic) || seen.has(topic))) return []
    // Of several with this name the nearest one is meant: the one with the most of the way in common.
    const shared = ({ place }: Topic) => {
      const at = place.findIndex((part, i) => part !== leaf.note.place[i])
      return at < 0 ? place.length : at
    }
    const topic = there.sort((a, b) => shared(b) - shared(a) || bySize(a, b))[0] ?? null
    if (topic) seen.add(topic)
    return [{ name: topic?.name ?? name, topic }]
  })
}

function linksOf(topics: Topic[], leaves: Leaf[]) {
  const named = new Map<string, Topic[]>()
  for (const topic of topics) named.set(plain(topic.name), [...(named.get(plain(topic.name)) ?? []), topic])
  const links = new Map<string, Link>()
  for (const leaf of leaves) {
    const candidates = leaf.note.about.flatMap((name) => named.get(plain(name)) ?? [])
    if (!candidates.length) continue
    for (const { topic } of aboutOf(leaf, candidates)) {
      if (!topic || isIn(topic, leaf.up)) continue
      const [from, to] = leaf.up.id < topic.id ? [leaf.up, topic] : [topic, leaf.up]
      const key = `${from.id}\n${to.id}`
      const link = links.get(key) ?? { from, to, shared: 0 }
      link.shared++
      links.set(key, link)
    }
  }
  return [...links.values()]
}
