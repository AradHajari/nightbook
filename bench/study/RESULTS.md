# Results of the study

Made by `analyse.py` and `tables.py` from `grades.jsonl`, on 27 December 2026. The hypotheses and the rule for the verdict are in
[PREREGISTRATION.md](PREREGISTRATION.md). The study is **exploratory** (power 0.60, [POWER.md](POWER.md)), and its result is **inconclusive**: the size (H2) is
within its limit, and the accuracy (H1) is not shown. "First reader" is Qwen4 35B-A3B, "second reader" is Inkling-2-Mini. Brackets are 95% intervals from
10,000 samples of whole projects. Differences are in points, the conversation minus the other index. "Only one of the two right" counts questions, the conversation
first. Mean tokens are as the program counts them. In the tables by place, the second reader is in parentheses.

The two times say the same word, but not quite the same thing. At 22:00 UTC the conversation is worse than *everything, tool text at most half* by 3.3 points, and that
interval does not contain zero. With all 59 projects it does.

## Complete at 24:00 UTC

59 projects, 1143 answerable questions; second reader 59 projects, 1143 questions; verdict: inconclusive

Accuracy, main set

| Indexed | first reader | conversation minus this | only one of the two right | second reader | conversation minus this | mean tokens |
|---|---|---|---|---|---|---|
| conversation | 37.4% [34.1, 40.6] |  |  | 37.9% |  | 876 |
| everything | 38.1% [34.4, 42.0] | −0.7 [−3.6, +2.1] | 120 : 128 | 35.5% | +2.4 [−0.3, +5.1] | 956 |
| everything, tool text at most half | 39.2% [35.7, 42.7] | −1.8 [−4.4, +0.8] | 96 : 117 | 38.1% | −0.2 [−2.7, +2.4] | 914 |
| conversation + failures | 37.2% [34.0, 40.4] | +0.2 [−1.3, +1.8] | 37 : 35 | 36.8% | +1.1 [−0.2, +2.2] | 889 |
| conversation + headers | 38.1% [34.4, 41.7] | −0.7 [−2.1, +0.7] | 30 : 38 | 37.8% | +0.1 [−1.1, +1.3] | 881 |
| no memory | 0.0% [0.0, 0.0] | +37.4 [+34.1, +40.6] | 427 : 0 | 0.0% | +37.9 [+34.9, +40.9] | 0 |

By where the answer is, first reader (second reader)

|  | questions | conversation | everything | everything, tool text at most half | conversation + failures | conversation + headers | no memory |
|---|---|---|---|---|---|---|---|
| conversation only | 298 | 51.7% (51.0%) | 43.3% (38.3%) | 45.0% (44.3%) | 49.3% (47.6%) | 50.0% (50.0%) | 0.0% (0.0%) |
| more than one | 262 | 59.5% (60.3%) | 56.1% (55.0%) | 58.0% (56.1%) | 59.9% (59.9%) | 61.1% (59.9%) | 0.0% (0.0%) |
| reasoning only | 8 | 25.0% (25.0%) | 12.5% (37.5%) | 12.5% (50.0%) | 25.0% (25.0%) | 25.0% (25.0%) | 0.0% (0.0%) |
| several together | 212 | 27.8% (27.4%) | 25.5% (21.7%) | 25.9% (25.0%) | 27.4% (25.9%) | 29.7% (26.9%) | 0.0% (0.0%) |
| tool text only | 363 | 15.4% (17.4%) | 28.6% (27.3%) | 29.2% (27.3%) | 16.8% (17.9%) | 16.8% (18.5%) | 0.0% (0.0%) |
| not answerable | 32 | 81.2% (71.9%) | 81.2% (87.5%) | 81.2% (78.1%) | 78.1% (71.9%) | 71.9% (78.1%) | 100.0% (100.0%) |
| stress set | 150 | 9.3% (10.0%) | 62.0% (62.0%) | 54.7% (54.7%) | 16.0% (14.7%) | 12.0% (10.0%) | 0.0% (0.0%) |

Size of these projects: the conversation takes 6.1% of everything

## Complete at 22:00 UTC

47 projects, 911 answerable questions; second reader 47 projects, 911 questions; verdict: inconclusive

Accuracy, main set

| Indexed | first reader | conversation minus this | only one of the two right | second reader | conversation minus this | mean tokens |
|---|---|---|---|---|---|---|
| conversation | 35.7% [32.1, 39.2] |  |  | 36.3% |  | 869 |
| everything | 36.8% [32.7, 41.2] | −1.1 [−4.4, +2.1] | 88 : 98 | 34.6% | +1.8 [−1.5, +4.9] | 955 |
| everything, tool text at most half | 39.0% [35.0, 43.1] | −3.3 [−6.2, −0.4] | 67 : 97 | 37.2% | −0.9 [−3.9, +2.1] | 913 |
| conversation + failures | 36.1% [32.5, 39.9] | −0.4 [−2.0, +1.2] | 27 : 31 | 35.6% | +0.8 [−0.7, +2.1] | 883 |
| conversation + headers | 36.5% [32.4, 40.7] | −0.9 [−2.4, +0.8] | 21 : 29 | 36.2% | +0.1 [−1.2, +1.5] | 875 |
| no memory | 0.0% [0.0, 0.0] | +35.7 [+32.1, +39.2] | 325 : 0 | 0.0% | +36.3 [+33.0, +39.7] | 0 |

By where the answer is, first reader (second reader)

|  | questions | conversation | everything | everything, tool text at most half | conversation + failures | conversation + headers | no memory |
|---|---|---|---|---|---|---|---|
| conversation only | 241 | 50.2% (49.4%) | 42.7% (37.3%) | 44.8% (43.1%) | 46.9% (45.6%) | 48.1% (48.5%) | 0.0% (0.0%) |
| more than one | 189 | 59.3% (58.2%) | 56.1% (52.4%) | 59.3% (54.0%) | 61.9% (58.7%) | 60.9% (57.7%) | 0.0% (0.0%) |
| reasoning only | 8 | 25.0% (25.0%) | 12.5% (37.5%) | 12.5% (50.0%) | 25.0% (25.0%) | 25.0% (25.0%) | 0.0% (0.0%) |
| several together | 172 | 25.6% (27.3%) | 24.4% (20.9%) | 26.2% (26.2%) | 26.2% (26.2%) | 28.5% (26.2%) | 0.0% (0.0%) |
| tool text only | 301 | 15.3% (17.6%) | 27.6% (28.9%) | 29.6% (27.9%) | 17.3% (18.6%) | 16.9% (18.9%) | 0.0% (0.0%) |
| not answerable | 24 | 87.5% (70.8%) | 79.2% (83.3%) | 75.0% (75.0%) | 87.5% (70.8%) | 75.0% (75.0%) | 100.0% (100.0%) |
| stress set | 116 | 10.3% (11.2%) | 62.9% (61.2%) | 52.6% (54.3%) | 16.4% (15.5%) | 12.9% (11.2%) | 0.0% (0.0%) |

Size of these projects: the conversation takes 6.5% of everything

Size, all 59 indexed projects

| Index | text, MB | database, MB | share of everything | encrypted on a route, MB | share |
|---|---|---|---|---|---|
| conversation | 47.1 | 161.5 | 6.1% | 13.8 | 9.4% |
| everything | 1129.0 | 2635.5 | 100.0% | 146.4 | 100.0% |
| conversation + failures | 72.2 | 250.9 | 9.5% | 18.4 | 12.6% |
| conversation + headers | 47.8 | 168.6 | 6.4% | 14.1 | 9.7% |

