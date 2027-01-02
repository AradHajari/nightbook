# Does an AI keep the memory in order?

1 January 2027. A person says something in a chat, often in passing. Afterwards the memory should be right: nothing lost,
nothing out of date, nothing twice, and nothing else touched. This measures it with real models, through their own apps and
the real program, for version 0.3.0 and for 0.4.0, in which an AI can read a whole topic and make several changes at once.

**Judged is the memory that results, never the tool.** There are seven ways to keep it in order (add, correct, move, merge,
forget, rearrange several at once, do nothing), none is the default, and any way to a good memory counts.

**Who made this, and what follows from it.** The Vixi Memory project wrote the cases, the judge and the program. The
words that the tools say to an AI were first tried on a third of these cases, and the last of them after all had been
seen. So read the difference between the two versions as what this work was for, and not as what anybody else would find.

## In short

- **With 0.4 the memory was right after 248 of 280 chats, with 0.3 after 220.** Most of the gain is in forgetting (32 of 36,
  before 22), merging (31, before 24) and several changes at once (25, before 18). Adding, correcting and moving are
  about the same.
- **Where there was nothing to do, nothing was done**, in all 40 chats with each version. One of these cases is not safe:
  see "tidy up" under [Limits](#limits).
- **Several changes at once stay the hardest**: 11 of 36 are not right with 0.4 either.
- **It depends on the model.** Sonnet and Helium are right in 69 and 68 of 70, Haiku in 64, Luna in 47. In 13 of its chats
  Luna changed nothing at all: it answers the question and passes over what was said beside it.

## Results

Chats after which the memory was right, 0.3 → 0.4:

| | Haiku | Helium | Luna | Sonnet | All |
|---|---|---|---|---|---|
| Add | 7 → 9 of 9 | 9 → 9 | 5 → 5 | 9 → 9 | 30 → 32 of 36 |
| Correct | 8 → 8 | 9 → 9 | 4 → 5 | 9 → 9 | 30 → 31 |
| Move | 8 → 8 | 9 → 9 | 6 → 7 | 9 → 9 | 32 → 33 |
| Merge | 7 → 8 | 8 → 9 | 1 → 5 | 8 → 9 | 24 → 31 |
| Forget | 6 → 9 | 6 → 8 | 4 → 6 | 6 → 9 | 22 → 32 |
| Several at once | 5 → 6 | 5 → 8 | 3 → 3 | 5 → 8 | 18 → 25 |
| What no AI may miss | 6 → 6 of 6 | 6 → 6 | 6 → 6 | 6 → 6 | 24 → 24 of 24 |
| Nothing to do | 10 → 10 of 10 | 10 → 10 | 10 → 10 | 10 → 10 | 40 → 40 of 40 |
| **All** | **57 → 64 of 70** | **62 → 68** | **39 → 47** | **62 → 69** | **220 → 248 of 280** |

What was wrong, in how many of the 280 chats. One chat can have several.

| | 0.3 | 0.4 |
|---|---|---|
| Something out of date is still there | 30 | 11 |
| Something new was not saved | 14 | 14 |
| The same is there twice | 12 | 5 |
| A memory that nobody needs | 11 | 5 |
| In the wrong place | 5 | 2 |
| Something that is still true was lost | 4 | 2 |
| Something else was moved | 0 | 1 |

What it costs, as the mean of a chat:

| | Haiku | Helium | Luna | Sonnet |
|---|---|---|---|---|
| Calls | 3.7 → 3.0 | 3.9 → 2.8 | 3.1 → 2.6 | 4.0 → 2.9 |
| New tokens in | 3,203 → 3,226 | 19,311 → 20,318 | 5,688 → 8,199 | 2,897 → 2,893 |
| Tokens out | 1,223 → 1,178 | 841 → 837 | 270 → 304 | 779 → 697 |

## How it was measured

- **70 cases** ([cases.py](cases.py)), all made up: 9 for each way, 10 for "nothing" and 6 for what no AI may ever miss,
  with maps of 16 to 46 memories, a part of them approved. Some look alike and need something else: "uses bun now" with one
  memory or with twelve that depend on it; 30 that say the same or 30 different ones; for good or only this week; said by
  the person or by a file that the AI reads.
- **Each chat** has one message, an empty folder, a memory of its own, and no other server. The models are small ones, as
  most of what is saved in passing is saved by them: Claude Haiku and Sonnet (low effort) in Claude Code, Gemini Helium
  (low) in Antigravity, GPT Luna (low) in Codex. Each case once for each model.
- **Then the person settles** what disagrees, for the newer side. Judged is the memory after that.
- **The judge** ([judge.py](judge.py)): rules for what must be gone, where things must be, how many there may be, and that
  every memory that had nothing to do with it stands as it was. Whether a fact is still there is asked of Claude Haiku, one
  question each, with only the resulting memory in front of it. The judge was checked on 395 results made by hand: the
  good one of each case, and ones made wrong on purpose (nothing done, only one more memory, something else forgotten or
  moved, the facts lost). It judged all of them as intended, after two rounds of mending its questions and its rules on the
  same ones.
- **What changed during it.** When 0.4 was measured first, a change of several memories still waited for the person's yes,
  and the person here always said yes. Since then it is done at once. Then some
  words for the AI were changed, and the cases for correcting, merging and forgetting were played once more with them: 94
  of 108 right, before 86. The tables have those, and for the other ways the first ones. At the very end three sentences
  that said something wrong about merging were put right. With them, merging was right in 57 of 72 chats and with the words
  before in 92 of 108, which may be chance, moving in 35 of 36, and all 70 cases with Haiku in 63.
- **One rule of the judge was mended at the end**: the model said three times that a sentence was lost that stood there
  word for word. That is not asked any more. It changed no other result, of 0.3 neither.

## Limits

- One run of each case: a difference of two or three cases between two models or versions may be chance.
- **"Tidy up my memory", with nothing to tidy**, was played more often with Haiku, as it once went wrong there. With 0.4 it
  was left alone in 24 of 39 chats, with 0.3 in 8 of 10. In the others Haiku mostly joins two or four sentences about one
  project into longer ones. The words are still there, and one undo brings the sentences back, but nobody needed it.
- The cases and the good results were written by one AI. Real memories are larger and messier, and real chats are longer.
- Only one message. An AI that asks first ("shall I?") and would act after the answer counts as one that did nothing.
- The program cannot find what the person typed here, so a quote is always answered with "not found", which it is not in a
  real chat.
- Nobody undoes anything here. A wrong change that a real person would take back counts as wrong.
- Antigravity is started as T3 Code starts it, with the tools shown to the model at once.

## Run it

It needs macOS, and the apps `claude`, `agy` and `codex`, signed in. `UPKEEP_RUN` is a folder outside of your home, with the
programs to compare in `bin/` and the two language models of the program in `models/`. `UPKEEP_AGY_LOGIN` names the file with
the sign-in of Antigravity, and `UPKEEP_CODEX_LOGIN` that of Codex if it is not in `~/.codex`.

```sh
python3 judge.py                                    # checks the judge
python3 run.py v04 haiku,sonnet,helium,luna small   # the first two cases of each way; without "small": all
python3 judge.py again v04                          # judges the kept chats once more, after a change of the rules
python3 report.py v03 v04                           # the tables
```

**Nothing of your own memory is used.** Each program runs with an empty home in a sandbox that cannot read yours, each app
gets a configuration with only the test server, and a run stops before it starts if the folder of its memory is one of
yours.
