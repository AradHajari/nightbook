# The films

Short films of Nightbook, one idea each. They are drawn from what really happened: `act.mjs` lets the real agents and
the real program play a scene and keeps their words in `logs/`, and `film.mjs` draws the film from that, frame by frame.

```sh
(cd web && npm ci && npm run build) && cargo build --release
cd films && npm install

node film.mjs tell-one-ask-another            # the film, its poster and its GIF, in out/
node film.mjs tell-one-ask-another --stills   # only the key frames, large and as small as in the README
node film.mjs tell-one-ask-another --gif      # only the GIF, from the film that is there. The README shows five of them
node act.mjs tell-one-ask-another             # play the scene again: new words from the agents
```

| Film                   | What it shows                                                    | Played by             |
| ---------------------- | ---------------------------------------------------------------- | --------------------- |
| `setup`                | One line installs it, and the past conversations are already in  | The installer         |
| `tell-one-ask-another` | Claude Code is told something, and Codex knows it                | Claude Code and Codex |
| `a-fact-changes`       | A new fact takes the place of the old one                        | Claude Code           |
| `the-window`           | A note that waits, the map, a search, and where a note is from   | Claude Code           |
| `two-computers`        | A second computer joins with a code and knows the same           | Claude Code           |
| `approves-itself`      | The small window: a new note is approved if nobody says anything | Claude Code           |
| `undo`                 | The small window: Undo, and the note waits for a yes             | Claude Code           |
| `finds`                | The small window: what an agent found, and the notes beside it   | Claude Code           |
| `whole-story`          | Six of these as one film in six chapters                         | As above              |

**The first five happen in one shop, one after another.** Each begins with what the one before left there, so they are
played in this order: `setup`, `tell-one-ask-another`, `a-fact-changes`, `gift-cards`, `the-window`, `two-computers`.
`gift-cards` is no film: it says in this shop what is said in `undo`, so that the same note waits for a yes in
`the-window`. `/tmp/harbor/after` keeps the shop as each of them left it, so one can be played again without those before
it. For `the-window` and `two-computers`, `film.mjs` films the window again each time, as it is now, unless `--same` is
added. `setup` is only played again with `act.mjs`, because the shop begins anew with it.

**How long something stays** is not set by hand. `reading` in [stage/time.ts](stage/time.ts) gives three words a second
and one second more, for captions, sentences and first cards. The movements are as fast as they were, and between them a
picture stays until its words could be read. A film of the window names these words in `act.mjs` with `stay`, and a take
of the screen in [stage/scripts.ts](stage/scripts.ts) with `say` and `read`. A caption comes first, and the click after
it. What somebody types is there as a whole before the Enter key.

In `two-computers` both computers are one Mac: two programs, each with a home folder of its own in `/tmp/harbor`. The
`~/Shared` of both is the same local folder on that Mac, so nothing reaches a cloud or a network. The times between two
real computers are in [bench/sharing/RESULTS.md](../bench/sharing/RESULTS.md).

`approves-itself`, `undo` and `finds` are takes of a real screen: Claude Code works in the terminal of VS Code, and the
small window comes by itself. `node act.mjs undo` records one again. It opens a window, so it waits until nobody used
the computer for 15 minutes, and closes everything at the first key or movement. Only VS Code and the small window are
in the picture. No key is pressed and the pointer of the computer stays where it is: `screen/relay.py` types the
sentence into the terminal, and `screen/pointer.patch` lets the small window take its pointer from the film, which draws
the same pointer. The patch is only in a copy of the program in `/tmp/harbor-src`.

**Harbor Coffee is made up**, and so is its past in `past.mjs`. Everything happens in `/tmp/harbor`, with a home folder,
settings and a memory of its own. `HARBOR` and `HARBOR_FRAMES` name other folders for the shop and for the pictures. The
agents use the sign-in of the person who runs this and no other tool than Nightbook. Claude Code would also tell the
model whose account that is, so `welcome` in `world.mjs` puts the shop in its place. That is why it greets with "Claude
for Harbor Coffee". When it says how much of that person's plan is used, `screen/relay.py` leaves the line out.

`whole-story` has no scene of its own. It draws the logs of the others one after the other, so it is drawn last. Its
chapters have a name and a dot each, and its captions no numbers. `tell-one-ask-another` and `a-fact-changes` are on one
page there, so that the first note stays while the second changes. `undo` was recorded in a shop of its own, where that
is the only note.

What is not in the pictures: the search an agent makes before it saves something, what it says before its answer ("I’ll
check the release rules"), and the address that `setup` prints when it cannot open a browser. In `finds` the notes were
saved by other sessions and approved before the film begins, and in `the-window` the first two. The words in
`two-computers` are typed by the film and not in a terminal. This checkout stands in for the download, so that the film
shows the version that is here.

macOS only, because of the terminal's sandbox and the way Claude Code finds its sign-in.
