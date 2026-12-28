import type { Message, Session } from "../src/api/types.ts"
import { NO_PROJECT } from "../src/words.ts"
import { AIR, idOf, PRO, type Memory, type StoredNote, type StoredSession } from "./memory.ts"

const MINUTE = 60_000
const DAY = 86_400_000
const APP = "github.com/maralind/tidemark"

/** It was removed, and what was written on it is still here. */
export const THINKPAD = { id: "computer-thinkpad", name: "ThinkPad" }
/** Nobody knows any more what this one was called. */
const NAMELESS = "4bjeq2skfl1boputqrulfle2dk"

const LONG = `The release goes like this. ${"First the changelog, then the tag, then the build, then the notes for people. ".repeat(12)}`

const FIRST_LINE =
  "## Please run `just release` for the harbour page, and then tell me everything about what has changed in it."

/** What every real memory has sooner or later, and a tidy one never. */
export function addOdd({ sessions, notes }: Memory, now: number) {
  const note = (text: string, days: number, more: Partial<StoredNote> = {}): StoredNote => ({
    id: idOf(`odd ${text}`),
    text,
    about: [],
    project: APP,
    quote: null,
    source: null,
    agent: "claude",
    computer: PRO.id,
    made: now - days * DAY,
    confirmed: true,
    accepted: false,
    hidden: false,
    used: null,
    replaces: [],
    ...more,
  })
  const talk = (name: string, lines: [Message["who"], string][], more: Partial<Session>): StoredSession => {
    const id = idOf(`odd talk ${name}`)
    const started = more.started ?? now - DAY
    return {
      id,
      agent: "claude",
      native: id.slice(0, 12),
      project: APP,
      title: name,
      started,
      last: started + lines.length * MINUTE,
      messages: lines.length,
      computer: PRO.id,
      hidden: false,
      ...more,
      talk: lines.map(([who, text], i) => {
        return { id: idOf(`${id} ${i}`), session: id, who, said: started + i * MINUTE, text, hidden: false }
      }),
    }
  }

  // Outside of any project.
  notes.push(
    note("Scratch files are thrown away on Fridays.", 1, { project: NO_PROJECT }),
    note("The printer in the hall needs the long cable.", 3, { project: NO_PROJECT, confirmed: false }),
  )
  sessions.push(
    talk("What does the printer in the hall need?", [["person", "What does the printer in the hall need?"]], {
      project: NO_PROJECT,
    }),
  )

  // One that was approved, and one that an agent wants to put in its place. And two that both were approved.
  const first = note("Runs `just release` before **tagging** a build.", 60)
  const approved = note("Runs `just release`, and checks the build before **tagging**.", 30, {
    replaces: [first.id],
  })
  const wanted = note("Tags a build first, and runs `just release` after it.", 2, {
    confirmed: false,
    replaces: [approved.id],
  })
  const drawn = note("The compass is drawn with the needle to the north.", 90)
  const sides = ["The compass turns with the boat.", "The compass stays, and the boat turns."].map(
    (text, i) => note(text, 9 - i, { replaces: [drawn.id], agent: i ? "claude" : null }),
  )
  notes.push(first, approved, wanted, drawn, ...sides)

  // As long as a note can be, and in the signs of Markdown.
  notes.push(note([...LONG].slice(0, 1000).join("").trim(), 12))
  notes.push(note("- Skip `just release` on **hotfixes**\n- Tell Jonas", 14, { about: ["Jonas"] }))

  // From a computer that was removed, and from one whose name nobody knows.
  notes.push(note("The old chart viewer needs Java 8.", 200, { computer: THINKPAD.id }))
  notes.push(note("The old chart viewer writes its log to the desktop.", 210, { computer: NAMELESS }))

  // Another program asked, nobody said a word that is still there, or nobody said a word at all.
  sessions.push(
    talk(
      "Check the deployment pipeline",
      [
        ["program", "Automated check: verify the deployment pipeline of the harbour page."],
        ["agent", "All four stages passed."],
      ],
      { started: now - 3 * 60 * MINUTE },
    ),
    talk(
      "",
      [
        ["person", "The code of the boat house is 4711."],
        ["agent", "I keep that to myself."],
      ],
      { started: now - 5 * 60 * MINUTE },
    ),
    talk("", [], { started: now - 6 * 60 * MINUTE }),
    talk(`${FIRST_LINE.slice(0, FIRST_LINE.lastIndexOf(" ", 80))}…`, [["person", FIRST_LINE]], {
      started: now - 7 * 60 * MINUTE,
    }),
    // From an agent that is not on this computer.
    talk("Name the tide stations", [["person", "Name the tide stations by their harbour."]], {
      agent: "pi",
      computer: AIR.id,
      started: now - 2 * DAY,
    }),
    talk("Read the old charts", [["person", "Read the old charts from the disk."]], {
      computer: THINKPAD.id,
      started: now - 190 * DAY,
    }),
  )
  const secret = sessions.find(({ title, messages }) => title === "" && messages > 0)!
  secret.talk[0].hidden = true
  sessions.sort((a, b) => b.started - a.started)
}
