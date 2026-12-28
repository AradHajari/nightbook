// The past of Harbor Coffee: made-up sessions, written the way Claude Code and Codex keep theirs, so that Nightbook
// finds them as it would find real ones. Days are counted back from today.

import { spawnSync } from "node:child_process"
import { createHash } from "node:crypto"
import { appendFileSync, mkdirSync, writeFileSync } from "node:fs"
import { join } from "node:path"

const past = [
  [
    "claude",
    "online-store",
    16,
    "Free shipping from 40 dollars",
    "Show free shipping in the cart from 40 dollars on.",
    "Done. The cart now says how much is missing until shipping is free.",
  ],
  [
    "codex",
    "online-store",
    19,
    "Checkout forgets the grind size",
    "The checkout forgets the grind size when I go back.",
    "Fixed. The choice is now kept with the cart, not with the page.",
  ],
  [
    "claude",
    "online-store",
    23,
    "Pay with one tap",
    "Can people pay with one tap on their phone?",
    "Yes. I added Apple Pay and Google Pay above the card form.",
  ],
  [
    "claude",
    "online-store",
    30,
    "Faster product photos",
    "The product photos load slowly.",
    "They were four times too large. They are now sized for each screen.",
  ],
  [
    "codex",
    "online-store",
    37,
    "Holiday opening hours",
    "Put our holiday opening hours at the top of every page.",
    "The hours are at the top of every page until January 2.",
  ],
  [
    "claude",
    "online-store",
    45,
    "Sold out beans",
    "Hide beans that are sold out.",
    "They now move to the end of the list and say when they are back.",
  ],
  [
    "claude",
    "loyalty-card",
    18,
    "Tenth coffee is free",
    "Every tenth coffee should be free.",
    "The card counts to ten and then shows a free coffee.",
  ],
  [
    "codex",
    "loyalty-card",
    26,
    "Stamps count twice",
    "Some stamps count twice.",
    "Two taps within a second made two stamps. Now they make one.",
  ],
  [
    "claude",
    "loyalty-card",
    41,
    "Card without an app",
    "Can the card work without an app?",
    "Yes, as a web page that people can keep on their home screen.",
  ],
  [
    "codex",
    "newsletter",
    21,
    "New beans this month",
    "Make a template for the monthly new beans mail.",
    "The template takes three beans, with a photo and a line for each.",
  ],
  [
    "claude",
    "newsletter",
    34,
    "Mail lands in spam",
    "Our mail lands in spam.",
    "The sender was not verified. I added the two missing records.",
  ],
  [
    "claude",
    "roasting-plan",
    28,
    "Roast twice a week",
    "Plan the roasts for Mondays and Thursdays.",
    "The plan now fills Monday first and moves the rest to Thursday.",
  ],
  [
    "codex",
    "roasting-plan",
    43,
    "Count the green beans",
    "Warn me when green beans run low.",
    "You get a warning when less than two weeks of beans are left.",
  ],
]

const lines = (records) => records.map((record) => JSON.stringify(record)).join("\n") + "\n"

export function writePast(world) {
  for (const [agent, project, days, title, asked, answered] of past) {
    const folder = join(world.home, project)
    mkdirSync(folder, { recursive: true })
    spawnSync("git", ["init", "-q"], { cwd: folder })
    const id = createHash("sha256")
      .update(title)
      .digest("hex")
      .replace(/^(.{8})(.{4}).(.{3}).(.{3})(.{12}).*/, "$1-$2-4$3-8$4-$5")
    const start = Date.now() - days * 86_400_000
    const at = (seconds) => new Date(start + seconds * 1000).toISOString()
    if (agent === "claude") {
      const place = join(world.claude, "projects", folder.replace(/[/.]/g, "-"))
      const base = { sessionId: id, cwd: folder, entrypoint: "cli" }
      mkdirSync(place, { recursive: true })
      writeFileSync(
        join(place, `${id}.jsonl`),
        lines([
          { type: "user", uuid: `${id}-1`, timestamp: at(0), ...base, message: { role: "user", content: asked } },
          {
            type: "assistant",
            uuid: `${id}-2`,
            timestamp: at(95),
            ...base,
            message: { role: "assistant", model: "claude-opus-5-6", content: [{ type: "text", text: answered }] },
          },
          { type: "ai-title", aiTitle: title, sessionId: id },
        ]),
      )
    } else {
      const place = join(world.codex, "sessions", ...at(0).slice(0, 10).split("-"))
      mkdirSync(place, { recursive: true })
      const say = (seconds, role, type, text) => ({
        timestamp: at(seconds),
        type: "response_item",
        payload: { type: "message", id: `${id}-${seconds}`, role, content: [{ type, text }] },
      })
      writeFileSync(
        join(place, `rollout-${at(0).slice(0, 19).replaceAll(":", "-")}-${id}.jsonl`),
        lines([
          { timestamp: at(0), type: "session_meta", payload: { id, timestamp: at(0), cwd: folder, source: "cli" } },
          say(1, "user", "input_text", asked),
          say(80, "assistant", "output_text", answered),
        ]),
      )
      appendFileSync(join(world.codex, "session_index.jsonl"), lines([{ id, thread_name: title }]))
    }
  }
}
