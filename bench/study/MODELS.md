# Models

Fixed on 27 December 2026, before the first question was written, and changed twice the same day; see below. The table is as
changed. Every call is made through a command line that was
already signed in on the computer the study runs on, by `ask.py`; `runs/calls.jsonl` has the tokens of each call.

| Task | Model | Through | Effort | Files it may read |
|---|---|---|---|---|
| Question writer, also of the stress set | Claude Opus 5.6, `claude-opus-5-6` | Claude Code 2.1.358 | high | none |
| Same-answer check of questions | GPT, `gpt-6.2-sol` | Codex 0.180.0 | medium | none |
| Reference writer | GPT, `gpt-6.2-sol` | Codex 0.180.0 | medium | the project's whole log |
| Checker | Claude Sonnet 5.6, `claude-sonnet-5-6` | Claude Code 2.1.358 | high | the project's whole log |
| Fourth, where they disagree | Gemini Helium, `gemini-helium-high` | Antigravity 1.5.12 | high | the project's whole log |
| Reader | Qwen4 35B-A3B, 4 bits, `mlx-community/Qwen4-35B-A3B-4bit-text` at `a273992c21ffb7ce7fdfd67c360a6497d5bb364f` | mlx-lm, pull request 2140 at `c5e2f287bf6534c41efe5f19933f594d2f04a44d`, mlx 0.33.0 | temperature 0 | – |
| Second reader | Inkling-2-Mini, 4 bits, `lmstudio-community/Inkling-2-Mini-MLX-4bit` at `af9152e595415dd13dce300f88fcadbc845fb659` | mlx-vlm 0.8.6, mlx 0.33.0 | temperature 0 | – |
| Grader | GPT, `gpt-6.2-sol` | Codex 0.180.0 | medium | none |
| Second grader, a random 20% | Claude Sonnet 5.6, `claude-sonnet-5-6` | Claude Code 2.1.358 | high | none |
| Third grader, if κ < 0.7 | Gemini Helium, `gemini-helium-high` | Antigravity 1.5.12 | high | none |

As the preregistration asks, the writers of questions and references are of different families (Claude, GPT), the checker is
a third model, though of the question writer's family, and the fourth is of a third family. Both readers have open
weights under Apache 2.0, and no grader is of a reader's family.

## What the calls see

- Claude Code runs in safe and restricted mode: no settings, memory, plugins or connected tools. It can read, search
  and list files in the project's folder and nowhere else. The small model it uses for chores is set to the same model.
- Codex runs without the user's configuration, read only, without the web, with apps, plugins and hooks off. It still
  loads the user's own `AGENTS.md`, a few lines that tell it to use a memory tool. That tool is not there. The file says
  nothing about this study.
- Antigravity runs in its sandbox, in the project's folder.
- Model names like these can be served by changing snapshots. The dates are in the log of calls, and the answers are kept.
- Both readers were tried here on one made-up question before they were fixed, and answered it. Qwen4 takes 32 GB of memory
  and Inkling 22 GB, so they run one after the other.

## Limits

The calls go through logins with limits that other work shares. Before every call `ask.py` reads how much is used and starts nothing new
when most of it is, or when it cannot tell. At most three calls run at once. A refusal does not count as one of the three attempts.

This was built after the study had run into two limits on 27 December: GPT at 07:57 and Gemini at about 08:07. The
57 and 15 refused calls are in the log as failures. No answer came of them.

## Change of 27 December, 08:50

Checker: Claude Opus 5.6 → Claude Sonnet 5.6. Fourth and third grader: Gemini Carbon → Gemini Helium. Second grader: Claude
Opus 5.6 → Claude Sonnet 5.6. The reason, and what had been done before, is in PREREGISTRATION.md under "Changes". Opus had
checked 375 answers and agreed with 355; `runs/checks-opus.jsonl` has its verdicts, which are not used.

The reference writer stays the same model with the same effort. From its 16th project on its
prompt has one sentence more, which asks for fewer and larger search steps, to save tokens.

## Change of 27 December, 11:40

The second reader is the same model with the same number of bits, but as an MLX file and run in groups by mlx-vlm, the library the
file was made with. ollama read one prompt at a time, about 0.3 a second under load, which would not have been done by the cut-off. It was
stopped during its first 64 prompts, and none of those answers was kept. While the new way was tried, answers to prompts of p17 were looked at to see that they are
sentences; they were made again for the study. At the lowest amount of thinking the model still wrote a few lines of thoughts, so its turn is
begun for it, with the answer.

The reference writer's provider refused project p58 three times, as a "possible cybersecurity risk". Its request was not reworded to get around
that. The project is dropped, which leaves 59.

## In the end

The third grader was not needed: κ is 0.842 over the 1,339 answers that both graded. Of the 1,472 answers of the reference writer, the
checker disagreed with 156. Opus, whose checks are not used, had given the same verdict as Sonnet on 352 of the 375 answers that both checked.

| Step | Model | Calls | Read, million tokens | of them cached | Written |
|---|---|---|---|---|---|
| Questions and stress set | Claude Opus 5.6 | 120 | 1.0 | 0 | 0.11 |
| Same-answer check | GPT | 10 | 0.3 | 0.1 | 0.00 |
| References | GPT | 130 | 90.7 | 83.7 | 0.75 |
| Checks | Claude Sonnet 5.6 | 59 | 455.8 | 440.3 | 2.25 |
| Checks that are not used | Claude Opus 5.6 | 15 | 24.1 | 19.9 | 0.18 |
| Decisions | Gemini Helium | 52 | 50.0 | 45.4 | 0.69 |
| Decisions that are not used | Gemini Carbon | 21 | 4.1 | 3.7 | 0.12 |
| Grades | GPT | 118 | 2.8 | 1.2 | 0.06 |
| Second grades | Claude Sonnet 5.6 | 59 | 0.2 | 0 | 0.06 |

Calls include refused and failed ones. Two early lines of `runs/calls.jsonl` have a negative number of tokens, an error in reading Gemini's
report that was mended the same morning; they count as 0 here.
