import type { Note } from "../src/api/types.ts"
import type { Asked } from "./plans.ts"

/** What an agent wants to change in Mara's memory, made of what is there now. */
export function askedOf(live: Note[], kind: "one" | "some" | "many"): Asked {
  const id = (title: string) => live.find((note) => note.title === title)!.id
  if (kind === "one")
    return {
      why: "The wind is in knots from now on",
      changes: [
        {
          from: [id("Wind in metres per second")],
          to: [
            {
              title: "Wind in knots",
              text: "The wind overlay uses knots. Metres per second are a setting.",
            },
          ],
        },
      ],
    }
  if (kind === "many")
    return {
      why: "Every project gets the same few topics, so that each rule stands in one place and is said once, in plain words and without the name of the project in it",
      changes: live.slice(0, 64).map(({ id, text, title, place }, i) => {
        if (i % 4 === 0)
          return {
            from: [id],
            to: [
              { text: `${text} ${"This holds on every computer. ".repeat((i % 3) * 5 || 1)}`.trim(), title },
            ],
          }
        if (i % 9 === 0) return { from: [id], to: [] }
        return { from: [id], to: [{ place: [place[0], "Rules"].join("/") }] }
      }),
    }
  return {
    why: "Tidemark is now called Seamark",
    topics: [{ from: "Projects/Tidemark", to: "Projects/Seamark" }],
    changes: [
      {
        from: [id("Works fully offline"), id("Works with no signal at all")],
        to: [
          {
            title: "Works without a connection",
            text: "Seamark has to open, show the next three days and keep the anchor alarm without a connection.",
            place: "Projects/Seamark",
          },
        ],
      },
      {
        from: [id("Tide data comes from SMHI"), id("Tide times are cached for six hours")],
        to: [
          {
            title: "Tide data from SMHI, kept six hours",
            text: "Seamark takes its tide data from the open SMHI service, never from scraped pages, and caches it for six hours.",
            place: "Projects/Seamark/Tide data",
          },
        ],
      },
      {
        from: [id("Wind in metres per second")],
        to: [
          {
            title: "Wind in knots",
            text: "The wind overlay uses knots. Metres per second are a setting.",
            place: "Projects/Seamark",
          },
        ],
      },
      {
        from: [id("Noor reviews the design")],
        to: [{ text: "Noor looks at each new screen of Seamark." }],
      },
      { from: [id("Version 3 ships before 1 May")], to: [] },
      ...["Low tide is amber, never red", "Old forecasts are grey, with their age"].map((title) => ({
        from: [id(title)],
        to: [{ place: "Projects/Seamark/Charts" }],
      })),
      ...["Search ignores accents", "Opens on the last harbour"].map((title) => ({
        from: [id(title)],
        to: [{ place: "Projects/Seamark/Harbours" }],
      })),
    ],
  }
}
