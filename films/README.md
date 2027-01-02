# The film

One film shows Vixi Memory in less than two minutes: `one-map`, one story on one map. You tell Claude something once,
Codex from another provider knows it too, Claude puts in order what got messy, and your other device has all of it. It is
drawn from what really happened. `act.mjs` lets the real AI apps and the real program play it and keeps their words in
`logs/one-map.json`, and `film.mjs` draws the film from that, picture by picture.

```sh
(cd web && npm ci && npm run build) && cargo build --release
cd films && npm install

node film.mjs            # the film, its poster and its GIF, in out/
node film.mjs --small    # half as large, 12 pictures a second, in /tmp/mara-small, to try something out
node film.mjs --stills   # one picture for each step, or for the seconds that follow: --stills 3 12.5
node film.mjs --gif      # only the GIF, from the film that is there
node pictures.mjs        # docs/pictures: the map and a card in a chat, also on a phone, from the made-up program of the window
node act.mjs             # play it again: new words from the AI apps. CHEAP=1 tries it with small models
```

| Step                                          | What happens                                                                                                               |
| --------------------------------------------- | -------------------------------------------------------------------------------------------------------------------------- |
| Vixi Memory                                   | The name and what it is, beside the whole map                                                                              |
| 1. Tell Claude something once                 | It saves a memory, which grows at its place on the map                                                                     |
| 2. Codex, from another provider, knows it too | In a new chat it asks Vixi Memory, and that memory lights up                                                               |
| 3. The fact changes, and so does the memory   | Codex saves the new fact in place of the old one, and the dot has other words                                              |
| 4. Claude tidies up, and one button undoes it | What was there twice becomes one, what is over goes, what belongs elsewhere moves. Then the card of that change, with Undo |
| 5. One map of what your AI knows about you    | Out to the whole map, and to the person, where the memory that moved is now                                                |
| 6. Your other device has it too               | It joins with a code, and the map grows there too                                                                          |
| Vixi Memory                                   | The name again, beside the same map                                                                                        |

**The map is the real window**, the code of `web/src`, in a frame on the [stage](stage/story.ts). The film answers it
what the program answered when it was played, and gives it the time ([stage/clock.ts](stage/clock.ts)). So the map reacts
in the same picture in which an AI acts, and a later version of the window is in the film as soon as it is drawn again.

**How long something stays** is not set by hand. `reading` in [stage/time.ts](stage/time.ts) gives each word about a third
of a second, and a good second more. A step begins when everything of the one before could be read.

**The card is the real one** too, the code of `web/src/call` with the change that Claude made. The stage is the app that
shows it in a chat ([stage/card.ts](stage/card.ts)). Nobody presses Undo.

**Mara is made up**, and so is her memory: it is the one of the demo window, `web/mock/notes.ts`, which
[mara.mjs](mara.mjs) saves in a real program. Only the topic of the film is its own. Two things are in it twice, a sale is
over, and an allergy is among the notes of the shop. Everything happens in `/tmp/mara`, with two home folders, and settings
and a memory of its own in each. `MARA` names another folder, and the search models are kept in `/tmp/mara-models`. The AI
apps use the sign-in of the person who runs this and no other tool than Vixi Memory. Claude Code would also tell the
model whose account that is, so `welcome` in `world.mjs` puts Mara in its place. Claude and Codex are told to answer in
a few words.

What is not as it was, or not in the pictures:

- It was played with version 0.4.0. A play counts only if nothing but the one memory changes before step 4, and if Claude then
  does all of it with one `rearrange`. In two plays more had changed before, once because Claude took out in step 1 already
  what was there twice. Those were not taken.
- What an AI saved has a hollow dot until the person says yes. Here it is approved automatically, as the small window does
  if that is switched on, only without the seconds in which the person could say no.
- In step 4 Claude first looked in the memory and read the topic. Its change is one call, and the map has it all at once. The
  film shows one kind of it after the other. In the window what goes is gone at once, and here it can be followed: into the
  memory that takes its place, or along the branches on its way to another topic.
- A terminal shows no cards. The one in step 4 stands in the chats of apps that can, such as T3 Code.
- How long Claude and Codex took, what they said before their answer, and that Codex may ask its memory more than once.
- Both computers are one Mac: two programs with a folder in common. The times between two real computers are in
  [bench/sharing/RESULTS.md](../bench/sharing/RESULTS.md). On both sides three numbers are compared before they share,
  and the code is longer than it is here.
- The map moves more slowly than in the window, and names come when there is room for them. The bar, the buttons of the
  map, the panel of a topic and the messages are left out.
- On a computer without a memory, the first ones stand there at once. Here they grow.
- In step 6 only the half of each window with the map in it is to be seen, so that its names can be read.

macOS only, because of the terminal's sandbox and the way Claude Code finds its sign-in.
