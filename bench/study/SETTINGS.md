# Settings of the comparison

Written on 27 December 2026, before any reader had answered anything. Models are in MODELS.md, and prompts in `prompts/`.

**Program.** The search is the program's own: `program/study.rs`, with `src/` as merged in commit c9875c3 (main at ee53766). Words and
vectors give 100 candidates each, joined by reciprocal rank (60); the second model reads the best 24; what it scores above −2 may be
shown, and below 1 at best the answer is marked as weak. Passages have up to 700 characters. Both models are those in
`src/model.rs`. If the program changes meanwhile, the study keeps this version. It did change: [program/README.md](program/README.md)
says how to get the old one. 40 of the 59 projects were indexed by four copies of the first model with one thread each instead of one with four (PREREGISTRATION.md,
third amendment and what follows it).

**One memory a project and index.** Questions are asked of their own project's memory only. An index differs from another only in the
text it holds. Kinds are those of `logs.py`.

| Condition | Index holds | Tool text may take |
|---|---|---|
| conversation | person, agent | – |
| full | person, agent, reasoning, tool calls, tool output, text added by programs | all of the room |
| full, balanced | the same | half of the room |
| conversation + failures | person, agent, and the lines of an output that report an error (`parts.py`, up to 2,000 bytes an output) | all |
| conversation + headers | person, agent, and 120 bytes a turn: exit status if not zero, files changed, last command | all |
| none | nothing | – |

A turn is a person's message with everything up to the next one. The error lines are found by a list of words, so some are not failures.
Every piece that is not the person's is read by both models after the first 200 characters of the request it belongs to, as the program
does with the agent's answers.

**Packing.** The layout is the program's: best first while they fit, the best three with the passages around them, then in order of time.
Each excerpt names its kind (user, agent, reasoning, tool call, tool output). The room is 1,000 tokens as the program counts them
(`text::tokens`, an estimate made without a tokenizer). It may count one kind of text better than another, so the tokens that the reader
really got are reported for each condition.

**Reading.** Temperature 0, no thinking, at most 200 tokens. Equal prompts are read once. The first reader reads prompts in groups of
64, the second in groups of 32, sorted by length. A failed call is repeated twice and then counts as wrong.

**Grading.** Blind to reader and condition: all different answers to a question are graded together, in random order. An answer that is only
"I do not know" is graded by rule. The random 20% for the second grader are questions, drawn with seed 20261227, with all their answers. κ
is over the answers that both graded, without those graded by rule.

**Size.** The database file with word index, vectors and metadata, after `optimize` and `VACUUM`, summed over the projects. The size on a shared
route is that of the same records as encrypted segments (`program/sealed.rs`): JSON lines of up to 4 MB, zstd at level 9, age for two readers.

**Statistics.** `analyse.py`: 10,000 samples of whole projects, seed 20261227, percentile intervals. Everything is computed twice, for the 47 projects that were
complete at 22:00 UTC (`runs/ready-2200.json`) and for all 59. The results are in [RESULTS.md](RESULTS.md).
