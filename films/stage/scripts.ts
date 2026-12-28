// What each film shows of its log. The words of people, agents and notes are in the logs.

import { Take, type Log as TakeLog } from "./take"
import type { Kept, Log, Script } from "./talk"

/** The sentence a session saved. */
function saved(log: Log, session: number) {
  const call = log.sessions[session].events.findLast((event) => event.kind === "call" && event.tool === "remember")
  if (call?.kind !== "call") throw new Error(`Session ${session + 1} saved nothing`)
  return call.input.text
}

const x = 1175
const TELL = ["Tell Claude Code once", "Codex already knows"]
const CHANGE = ["Tell it a fact", "Later, the fact changes", "It knows what is true now"]

/** A fact and the one that takes its place, said in this session and in the next one. */
const change = (log: Log, session: number, y: number, then: number): Kept[] => [
  { text: saved(log, session), saved: session, replaced: session + 1, after: "Before", x, y: y + 50, then },
  { text: saved(log, session + 1), saved: session + 1, x, y },
]

export const scripts: Record<string, (log: Log) => Script> = {
  "tell-one-ask-another": (log) => ({
    title: "Tell one agent.\nAsk another.",
    small: "Claude Opus 5.6 and GPT-6.3",
    captions: TELL,
    notes: [{ text: saved(log, 0), saved: 0, x, y: 390 }],
    finds: [null, 0],
    shows: ["remember", "recall"],
  }),
  "a-fact-changes": (log) => ({
    title: "When a fact changes",
    small: "Claude Opus 5.6",
    captions: CHANGE,
    notes: change(log, 0, 290, 580),
    finds: [null, null, 1],
    shows: ["remember", "remember", "recall"],
  }),
}

/** Both of them on one page of the long film. The first note stays there while the second one changes. */
export const both = (log: Log): Script => ({
  title: "",
  small: "",
  captions: [...TELL, ...CHANGE],
  notes: [{ text: saved(log, 0), saved: 0, x, y: 390, aside: 2, then: 660 }, ...change(log, 2, 192, 415)],
  finds: [null, 0, null, null, 2],
  shows: ["remember", "recall", "remember", "remember", "recall"],
})

/** The long film: a day in one shop, from the install line to the second computer. */
export const STORY = {
  name: "whole-story",
  title: "One memory for all\nyour coding agents",
  small: "Claude Opus 5.6 and GPT-6.3",
  place: "All of this happens in\none small shop: Harbor Coffee",
  end: ["Nightbook", "Free and open source: github.com/AradHajari/nightbook"] as [string, string],
  /** Each part has one or more chapters, and each of them begins with a page of that part. */
  parts: [
    { films: ["setup"], chapters: [{ title: "Set it up", page: 0 }] },
    {
      films: ["tell-one-ask-another", "a-fact-changes"],
      chapters: [
        { title: "Tell one, ask another", page: 0 },
        { title: "A fact changes", page: 2 },
      ],
    },
    { films: ["undo"], chapters: [{ title: "You stay in charge", page: 0 }] },
    { films: ["the-window"], chapters: [{ title: "Look at all of it", page: 0 }] },
    { films: ["two-computers"], chapters: [{ title: "Two computers", page: 0 }] },
  ],
  poster: "the-window",
}

/** The model that is at work in the terminal of all of them. */
const small = "Claude Opus 5.6"

/** Every take begins like this: the whole sentence is there before the Enter key, and thinking is left out. */
const ask = (title: string, caption: string, prompt: string, { asked, sent }: Record<string, number>) =>
  new Take(title, small)
    .play(asked - 20, asked - 4)
    .begin(caption)
    .play(asked - 4, sent - 6)
    .read(prompt)
    .key()
    .play(sent - 6, sent + 45)

/** How long the small window takes to come, in pictures. */
const COMES = 16

export const takes: Record<string, (log: TakeLog) => Take> = {
  "approves-itself": ({ marks, notes: [note], pointer }) => {
    const { saved, approved } = marks
    return ask("A new note\napproves itself", "Tell Claude Code once", "We never release on a Friday. Remember that.", marks)
      .play(saved - 3, saved)
      .say("It saves a note", "Noted: no Friday releases.")
      .play(saved, saved + COMES)
      .closer()
      .read("Claude Code saved online-store", note.text)
      .say("Say nothing, and it is approved")
      .key("poster")
      .play(saved + COMES, approved + 20)
      .read("Approved Undo")
      .key()
      .wider()
      .say("Then it goes away")
      .play(pointer.length - 65, pointer.length - 12)
      .key()
  },
  undo: ({ marks, notes: [note] }) => {
    const { saved, approved, undone } = marks
    return ask("Changed your mind?\nUndo", "Tell Claude Code something", "Gift cards never expire. Remember that.", marks)
      .play(saved - 3, saved + COMES)
      .say("Say nothing, and it is approved", "Noted: gift cards never expire.")
      .closer()
      .key()
      .play(saved + COMES, approved + 20)
      .say("Undo, and it waits for your yes")
      .key()
      .play(approved + 20, undone + 25)
      .leave([700, 560])
      .read("Waits for your yes", note.text)
      .key()
  },
  finds: ({ marks, notes, pointer }) => {
    const { found, pointed } = marks
    const [first, second] = ["40 dollars", "9 dollars"].map((words) => notes.find(({ text }) => text.includes(words))!)
    return ask("See what\nyour agent finds", "Ask Claude Code", "From how many dollars is shipping free?", marks)
      .play(found - 3, found + COMES)
      .say("See what it found", "Shipping is free from 40 dollars.")
      .closer()
      .read("Claude Code found online-store", first.text)
      .key()
      .say("Point at a star to read it")
      .play(pointed - 2, Math.min(pointed + 70, pointer.length - 1))
      .read("Claude Code found online-store", second.text)
      .key()
  },
}
