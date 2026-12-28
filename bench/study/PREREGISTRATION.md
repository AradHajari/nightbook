# Preregistration: is what was said enough?

Version 2, written before any question below existed and before any answer was generated. Version 1 was reviewed by
two independent models; their objections and what we changed are at the end. Later changes are added there with a date
and a reason, and nothing above is edited.

## Question

A coding agent's log holds the conversation (what the person typed and what the agent answered), the agent's
reasoning, its tool calls and their output. The conversation is a few percent of the bytes. Does a memory that
indexes only the conversation answer a developer's later questions as well as one that indexes everything, when
both may put the same number of tokens in front of the reader?

## What was already known

We had looked at the 676 questions of [recall-eval](https://huggingface.co/datasets/huggingface/recall-eval) before
writing this. There, 471 of the 476 questions about coding sessions have an answer in the conversation, and word
search found as many or more of them when only the conversation was indexed. Those questions were chosen from
decisions and reports, which favours the conversation. They are development data here: used to choose settings and to
estimate power, never to test the hypothesis. No session or project in recall-eval is used below.

## Hypotheses

d(B) is the accuracy with the conversation index minus the accuracy with a full index, on answerable questions, when
the reader gets at most B tokens of memory.

- **H1 (accuracy)**: at B = 1,000, the default of the program, d > −3 percentage points, against *full* and against
  *full, balanced*. Both comparisons must hold.
- **H2 (size)**: over all projects together, the conversation index takes at most 10% of the bytes of the full index:
  database, word index, vectors and metadata, after compaction.

**Supported** if both hold: the lower bound of the 95% interval of d is above −3 points in both comparisons, and the
ratio is at most 10%. **Refuted** if the upper bound of either is below −3 points or the ratio is above 10%. Anything
else is **inconclusive** and will be reported with that word.

Secondary, with simultaneous intervals and no claim attached: B in {250, 500, 2,000, 4,000}, the other conditions, and
unanswerable questions.

## Sessions

Public logs of real coding sessions that contain tool output, from people who published them. Every project with at
least 5 sessions and 200 messages qualifies, up to 60 sessions a project, newest first, at most 60 projects, drawn at
random with seed 20261227 if there are more. At least 20 projects are needed; with fewer, the result is labelled
exploratory. Images and telemetry records are removed from all conditions. The list, with dataset revisions, is
committed before questions are written.

## Questions

1. **Asked blind.** A question writer sees only what a developer would remember: the project's name, the dates, the
   first request of each session, and the names of the files changed. It never sees the rest, and it is not told that
   kinds of text will be compared. It writes 20 questions a project that this developer could plausibly ask an agent
   weeks later. Near-duplicates (same answer sought) are removed before answering.
2. **Answered from the whole log.** A second agent, from another model family, searches the complete log, tool output
   and reasoning included, and writes a reference answer with the exact places that support it, or marks the question
   as not answerable. A third model checks every answer against the quoted places, and every "not answerable" with a
   search of its own. Where they disagree, a fourth decides before any condition is run. Questions still unclear are
   dropped, counted, and listed with their label.
3. **Labelled afterwards**: support is in the conversation only, in tool text only, in reasoning only, in more than one
   of these, or needs several together.

The main set is every answerable question, in natural proportions. Power is simulated from the discordance measured on
the development data, clustered by project, before questions are written; the number of projects and questions is fixed
then, aiming at 80% power when the two are equal. If that cannot be reached, the result is labelled exploratory.

A separate **stress set** has up to 150 questions whose support is only in tool text, written by a writer who is shown
tool output and asked for questions about it. It is reported by itself and never merged into the main result.

## Conditions

Only the kind of text that is indexed changes. Search, fusion, packing, layout, reader and prompts are the same. Notes
and opening the original log are switched off.

| Condition | Indexed |
|---|---|
| conversation | what the person typed and what the agent answered |
| full | everything: conversation, reasoning, tool calls and output |
| full, balanced | everything, but tool text may take at most half of the budget |
| conversation + failures | the conversation and the lines of tool output that report an error |
| conversation + headers | the conversation and up to 120 bytes a turn: files touched, command, exit status |
| none | no memory |

## Reading and grading

Before the first answer is generated we commit: the exact versions of all models, prompts, seeds, search settings, the
tokenizer, the packing rules, the grading rubric, and what happens when a call fails (retried twice, then counted as
wrong in every condition).

The reader is an open-weights model at temperature 0. It gets the question and the packed excerpts and must answer from
them or say that it does not know. A second reader from another family repeats B = 1,000. A grader from a family other
than the reader's, blind to the condition, compares each answer with the reference: correct or not. A second grader
from a third family grades a random 20%; we report agreement (Cohen's κ). If κ < 0.7, both grade everything and a third
decides.

For unanswerable questions, saying so is correct. They are reported separately and are not part of d.

## Analysis

Paired differences, bootstrapped 10,000 times by project, seed 20261227. For the two comparisons of H1, the two-sided 95%
percentile interval of each; both must pass, so no correction is needed. For the secondary budgets, simultaneous
intervals (centred max-t over budgets with the bootstrap's standard errors; a difference that never varies gets its
point value). H2 is one ratio of summed bytes.

We report every budget, every condition, the discordant pairs, the labels, the tokens the reader was billed for, and
the encrypted size on a shared route. No question is removed after grading. Code, questions, references, packed
contexts, answers and grades are published where the licences of the logs allow.

## What this cannot show

Questions are written by a model, not by the developers. A log is one person's way of working. Accuracy on questions is
not usefulness in a task.

## Changes

- 2026-12-27, version 2, before anything was collected. The first version asked for a 2-point margin at five budgets at
  once with 500 questions; at 10% discordance that has intervals of about ±2.8 points before clustering, so it could
  not have been decided. Now one budget is primary, the margin is 3 points, and power is simulated first. *Full,
  balanced* became part of H1, because a full index without a quota is an easy opponent. Unanswerable questions left
  the main result. The question writer now also sees names of changed files, because first requests alone lean towards
  conversation. Disputed references are decided instead of dropped, and recall-eval's projects are excluded.
- 2026-12-27, amendment to version 2, on models only. Before it, the sessions, the power and all 1,200 questions had been
  committed, the reference writer had done 15 of 60 projects, Claude Opus 5.6 had checked those 15 and Gemini Carbon had
  decided the disputes of six. No condition had been run and no reader had answered anything. Reason: the study shares its
  logins with other work, had used up the five-hour limits of two of them that morning, and tests that take many
  tokens are now to run on cheaper models. Changes: the checker is Claude Sonnet 5.6 for all 60 projects, the fourth
  model and the third grader are Gemini Helium instead of Carbon, and the second grader is Claude Sonnet 5.6. The checks and
  decisions already made are made again by the new models. Those of Opus are kept and not used, and how often the two
  checkers agree is reported. This also mends a weakness: the checker had been the model that wrote the questions,
  and is now a third one, as section "Questions" asks.
- 2026-12-27, second amendment, before any reader had answered anything. At this time 46 projects had references, 39 were checked and
  3 complete. (1) **Time.** The study is analysed with the projects whose references, answers and grades are complete at 22:00 UTC on
  27 December. The rule looks at the clock and never at a result, and nobody looks at a difference between conditions before
  then. The first 15 projects were not done in random order: p01 to p12 came in the order of the list, and p17, p30 and p57 as
  a trial on small ones. The other 45 follow a random order drawn before any of them was done (`references.py`). If fewer than 60 are
  complete, power is simulated again for their number and reported. (2) **Budget.** Only B = 1,000, the one budget of H1, is read and
  graded, for all conditions and with both readers. The secondary budgets (250, 500, 2,000, 4,000) are not, because the login that
  grades is shared and its limit does not allow it. So there are no simultaneous intervals. (3) The conditions, the packing and the
  grading are fixed in detail in SETTINGS.md. The result is exploratory in any case.
- 2026-12-27, third amendment, 12:05 Eastern. At this time the first reader had answered for 16 projects and the second for a part of three. Nothing had
  been graded and nobody had looked at a difference between conditions. (1) **Order.** The five largest projects hold two thirds
  of the text and were slower to index than expected, so the clock would have removed mostly large ones. The projects that are not yet indexed
  are now indexed from the largest to the smallest. (2) **Size.** Indexing alone, without readers or grades, may go on until 23:30 UTC. The size of H2 is then summed
  over all projects that are indexed by then, and also reported for the projects of the main result. Accuracy keeps the cut-off of 22:00 UTC.
  (3) Vectors are made by four copies of the same model with one thread each instead of one with four, which takes less than half the
  processor's time. Before it was used, its excerpts were compared with those already made.
- 2026-12-27, correction of the third amendment, 12:48 Eastern. The last sentence of its point (3) is wrong; it is left as it was written. What
  happened: the three largest projects (p31, p40, p44) had started with the new copies at about 12:05, three minutes before the comparison finished
  at 12:08, and only one project (p17) had been compared by then. Its excerpts and sizes were the same, byte for byte. Since then p21 and p26 have
  been compared too, with the same result. p31, p40 and p44 are compared as well, and the result is written below, whichever it is. If any
  excerpt differs, those projects are made again with the first copy.
- 2026-12-27, 13:05 Eastern, result of that comparison. For p31, p40 and p44 it is only a sample, and of vectors instead of excerpts, because
  making the three again would have taken about 17 hours of one processor core. 3,221, 3,231 and 3,210 passages, spread evenly over the full index of each project,
  were read by the model with one thread and with four, in groups of 32 (`examples/threads.rs`). None of the 9,662 vectors differs in any byte. The
  excerpts of these three projects were not compared.
- 2026-12-27, fourth amendment, 13:46 Eastern. 21 projects are indexed and 20 are graded; nobody has looked at a difference between conditions. At the
  measured pace of about 126 passages a second, all that is left would be ready only at about 17:00, too late to be read and graded by 22:00 UTC. The largest project,
  p31, is therefore paused now, and goes on when all others are indexed. It will most likely be missing from the accuracy result, and will be in the size
  result if it is ready by 23:30 UTC. It was chosen for its number of passages alone (about 220,000 left, the most of all), since without it the others can probably be ready.
  So the clock takes the largest project, which is a bias, and the paper says so.
- 2026-12-27, fifth amendment, 13:47 Eastern, before anybody has looked at a difference between conditions. The cut-off for accuracy moves from 22:00 UTC to 24:00 UTC on
  27 December. Reason: at 22:00 UTC the clock alone would have left out the largest project, p31, a bias that can be avoided. p31 is still indexed last. Whatever
  is not complete at 24:00 UTC stays out and is named. The size result stays as in the third amendment, with its limit of 23:30 UTC.
- 2026-12-27, addition to the fifth amendment, 13:48 Eastern. (1) The decision reached this study at 13:47 Eastern. By its logs, 21 of the 59 projects were indexed then, and 20
  were graded: for these, the first grader had graded every answer of both readers in all six conditions. The second grader had only just
  begun. The 21st was still being read. Nobody had looked at a difference between conditions in the answers or the grades, and this is still true. What had been seen is how many
  tokens the conditions pack in three projects, from the test of the indexing program. The first decision, at 12:53 Eastern, had been the opposite: to
  keep the hour and accept fewer projects. (2) As a safeguard the result is given twice: for the projects that are ready at 22:00 UTC, as first
  planned, and for all that are ready at 24:00 UTC. Which are ready at 22:00 UTC is recorded at that time in `runs/ready-2200.json`, before anything is analysed.
  If the two say something different, the paper says so.
- 2026-12-27, 17:34 Eastern, before the analysis is run for the first time. All 59 projects are complete with both readers and all 15,900 grades are made, so the analysis
  runs now and not at 24:00 UTC. Reasons: no project is left to come, so waiting cannot change anything; nobody has looked at a difference between conditions;
  and the rule for the end was about time only. 47 projects were complete at 22:00 UTC; they were written down and committed then (3584998), and both results are given.
  The second grader agrees with the first on 1,235 of 1,339 answers, κ = 0.842, so the grades of the first one count.
