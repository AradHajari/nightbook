# The window

What `nightbook open` shows: a map of the projects and notes, the lists beside it, and the settings. It is a static
page that only talks to the program that serves it, through [the local API](../docs/API.md).

```sh
npm ci
npm run dev      # with a made-up program behind it; prints the addresses to open
npm run build    # into dist, which the program includes
npm run check    # formatting, types and unit tests
npm run flows    # the main flows, accessibility and speed, in a browser (npx playwright install chromium webkit)
```

The made-up program in `mock/` belongs to Mara, who does not exist. A ticket in the address picks what happens:

|                                      |                                                                                                       |
| ------------------------------------ | ----------------------------------------------------------------------------------------------------- |
| `#ticket=demo`                       | 100 memories, 500 past chats, two computers                                                           |
| `#ticket=137`                        | So many memories: `0` to `5000`                                                                       |
| `#ticket=fresh`                      | The first run, while sessions are being read                                                          |
| `#ticket=pair` and `#ticket=new`     | Adding a computer, from both sides, in two windows                                                    |
| `#ticket=huge`                       | 5,000 memories                                                                                        |
| `#ticket=member` and `stranger`      | Another computer took over, one of three or one from outside                                          |
| `#ticket=odd`                        | What every real memory has sooner or later: a topic with 60 memories, long titles, other scripts      |
| `#ticket=stopped`                    | Sharing stopped after two computers took over, on a computer without git and without the small window |
| `#ticket=troubles`                   | Everything about sharing that can be the matter, all at once                                          |
| `#ticket=empty`, `trouble`, `broken` | Nothing yet, sharing problems, a memory that cannot be read                                           |

`CODES` and `WORDS` in `mock/world.ts` are the codes and the recovery words it accepts. `fresh` is signed in nowhere.

## Inside another app

The build also writes `dist/embedded.html`: the same window as one file, for apps that show it in a frame, such as
T3 Code and Vixi. There it talks to the app with the [MCP Apps](https://github.com/modelcontextprotocol/ext-apps)
protocol, and the app passes everything on to the program. Nothing comes from the network.

- In a chat it is a card: the map, the search, and what was clicked. In fullscreen it is the whole window.
- Where an agent used the memory it is a smaller card with only those memories.
- It can only be read, unless the app says `nightbook: { write: true }` in its `hostContext`.
- Without an answer from the app within a second it talks to the program itself.

After a build, `npm run demo` shows it in a made-up chat at `/host`. `mock/host.html` says what can be added to that
address, such as `/host?theme=light&query=charts`.

## The floating window

`float.html` is a page of its own, small so that it starts quickly: the card that `nightbook float` shows above other
windows. It draws the same branches as the card in a chat. `src/float/line.ts` decides what is worth showing and in
which order, `use-float.ts` when, and `native.ts` is all it can ask of its window. In a browser, open
`/float.html#ticket=demo` and let an agent do something with `POST /api/pretend` and
`{"text": "Uses pnpm.", "place": ["How I work"]}`, as `test/flows/float.test.ts` does.

## Where things are

|                                            |                                                                                                       |
| ------------------------------------------ | ----------------------------------------------------------------------------------------------------- |
| `src/window.tsx`                           | What is on the screen, and the keys that work everywhere                                              |
| `src/nightbook.tsx`                        | What the program knows, and what a person can do with it                                              |
| `src/sky/`                                 | The map. `places.ts` decides where marks stand, `gather.ts` what an open star gathers, `sky.ts` draws |
| `src/list/`, `src/details/`, `src/search/` | Review, notes and sessions, one of them opened, and finding them                                      |
| `src/settings/`, `src/start/`              | Agents, search and computers, and the first run                                                       |
| `src/api/`                                 | The only place that calls the program. `transport.ts` is what the two ways have in common             |
| `src/branch/`                              | A piece of the map: some memories at the tips of the branches of their topics                         |
| `src/call/`, `src/float/`                  | What one call of an agent did: as a card in a chat, and in the floating window                        |
| `src/host/`                                | The app around the window, and what it allows                                                         |
| `embedded.ts`                              | Puts the build into one file                                                                          |

The map draws a frame only when something changed. Places are kept in the browser, so a mark stays where it was.
