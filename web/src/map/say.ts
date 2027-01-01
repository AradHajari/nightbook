import { needsYou } from "../needs-you"
import { count } from "../words"
import type { Node } from "./tree"

/** What a screen reader says of something on the map. */
export function sayNode(node: Node) {
  if (node.kind === "leaf") return `${node.note.title}. Memory${needsYou(node.note) ? ", to check" : ""}`
  const kind = !node.up ? "The middle" : node.depth === 1 ? "Section" : "Topic"
  return `${node.name}. ${kind}, ${count(node.count, "memory", "memories")}`
}
