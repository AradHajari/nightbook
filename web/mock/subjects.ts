/** What the made-up memories of a very large memory are about, for each place. */
export const SUBJECTS: Record<string, string> = {
  "Projects/Tidemark":
    "buoys, lighthouses, tide tables, currents, wind gusts, wave height, swell, ferry lanes, marinas, moorings, " +
    "shallow water, bridges, locks, night colours, map tiles, zoom levels, routes, waypoints, logbook, sail plan, " +
    "coast guard, radio channels, water temperature, air pressure, fog, storm warnings",
  "How I work":
    "naming, reviews, branches, comments, logging, refactoring, planning, estimates, meetings, screenshots, " +
    "changelogs, code style, error handling, documentation, prompts, sketches, pairing, checklists",
  "Projects/Fernleaf shop":
    "bulbs, orchids, ferns, pots, soil mix, watering, winter care, gift wrap, discounts, refunds, invoices, parcels, " +
    "pickup points, frost delays, newsletter, order numbers, sizes, bundles, stock alerts, wholesale",
  Me: "sleep, running, languages, travel, family, savings, garden, holidays, eyesight, school years, first jobs, swimming",
  "Projects/Kettle":
    "flags, exit codes, colours in the terminal, retries, log files, dry runs, plugins, Windows, Homebrew, man pages, " +
    "aliases, time limits, parallel tasks, environment files, completions, warnings",
  Taste:
    "films, typefaces, tea, furniture, podcasts, magazines, bread, cheese, photography, jackets, board games, poetry, " +
    "restaurants, colours",
  "Work/Clinic app":
    "appointments, reminders, waiting room, prescriptions, consent forms, translations, accessibility, audit log, " +
    "staff accounts, phone calls, opening hours, lab results",
  "Projects/Inkwell press":
    "footnotes, drop caps, reading time, tags, archives, drafts, book covers, quotes, code samples, hyphens, " +
    "page speed, link checks, paper sizes, guest posts",
  People: "Ivar, Noor, Elin, Jonas, Karin, Anton, neighbours, the sailing club, old colleagues, the landlord",
  "Projects/Greenhouse":
    "soil moisture, humidity, light sensors, solder joints, water pump, vents, mould, seedlings, solar panel, " +
    "deep sleep, spare parts, wiring, enclosure",
  "Devices & tools":
    "router, printer, headphones, keyboard, camera, e-reader, backup disk, charger, monitor, soldering iron, " +
    "label maker, sewing machine",
  "Projects/Recipe box":
    "sourdough, rye bread, soups, pickles, spices, oven heat, portions, allergies, shopping list, leftovers, jam jars",
  Work: "contracts, taxes, clients, office, hours, expenses, insurance, bookkeeping, proposals, late payments",
  "Projects/Loopstation":
    "drum loops, metronome, latency test, foot pedal, microphone, fade out, key changes, takes, mixing, bass line",
  "Projects/Contour":
    "peaks, ridges, rivers, forest edges, shading, print sizes, footpaths, huts, snow lines, lake depth, map folds",
}

/** Where the topics of a section can be split once more. */
export const CORNERS = ["at home", "on the boat", "at the clinic", "in the shop"]

type About = (subject: string) => string

/** A title and a sentence that are true of all of them. */
export const SENTENCES: [title: About, sentence: About][] = [
  [(it) => `Jonas knows most about ${it}`, (it) => `Questions about ${it} go to Jonas first.`],
  [(it) => `Nightly tests for ${it}`, (it) => `Tests for ${it} run every night.`],
  [() => "Nothing changes before a release", (it) => `Nothing about ${it} changes in the last week.`],
  [(it) => `Real numbers for ${it}`, (it) => `Wants examples for ${it} with real numbers.`],
  [() => "On paper before anything is built", (it) => `Ideas for ${it} are collected on paper first.`],
  [() => "Shorter than one screen", (it) => `The page on ${it} stays shorter than one screen.`],
  [() => "Old work has its own folder", (it) => `Old work on ${it} is kept in its own folder.`],
  [() => "Names are in English", (it) => `Names for ${it} are in English everywhere.`],
  [() => "Drawn by hand and scanned", (it) => `Pictures of ${it} are drawn by hand and scanned.`],
  [() => "One small change at a time", (it) => `Prefers one small change at a time for ${it}.`],
  [() => "Mistakes are written down", (it) => `Mistakes in ${it} are written down with the date.`],
  [() => "First, what can go wrong", (it) => `Work on ${it} starts with a list of what can go wrong.`],
  [() => "The same words in app and help", (it) => `Uses the same words for ${it} in the app and the help.`],
  [() => "Read again each season", (it) => `What is said on ${it} is read again each season.`],
  [() => "New ideas wait until Monday", (it) => `New ideas about ${it} wait until Monday.`],
  [() => "Has to work offline", (it) => `Anything about ${it} has to work without a connection.`],
  [() => "A drawing with every plan", (it) => `Likes a drawing with every plan for ${it}.`],
  [() => "Can wait until the summer", (it) => `Decided that ${it} can wait until the summer.`],
  [() => "Noor looks at it last", (it) => `Noor looks at ${it} before anybody else sees it.`],
  [() => "Never on a Friday", (it) => `Nothing about ${it} is changed on a Friday.`],
  [() => "Costs less than fifty euros", (it) => `Spends at most fifty euros a year on ${it}.`],
  [() => "Two people have to agree", (it) => `Two people agree before ${it} changes.`],
  [() => "Kept for ten years", (it) => `Papers about ${it} are kept for ten years.`],
  [() => "Measured, not guessed", (it) => `Wants ${it} measured and not guessed.`],
]
