/** What the made-up notes of a very large memory are about, for each project. */
export const SUBJECTS: Record<string, string> = {
  tidemark:
    "buoys, lighthouses, tide tables, currents, wind gusts, wave height, swell, ferry lanes, marinas, moorings, " +
    "shallow water, bridges, locks, night colours, map tiles, zoom levels, routes, waypoints, logbook, sail plan, " +
    "coast guard, radio channels, water temperature, air pressure, fog, storm warnings, crew list, fuel stops, " +
    "season pass, Danish waters, seabed, night sailing, offline search",
  "fernleaf-shop":
    "bulbs, orchids, ferns, pots, soil mix, watering, winter care, gift wrap, discounts, refunds, invoices, parcels, " +
    "pickup points, frost delays, newsletter, order numbers, sizes, bundles, reviews, stock alerts, wholesale, VAT, " +
    "cut flowers, seeds",
  kettle:
    "flags, exit codes, colours in the terminal, retries, log files, dry runs, plugins, Windows, Homebrew, man pages, " +
    "aliases, time limits, parallel tasks, environment files, completions, warnings, folder names, first run",
  "inkwell-press":
    "footnotes, drop caps, reading time, tags, archives, drafts, book covers, quotes, code samples, hyphens, " +
    "page speed, link checks, paper sizes, guest posts, translations, dark pages, book fairs, printers",
  "greenhouse-sensors":
    "soil moisture, humidity, light sensors, solder joints, water pump, vents, mould, seedlings, solar panel, " +
    "deep sleep, spare parts, wiring, enclosure, growth charts, heat mat, rain barrel",
  "recipe-box":
    "sourdough, rye bread, soups, pickles, spices, oven heat, portions, allergies, shopping list, leftovers, " +
    "jam jars, summer cakes, coffee, weekly menu, mushrooms",
  loopstation:
    "drum loops, metronome, latency test, foot pedal, headphones, microphone, fade out, key changes, takes, mixing, " +
    "bass line, choir, sample rate, tempo, tape sounds",
  dotfiles:
    "window rules, git aliases, key bindings, fonts, prompt, clipboard, backups, ssh keys, file search, editor themes, " +
    "startup time, notifications, wallpaper, screen brightness",
  "thesis-figures":
    "axis labels, error bars, legends, colour maps, sources, chapter two, survey data, line widths, captions, " +
    "footers, tables, appendix, page numbers",
  "tidemark-watch":
    "glances, haptics, big digits, cold hands, crown, night mode, wrist gestures, small screens, complications, " +
    "swim lock, morning summary, battery life",
  contour:
    "peaks, ridges, rivers, forest edges, shading, print sizes, heights, footpaths, huts, snow lines, lake depth, " +
    "map folds, grid lines, bog paths, viewpoints",
  scratch: "tiny games, word lists, clocks, sorting, puzzles",
}

/** Sentences that are true of all of them. */
export const SENTENCES: ((subject: string) => string)[] = [
  (subject) => `Questions about ${subject} go to Jonas first.`,
  (subject) => `Tests for ${subject} run every night.`,
  (subject) => `Nothing about ${subject} changes in the last week before a release.`,
  (subject) => `Wants examples for ${subject} with real numbers.`,
  (subject) => `Ideas for ${subject} are collected on paper before anything is built.`,
  (subject) => `The page on ${subject} stays shorter than one screen.`,
  (subject) => `Old work on ${subject} is kept in its own folder.`,
  (subject) => `Names for ${subject} are in English everywhere.`,
  (subject) => `Pictures of ${subject} are drawn by hand and scanned.`,
  (subject) => `Prefers one small change at a time for ${subject}.`,
  (subject) => `Mistakes in ${subject} are written down with the date.`,
  (subject) => `Work on ${subject} starts with a short list of what can go wrong.`,
  (subject) => `Uses the same words for ${subject} in the app and in the help.`,
  (subject) => `Notes on ${subject} are read again at the start of each season.`,
  (subject) => `New ideas about ${subject} wait until Monday.`,
  (subject) => `Anything about ${subject} has to work without a connection.`,
  (subject) => `Likes a drawing with every plan for ${subject}.`,
  (subject) => `Decided that ${subject} can wait until the summer.`,
]
