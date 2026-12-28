import type { Message } from "../src/api/types.ts"

export type Line = [who: Message["who"], text: string]

const START: ((topic: string) => Line[])[] = [
  (topic) => [
    ["person", `Something is off with ${topic}. It worked last week. Can you find out what changed?`],
    ["agent", `I'll look at the history of ${topic} first and then try to see it happen.`],
    [
      "agent",
      "Found it. A clean-up last Thursday changed the order of two steps, so the second one now works with old values. The test only covered the first call, which is why nothing failed.",
    ],
  ],
  (topic) => [
    ["person", `I'd like ${topic} to feel faster. Measure first, please.`],
    [
      "agent",
      `Measured ${topic} ten times on this machine:\n\n- First run: 840 ms\n- After that: 310 ms\n\nMost of it is one request that waits for another one it does not need.`,
    ],
    ["person", "Then let them run side by side."],
    ["agent", "Done. The first run is now 390 ms and later ones 120 ms. Nothing else changed."],
  ],
  (topic) => [
    ["person", `Can you explain how ${topic} works today? I have not touched it for months.`],
    [
      "agent",
      `In short: ${topic} reads its settings once, keeps the last good answer, and only asks again when that answer is too old.\n\nThree files matter. The first decides **when**, the second **what**, and the third draws the result.`,
    ],
    ["person", "And where would I change how long it is kept?"],
    ["agent", "One line in the first file:\n\n```ts\nconst KEEP = 6 * HOUR\n```"],
  ],
  (topic) => [
    ["person", `Let's rework ${topic}. It has grown three ways to do the same thing.`],
    [
      "agent",
      "I counted the callers. Two of the three are used once each, so they can go without anybody noticing.",
    ],
    ["person", "Good. Keep the shortest one."],
    [
      "agent",
      "That leaves 46 lines instead of 180. All tests pass, and I removed the two that only tested the old shape.",
    ],
  ],
]

const MIDDLE: Line[][] = [
  [
    ["person", "What happens when there is no connection?"],
    [
      "agent",
      "It shows the last answer with its age, and tries again when the network is back. Nothing blocks.",
    ],
  ],
  [
    ["person", "The name is confusing. What would you call it?"],
    [
      "agent",
      "I would name it after what the person gets, not after how it works. `nextTide` instead of `computeExtrema`.",
    ],
    ["person", "Yes, take that."],
  ],
  [
    ["person", "Is there a test for the empty case?"],
    ["agent", "There was none. I added one, and it failed: an empty list gave `NaN`. It now gives a dash."],
  ],
  [
    ["person", "Can you show me only the part that changed?"],
    [
      "agent",
      "```diff\n- if (list.length > 1) draw(list)\n+ if (list.length > 0) draw(list)\n```\n\nOne character, really.",
    ],
  ],
  [
    ["person", "I tried it on my phone and the text jumps when it loads."],
    [
      "agent",
      "The number arrives after the label, so the line grows. I gave it a fixed width with figures of the same size. It stands still now.",
    ],
  ],
  [
    ["person", "Why did you choose a map here and not a list?"],
    [
      "agent",
      "Because every reader looks things up by name. With a list each lookup walks through all of them, which was fine with 20 and is slow with 4,000.",
    ],
  ],
  [
    ["person", "Leave the old behaviour for people who already have an account."],
    [
      "agent",
      "Then the new one starts with accounts made from today. I wrote the date next to the check, so it can be removed later.",
    ],
  ],
  [
    ["person", "Run everything once more, please."],
    ["agent", "All 214 tests pass, in 6.2 seconds. The build is 3 KB smaller than before."],
  ],
  [
    ["person", "Could this go wrong at midnight?"],
    [
      "agent",
      "Yes. Between 23:00 and midnight the day was taken from London time. I now take it from the place itself, and added a test for the last Sunday in March.",
    ],
  ],
  [
    ["person", "That's more than I asked for. Only the first part, please."],
    ["agent", "Taken back. What is left is the first part, in 12 lines."],
  ],
  [
    ["person", "Does it work with a screen reader?"],
    ["agent", "The button had no name. It now says what it does, and the change is announced once."],
  ],
  [
    ["person", "Write down why, so I don't undo this in a year."],
    ["agent", "Added two lines above the function: what goes wrong without it, and when it can be removed."],
  ],
]

const END: Line[][] = [
  [
    ["person", "Nice. Commit it."],
    ["agent", "Committed. The working tree is clean."],
  ],
  [
    ["person", "Good, that's it for today."],
    ["agent", "All saved. The next step would be the two cases we wrote down."],
  ],
  [
    ["person", "Perfect, thank you."],
    ["agent", "You're welcome."],
  ],
]

/** A believable conversation about a topic. `extra` is what a note was taken from, and lands in the middle. */
export function talk(topic: string, random: () => number, extra: Line[][]): Line[] {
  const pick = <T>(from: T[]) => from[Math.floor(random() * from.length)]
  const middle = [...MIDDLE].sort(() => random() - 0.5).slice(0, 2 + Math.floor(random() * 7))
  middle.splice(Math.ceil(middle.length / 2), 0, ...extra)
  return [pick(START)(topic), ...middle, pick(END)].flat()
}

export const VERBS = [
  "Fix",
  "Speed up",
  "Rework",
  "Test",
  "Tidy up",
  "Look into",
  "Explain",
  "Improve",
  "Simplify",
  "Finish",
  "Measure",
  "Try a new take on",
]
