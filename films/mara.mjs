// What Mara's memory holds before the film begins: the made-up memories of the demo window, brought into a real program.

import { spawnSync } from "node:child_process"
import { join } from "node:path"
import { ALL } from "../web/mock/notes.ts"
import { ask, closeWorld, vixi } from "./world.mjs"

const DAY = 86_400_000
/** The topic of the film, as it is in life: two things are there twice, one is over, and one belongs somewhere else. */
const SHOP = "Fernleaf shop"
const IN_SHOP = [
  ["Care emails after three days", "Customers get a care email three days after delivery."],
  ["Care email on day three", "Care emails go out on the third day after delivery."],
  ["No post for large plants", "Large plants are never sent by post."],
  ["Large plants are not posted", "Fernleaf does not post large plants, they are picked up."],
  ["Summer sale 2026", "The summer sale runs until 31 August 2026."],
  ["Allergic to nuts", "Mara is allergic to nuts."],
]
/** It is among those of the shop. */
const LEFT_OUT = ["Allergic to nuts"]

/**
 * All that have a title and a place, each of them approved. How often they were used is written into the file, because only
 * the calls of agents count.
 */
export async function fill(world) {
  const now = Date.now()
  const isOfShop = ({ place, about }) => place[1] === SHOP || about?.includes(SHOP)
  const seeds = ALL.filter((one) => one.title && one.place && !isOfShop(one) && !LEFT_OUT.includes(one.title))
  // Those used the most stand first, so that the same things stand together.
  const shop = IN_SHOP.map(([title, text], i) => {
    return {
      title,
      text,
      place: ["Projects", SHOP],
      days: 200 - i,
      used: IN_SHOP.length - i,
    }
  })
  const uses = []
  for (const { text, title, place, about = [], days, agent, used = 0 } of [...seeds, ...shop]) {
    const note = {
      text,
      title,
      place,
      about,
      agent: agent ?? "claude",
      made: now - days * DAY,
    }
    const { id } = await ask(world, "/api/notes", note)
    await ask(world, "/api/marks", { marks: [{ id, field: "confirmed", on: true }] })
    if (used) uses.push([id, used, now - Math.min(days, 9) * DAY])
  }
  closeWorld(world)
  const script = `
import json, sqlite3, sys
db = sqlite3.connect(sys.argv[1])
db.executemany("INSERT INTO used VALUES(?,?,?)", json.load(sys.stdin))
db.commit()`
  const { status, stderr } = spawnSync("python3", ["-c", script, join(world.memory, "memory.db")], {
    input: JSON.stringify(uses),
    encoding: "utf8",
  })
  if (status) throw new Error(stderr)
  vixi(world, "status")
}
