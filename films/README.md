# The film

One film shows Vixi Memory in a good minute and a half: `one-map`, one story on one map. You tell Claude something once,
Codex from another provider knows it too, and so does your other device. It is drawn from what really happened. `act.mjs`
lets the real AI apps and the real program play it and keeps their words in `logs/one-map.json`, and `film.mjs` draws the
film from that, picture by picture.

```sh
(cd web && npm ci && npm run build) && cargo build --release
cd films && npm install

node film.mjs            # the film, its poster and its GIF, in out/
node film.mjs --small    # half as large, 12 pictures a second, in /tmp/mara-small, to try something out
node film.mjs --stills   # one picture for each step, or for the seconds that follow: --stills 3 12.5
node film.mjs --gif      # only the GIF, from the film that is there
node pictures.mjs        # docs/pictures: the map and a card in a chat, from the made-up program of the window
node act.mjs             # play it again: new words from the AI apps. CHEAP=1 tries it with small models
```

| Step                                          | What happens                                                                   |
| --------------------------------------------- | ------------------------------------------------------------------------------ |
| Vixi Memory                                   | The name and what it is, beside the whole map                                  |
| 1. Tell Claude something once                 | It saves a memory, which grows at its place on the map                         |
| 2. Codex, from another provider, knows it too | In a new chat it asks Vixi Memory, and that memory lights up                   |
| 3. The fact changes, and so does the memory   | Codex saves the new fact in place of the old one, and the dot has other words  |
| 4. A hollow dot waits for your yes            | A click on the dot, a click on Yes, and it is solid                            |
| 5. One map of what your AI knows about you    | Out to the whole map, and into another topic, where the names of memories come |
| 6. Your other device has it too               | It joins with a code, and the map grows there too                              |
| Vixi Memory                                   | The name again, beside the same map                                            |

**The map is the real window**, the code of `web/src`, in a frame on the [stage](stage/story.ts). The film answers it
what the program answered when it was played, and gives it the time ([stage/clock.ts](stage/clock.ts)). So the map reacts
in the same picture in which an AI acts, and a later version of the window is in the film as soon as it is drawn again.

**How long something stays** is not set by hand. `reading` in [stage/time.ts](stage/time.ts) gives each word about a third
of a second, and a good second more. A step begins when everything of the one before could be read.

**Mara is made up**, and so is her memory: it is the one of the demo window, `web/mock/notes.ts`, which
[mara.mjs](mara.mjs) saves in a real program. Everything happens in `/tmp/mara`, with two home folders, and settings and
a memory of its own in each. `MARA` names another folder, and the search models are kept in `/tmp/mara-models`. The AI
apps use the sign-in of the person who runs this and no other tool than Vixi Memory. Claude Code would also tell the
model whose account that is, so `welcome` in `world.mjs` puts Mara in its place. Claude and Codex are told to answer in
a few words.

What is not as it was, or not in the pictures:

- It was played with version 0.2, when the program was called Nightbook. The log has its words as they were. The film shows
  the command to join as it is now, `vixi-memory join vixi-memory1-…`, and the rest is the same under both names.
- How long Claude and Codex took, what they said before their answer, and that Codex asked its memory more than once.
- Both computers are one Mac: two programs with a folder in common. The times between two real computers are in
  [bench/sharing/RESULTS.md](../bench/sharing/RESULTS.md). On both sides three numbers are compared before they share,
  and the code is longer than it is here.
- The map moves more slowly than in the window, and names come when there is room for them. The bar, the buttons of the
  map, the panel of a topic and the messages are left out, and so is what the panel of a memory says about the one before
  it. That panel slides away before it is closed.
- On a computer without a memory, the first ones stand there at once. Here they grow.
- At the end only the half of each window with the map in it is to be seen, so that its names can be read.

macOS only, because of the terminal's sandbox and the way Claude Code finds its sign-in.
