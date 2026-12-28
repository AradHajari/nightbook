// Stands in for the search by meaning: words that belong together in the made-up memory.
const FAMILIES = [
  ["package", "packages", "manager", "npm", "yarn", "pnpm", "install", "dependency"],
  ["terminal", "shell", "ghostty", "console"],
  ["alarm", "anchor", "drift"],
  ["deploy", "release", "releases", "publish", "ship", "ships"],
  ["testers", "beta", "builds", "testing"],
  ["battery", "power", "season"],
  ["payments", "pay", "klarna", "cards", "swish"],
  ["units", "feet", "centimetres", "metres", "knots"],
]

const SMALL = new Set(
  "a an and are do does for how i in is it my of on or the to use uses we what when where which who with".split(
    " ",
  ),
)

export function alike(words: string[]) {
  const meant = words.filter((word) => !SMALL.has(word))
  const family = FAMILIES.filter((words) => words.some((word) => meant.includes(word))).flat()
  return [...new Set([...meant, ...family])]
}
