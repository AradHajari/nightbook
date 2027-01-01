// What Mara's memory holds before the film begins: the made-up memories of the demo window, brought into a real program.

import { spawnSync } from "node:child_process"
import { join } from "node:path"
import { ALL } from "../web/mock/notes.ts"
import { ask, closeWorld, nightbook } from "./world.mjs"

const DAY = 86_400_000
/** The topic of the film. Few memories are in it, so that all of them say what they are called, and it has no topics. */
const SHOP = "Fernleaf shop"
const LEFT_OUT = ["Prices are stored", "Klarna", "Product photos", "Stock", "Orders before two"]
/** Their names have room on one line beside a terminal. */
const SHORTER = {
  "Emails sound like a gardener": "Write like a gardener",
  "Large plants are never posted": "No post for large plants",
}

/**
 * All that have a title and a place. Each is approved, so that only the one of the film has a hollow dot. How often they
 * were used is written into the file, because only the calls of agents count.
 */
export async function fill(world) {
  const now = Date.now()
  const seeds = ALL.filter(({ title, place }) => title && place && !LEFT_OUT.some((words) => title.startsWith(words)))
  const uses = []
  for (const {
    text,
    title,
    place: [section, topic, ...rest],
    about,
    days,
    agent,
    used = 0,
  } of seeds) {
    const place = [section, topic, ...(topic === SHOP ? [] : rest)].filter(Boolean)
    // Nothing is linked to it, so that only what is in it is to be seen.
    const isLinked = topic !== SHOP && !about?.includes(SHOP)
    const note = {
      text,
      title: SHORTER[title] ?? title,
      place,
      about: isLinked ? about : [],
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
  const { status, stderr } = spawnSync("python3", ["-c", script, join(world.nightbook, "memory.db")], {
    input: JSON.stringify(uses),
    encoding: "utf8",
  })
  if (status) throw new Error(stderr)
  nightbook(world, "status")
}
