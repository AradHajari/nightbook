# Power

Estimated on the development data before any question was written, by `power.py`. All numbers are in `runs/power.json`.

## How often the two indexes disagree

The data are the 476 questions of recall-eval's four coding sets, from 47 projects. Each question is searched twice, once with
only the conversation indexed and once with everything, and the best excerpts are packed into 1,000 tokens as the
program does. No answers were generated. A question counts as right if an excerpt of a message known to hold the answer
is among the packed ones. Search is by words, then the second model; the vectors were left out.

| Conversation against | Only conversation right | Only the other right | Discordance | Difference |
|---|---|---|---|---|
| full | 67 | 22 | 18.7% | +9.5 points |
| full, balanced | 61 | 17 | 16.4% | +9.2 points |

The difference says little about the hypothesis: recall-eval's answers were picked from decisions and reports, which
are conversation. Only the discordance is used. It too may be off, in either direction: a reader can answer from a
message that is not on the list, and can fail on one that is. Between projects, the difference varied no more than
chance would make it (estimated standard deviation 0).

## Chance of passing H1 when the indexes are equal

Projects are drawn, then their questions from the development outcomes, with the winner of each discordant pair decided
by chance. H1 passes if the lower bound of both 95% intervals is above −3 points, with the interval from a bootstrap by
project. 1,500 studies are simulated for each cell. The lower discordances show how much hangs on that number.

| Projects | Answerable each | At 18.7% | At 14.0% | At 9.3% |
|---|---|---|---|---|
| 20 | 12 | 0.21 | 0.24 | 0.36 |
| 20 | 16 | 0.24 | 0.29 | 0.41 |
| 20 | 20 | 0.26 | 0.33 | 0.48 |
| 40 | 12 | 0.30 | 0.43 | 0.57 |
| 40 | 16 | 0.41 | 0.53 | 0.69 |
| 40 | 20 | 0.46 | 0.58 | 0.77 |
| 60 | 12 | 0.42 | 0.55 | 0.72 |
| 60 | 16 | 0.53 | 0.67 | 0.83 |
| 60 | 20 | 0.65 | 0.78 | 0.91 |

## What is fixed

**60 projects, 20 questions asked in each.** These are the most the preregistration allows. If 16 of 20 can be answered,
the power is 53% at the measured discordance, 67% at three quarters of it and 83% at half. So 80% cannot be counted on,
and as the preregistration says for this case, **the result is labelled exploratory**. If the indexes are equal, the
likeliest single outcomes are "supported" and "inconclusive", about evenly.

## For the projects that were left

Simulated on 27 December 2026, before anybody had looked at a difference between conditions (`power.py final 59`). 59 projects are left, with 19
answerable questions each on average. The chance is 0.60 at the measured discordance, 0.75 at three quarters of it and 0.91 at half. The result stays exploratory.
