# What the retrieval lab found

27 December 2026. 676 questions on six public sets of [recall-eval](https://huggingface.co/datasets/huggingface/recall-eval),
and LongMemEval-S as an outside check. It confirmed the choices below and changed one, the gate.

## Build this

| Part | Setting |
|---|---|
| Words | FTS5 `porter unicode61` over whole messages, first 100 |
| Embedder | `hotchpotch/bekko-embedding-v1-a8m`, 384 dimensions |
| Passage | whole lines packed to 700 **characters**, not bytes |
| What both models read | something the agent said: `Q: <first 200 characters of the person's last message>\nA: <passage>`; something the person said: the passage alone |
| Fusion | reciprocal rank, k = 60, words and meaning; a message found by its words credits its closest passage |
| Reranker | **yes**: `hindsight-ai/hs-rerank-1` over the first 24, ranked by its score alone. 16 on slow machines |
| Excerpt | the **whole passage**, not a window of sentences. From a budget of 1000 tokens, the best 3 also bring the passage before and after them |
| Per session | **no limit** |
| Header line | no |

The gate, on the reranker's raw score. The size of the store is not in it, because it made no difference:

```
keep = passages with score >= -2, and the best 3 of those from -6 to -2
if keep is empty: answer "Nothing relevant."
if no score that is shown reaches 1: say "Weak matches: they may not answer this."
without the models: a text is relevant if it holds 0.2 of the question's words by weight, and clearly from 0.4 on
                    weight of a word = (1 + ln(1 + N / (n + 1)))²; pairs of Chinese or Japanese ask for 0.4 of theirs
```

**Why.** At equal tokens the reranker finds more: +0.099 of all questions at 500 tokens and +0.036 (p = .002) at 1000,
nothing clear from 2000 up. That is only true when it reads the question before the answer; on the passage alone the gain at 1000
is +0.006 (p = .73). Given the same text, the much larger bge-reranker-v2-m3 is no better inside a budget. a8m equals a25m once it
has that context, and embeds 2.8 times as fast on a CPU. Sentence windows find the right message more often but cut the
answer off: at 1000 tokens they show 0.11 less of it, and on LongMemEval 0.040 of the
answers are lost (p = .07; at 2000 tokens 0.047, p = .016).

**What to know before trusting it**

- **The best 3 down to -6 are shown too**, since [section 8](#8-the-bar-again). The bar at -2 alone hid 0.17 of the answers of
  LongMemEval. The description of `query` should get one more change: [section 7](#7-the-queries-that-agents-write).
- **The gate is the weak part.** Of the questions about something else 0.67 now bring something back, before 0.20; only 0.04
  without the warning that the matches are weak. Near misses, questions on a known topic whose answer is not there, it hardly
  stops: 0.96 bring something back on the six sets, before 0.80, and 0.59 without the warning.
- **The scale of the score depends on the kind of question.** On the six sets -2 refuses almost nothing that was found.
  On LongMemEval, personal chat with indirect evidence, it refuses 0.10 of what was found, and 0.20 in stores of 1,000
  passages. A hard bar at 1 would refuse 0.27 and 0.41 there. That is why 1 is a label and not a refusal.
- **The neighbours are a trade.** At 1000 tokens they show 0.068 more of the answer and lose the message in 0.022 of the
  questions. On LongMemEval they change nothing.
- Leaving out single passages below -2 saves 109 of 1000 tokens. It costs 0.006 of the gold messages at 1000 tokens
  (p = .13) and 0.018 at 2000 (p < .001).
- The first bars without the models, 0.35 and 0.15 of the idf, were measured on passages. Over the whole messages of the
  program they refused nearly everything in Chinese. The rule above replaced them (`q7.log`, `program_words.log`).
- On swe-chat-pt (36 questions) the reranker loses two questions at 500 tokens and one at 1000.
- "Answer shown" on the coding sets is a proxy (see question 3), on 174 questions. LongMemEval has real answers.

## How to read the tables

Every number comes from a log in [results/](results/); p-values are McNemar's, brackets are paired bootstrap 95% intervals
over questions. *hit@8* and *MRR* count messages, as recall-eval does. *250 … 4000* is the share of questions with a gold
message in the context at that many o200k tokens; every excerpt pays 20 tokens for its label. `+Q` means the question is
read before the answer. `whole` is BM25 over whole messages, `dense` is cosine over passages.

Our words equal those of SQLite in more than 99.7% of cases (`words.log`). To run it again, set `VIXI_MEMORY_LAB` to a folder
with `data/recall-eval` and `data/longmemeval`, install `PyStemmer` next to the
other packages, then run `prep.py`, `prep2.py`, `prep_longmemeval.py`, `q1` … `q8`, and `program.py` for the program itself. `asked.py`, `q9_misses.py` and
`q10_notes.py` also need the queries in `results/`.

## The program itself

The tables further down come from this lab's Python. This is the program that is shipped, on the same questions, with everything it
adds counted in the budget: `cargo run --release --example recall_eval -- FOLDER SET…`. Share of questions with a gold message
among the first 8, MRR, and with a gold message inside 250 / 500 / 1000 / 2000 / 4000 tokens
(`program_faults.log`; *before* is main at cfbf9b5, *now* is after the faults in recall were fixed; quoting and the bar have since
changed them by at most 0.03 in any set, see [section 8](#8-the-bar-again) and `program_bar.log`):

| | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| questions | 240 | 100 | 100 | 100 | 36 | 100 | |
| hit@8, before | 0.671 | 0.960 | 0.980 | 0.820 | 0.889 | 0.780 | 0.850 |
| hit@8, now | 0.671 | 0.960 | 0.980 | 0.830 | 0.889 | 0.780 | 0.852 |
| MRR, now | 0.436 | 0.850 | 0.892 | 0.620 | 0.633 | 0.629 | 0.677 |
| 250, before | 0.338 | 0.800 | 0.320 | 0.320 | 0.639 | 0.550 | 0.494 |
| 250, now | 0.375 | 0.850 | 0.860 | 0.550 | 0.556 | 0.600 | 0.632 |
| 500, before | 0.558 | 0.960 | 0.930 | 0.670 | 0.778 | 0.700 | 0.766 |
| 500, now | 0.562 | 0.960 | 0.960 | 0.690 | 0.861 | 0.720 | 0.792 |
| **1000, before** | 0.600 | 0.960 | 0.970 | 0.760 | 0.889 | 0.750 | 0.821 |
| **1000, now** | 0.613 | 0.960 | 0.970 | 0.780 | 0.889 | 0.780 | 0.832 |
| 2000, now | 0.688 | 0.960 | 0.980 | 0.840 | 0.889 | 0.830 | 0.864 |
| 4000, now | 0.721 | 0.960 | 0.980 | 0.870 | 0.889 | 0.850 | 0.878 |

Over all 676 questions: +0.012 at 1000 tokens (11 better, 3 worse, p = .057), +0.016 at 500 (p = .09), +0.138 at 250 (p < .001).

**Do not read the gain at 250 as more answers.** What does not fit is now cut around its match and not left out, and a cut
message counts here. Counting only passages shown whole, 250 tokens hold 252 of the 676, before 303: the best passage is
now cut to fit where a shorter one behind it used to be shown. At 1000 tokens it is 519 against 520, the same.

**Against the lab** the program finds as much: hit@8 -0.001 (p = 1), MRR -0.006, 1000 tokens +0.006 (p = .61). Only at 4000 tokens
does it hold fewer, -0.040 (p < .001). That is the bar of -2: what scores below is left out, and the same bar costs the
lab's own ranking 0.041 (`program.log`).

**Words alone**, as in the first minutes after installing, before and now: hit@8 0.482 → 0.735 of all 676 questions, and 0.442 → 0.675
inside 1000 tokens. Most of it is Chinese (0.06 → 0.82 and 0.72), which the old bar refused, then Portuguese (0.56 → 0.83) and
English chat (0.80 → 0.96); funes-memory stays at 0.60. The price: questions about something else used to be refused in 0.49 to 0.99 of the cases.
Now 0.04 to 0.52 are, and most of the rest are called weak matches (`program_words.log`).

**LongMemEval-S shows what the bar costs.** An answering session is among the first 5 for 0.764 of the 470 answerable questions; the lab,
which ranks without a bar, has 0.989. The search is not the reason: the program says "Nothing relevant" to 0.223 of them, and has the
session for 0.98 of the others. All answering sessions are there for 0.594 (lab 0.932). It is worst where an answer is spread or
indirect: 0.41 of the questions about time and 0.37 of those about preferences are refused, and 0.01 of those about a fact
that changed. Of the 30 questions without an answer it refuses 0.57. The faults changed none of this. The table in question 6
foresaw it: 0.20 refused at -2 and 0.06 at -5, where 0.77 of the unanswerable pass instead of 0.43. We left the bar alone,
because on the six sets it refuses almost nothing that was found, and one set should not decide.

**Speed**, 30 questions each, median and 95th percentile in milliseconds. The Mac (M5 Max, 18 cores) was also running other
benchmarks and builds, with a load average of 31 to 52 over the last minutes, so a quiet one is faster (`program_speed.log`):

| messages | passages | a question | of it: words | nearest passages | second model | first question after a rest |
|---|---|---|---|---|---|---|
| 1,000 | 1,658 | 236, 303 | 2 | 0.6 | 198 | 2,515 |
| 10,000 | 15,101 | 281, 337 | 10 | 0.8 | 219 | 2,636 |
| 30,000 | 47,092 | 325, 717 | 28 | 1.2 | 215 | 3,118 |

Nearly all of it is the second model, which reads 24 passages whatever the size. Each of four threads now reads a passage of its
own, where four threads used to share each one: under a load of 84 to 118 the median question went from 1,817 and 1,989 ms to
740 and 583 in two turns, and new passages are read at 205 to 217 a second and not 35, with the same scores and 0.15 GB more
memory at the peak.

## 1. Embedder, passage size, context

hit@8 / MRR / gold in the first 24 passages / gold in 1000 tokens. The last column is the mean of the sets.

| setting | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| 700 words only | 0.592/0.346/0.725/0.600 | 0.930/0.564/0.970/0.930 | 0.850/0.407/0.960/0.840 | 0.700/0.361/0.820/0.640 | 0.806/0.475/0.861/0.778 | 0.710/0.391/0.810/0.700 | 0.765/0.424/0.858/0.748 |
| 400 a8m plain whole+dense | 0.583/0.354/0.742/0.629 | 0.980/0.542/0.990/0.980 | 0.950/0.441/0.960/0.960 | 0.710/0.385/0.850/0.720 | 0.806/0.560/0.861/0.861 | 0.670/0.358/0.820/0.730 | 0.783/0.440/0.870/0.813 |
| 400 a8m +Q whole+dense | 0.596/0.348/0.767/0.646 | 0.980/0.614/0.990/0.980 | 0.960/0.517/0.980/0.970 | 0.780/0.417/0.890/0.790 | 0.861/0.598/0.889/0.889 | 0.770/0.463/0.860/0.810 | 0.824/0.493/0.896/0.847 |
| 400 a25m plain whole+dense | 0.613/0.342/0.738/0.650 | 0.960/0.542/0.980/0.980 | 0.960/0.453/0.960/0.960 | 0.740/0.376/0.880/0.770 | 0.806/0.494/0.889/0.861 | 0.670/0.376/0.780/0.690 | 0.791/0.430/0.871/0.819 |
| 400 a25m +Q whole+dense | 0.567/0.327/0.754/0.621 | 0.970/0.621/0.990/0.980 | 0.960/0.507/0.970/0.960 | 0.770/0.410/0.890/0.780 | 0.861/0.596/0.944/0.917 | 0.730/0.465/0.860/0.780 | 0.810/0.487/0.901/0.840 |
| 700 a8m plain whole+dense | 0.633/0.367/0.754/0.608 | 0.970/0.487/0.980/0.980 | 0.960/0.440/0.970/0.950 | 0.730/0.376/0.860/0.650 | 0.806/0.555/0.861/0.806 | 0.650/0.375/0.800/0.640 | 0.791/0.433/0.871/0.772 |
| 700 a8m +Q whole+dense | 0.604/0.366/0.783/0.600 | 0.970/0.572/0.980/0.970 | 0.960/0.496/0.980/0.960 | 0.790/0.404/0.870/0.720 | 0.861/0.641/0.889/0.889 | 0.740/0.451/0.850/0.730 | 0.821/0.488/0.892/0.811 |
| 700 a25m plain whole+dense | 0.625/0.376/0.750/0.604 | 0.970/0.531/0.980/0.970 | 0.970/0.435/0.970/0.950 | 0.760/0.383/0.860/0.720 | 0.861/0.526/0.917/0.889 | 0.680/0.373/0.780/0.660 | 0.811/0.437/0.876/0.799 |
| 700 a25m +Q whole+dense | 0.604/0.362/0.762/0.596 | 0.960/0.584/0.990/0.970 | 0.970/0.485/0.980/0.960 | 0.760/0.399/0.890/0.750 | 0.917/0.606/0.944/0.889 | 0.710/0.445/0.860/0.700 | 0.820/0.480/0.904/0.811 |
| 1200 a8m plain whole+dense | 0.608/0.360/0.758/0.521 | 0.970/0.502/0.980/0.940 | 0.950/0.440/0.980/0.890 | 0.730/0.393/0.860/0.610 | 0.778/0.560/0.889/0.750 | 0.690/0.393/0.780/0.600 | 0.788/0.441/0.875/0.718 |
| 1200 a8m +Q whole+dense | 0.625/0.376/0.771/0.521 | 0.970/0.553/0.980/0.960 | 0.950/0.476/0.980/0.920 | 0.780/0.413/0.850/0.690 | 0.833/0.599/0.889/0.861 | 0.720/0.440/0.870/0.690 | 0.813/0.476/0.890/0.774 |
| 1200 a25m plain whole+dense | 0.621/0.361/0.733/0.517 | 0.950/0.518/0.970/0.940 | 0.950/0.429/0.970/0.910 | 0.760/0.370/0.850/0.610 | 0.861/0.533/0.889/0.861 | 0.690/0.400/0.810/0.630 | 0.805/0.435/0.870/0.745 |
| 1200 a25m +Q whole+dense | 0.613/0.370/0.767/0.529 | 0.970/0.584/0.970/0.940 | 0.960/0.459/0.980/0.910 | 0.760/0.396/0.890/0.650 | 0.917/0.563/0.944/0.889 | 0.750/0.456/0.870/0.700 | 0.828/0.471/0.904/0.770 |

Against a25m with context, at 700 characters:

| setting | hit@8 | MRR | in 24 | 1000 |
|---|---|---|---|---|
| 700 a8m +Q whole+dense | +0.006 [-0.012, +0.025] p=0.644 | +0.005 [-0.011, +0.021] | -0.001 [-0.018, +0.015] p=1.000 | +0.001 [-0.018, +0.021] p=1.000 |
| 700 a25m plain whole+dense | +0.001 [-0.019, +0.021] p=1.000 | -0.028 [-0.043, -0.013] | -0.025 [-0.041, -0.009] p=0.005 | -0.009 [-0.031, +0.012] p=0.504 |
| 700 a8m plain whole+dense | -0.009 [-0.033, +0.016] p=0.556 | -0.036 [-0.056, -0.016] | -0.024 [-0.043, -0.004] p=0.026 | -0.024 [-0.050, +0.003] p=0.097 |

Against a8m with context at 700. 400 wins at 1000 tokens only because its passages are shorter; question 3 shows the price:

| setting | hit@8 | MRR | in 24 | 1000 |
|---|---|---|---|---|
| 400 a8m +Q whole+dense | +0.001 [-0.009, +0.013] p=1.000 | +0.004 [-0.007, +0.016] | +0.000 [-0.012, +0.012] p=1.000 | +0.041 [+0.022, +0.061] p<.001 |
| 1200 a8m +Q whole+dense | +0.000 [-0.015, +0.013] p=1.000 | -0.005 [-0.016, +0.006] | -0.004 [-0.015, +0.004] p=0.549 | -0.047 [-0.067, -0.030] p<.001 |

Fusing BM25 over passages as well is no better, and one closest passage per message ties with ranking all passages (`q1.log`).

CPU speed with ONNX, 4 threads, M5 Max under load (`speed.log`): a8m 407 passages a second at 700 characters, a25m 146.
Reranking 16 / 24 / 32 / 50 passages takes 143 / 206 / 300 / 433 ms. ONNX and PyTorch scores agree (largest difference 0.08).

## 2. The reranker

hit@8 / MRR / gold in 1000 tokens:

| setting | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| no reranker | 0.604/0.366/0.600 | 0.970/0.572/0.970 | 0.960/0.496/0.960 | 0.790/0.404/0.720 | 0.861/0.641/0.889 | 0.740/0.451/0.730 | 0.821/0.488/0.811 |
| hs-rerank-1 24 alone | 0.637/0.407/0.617 | 0.970/0.641/0.970 | 0.980/0.701/0.960 | 0.780/0.485/0.710 | 0.861/0.592/0.861 | 0.760/0.542/0.750 | 0.831/0.561/0.811 |
| hs-rerank-1 +Q 16 alone | 0.658/0.441/0.650 | 0.980/0.870/0.980 | 0.970/0.877/0.970 | 0.800/0.614/0.770 | 0.861/0.629/0.861 | 0.790/0.629/0.800 | 0.843/0.677/0.839 |
| hs-rerank-1 +Q 24 alone | 0.667/0.437/0.650 | 0.980/0.869/0.980 | 0.980/0.899/0.980 | 0.810/0.613/0.770 | 0.861/0.623/0.861 | 0.810/0.649/0.780 | 0.851/0.682/0.837 |
| hs-rerank-1 +Q 24 fused | 0.658/0.416/0.637 | 0.980/0.717/0.980 | 0.980/0.673/0.970 | 0.820/0.513/0.800 | 0.889/0.699/0.889 | 0.800/0.579/0.800 | 0.855/0.600/0.846 |
| hs-rerank-1 +Q 32 alone | 0.679/0.440/0.654 | 0.980/0.881/0.980 | 0.980/0.899/0.980 | 0.830/0.637/0.800 | 0.861/0.618/0.861 | 0.830/0.665/0.810 | 0.860/0.690/0.848 |
| hs-rerank-1 +Q 50 alone | 0.696/0.453/0.662 | 0.980/0.882/0.980 | 0.980/0.901/0.980 | 0.830/0.638/0.790 | 0.889/0.638/0.806 | 0.820/0.669/0.780 | 0.866/0.697/0.833 |
| bge-reranker-v2-m3 24 alone | 0.633/0.400/0.625 | 0.960/0.596/0.950 | 0.960/0.620/0.950 | 0.800/0.501/0.730 | 0.889/0.634/0.889 | 0.770/0.525/0.760 | 0.835/0.546/0.817 |
| bge-reranker-v2-m3 +Q 24 alone | 0.696/0.441/0.667 | 0.980/0.729/0.980 | 0.980/0.834/0.980 | 0.820/0.629/0.790 | 0.889/0.698/0.889 | 0.830/0.646/0.790 | 0.866/0.663/0.849 |

Gold in a token budget, against no reranker:

| setting | 250 | 500 | 1000 | 2000 | 4000 |
|---|---|---|---|---|---|
| hs-rerank-1 24 alone | +0.061 [+0.021, +0.099] p=0.003 | +0.041 [+0.007, +0.075] p=0.020 | +0.006 [-0.019, +0.030] p=0.728 | +0.001 [-0.015, +0.018] p=1.000 | -0.001 [-0.004, +0.000] p=1.000 |
| hs-rerank-1 +Q 16 alone | +0.127 [+0.092, +0.161] p<.001 | +0.089 [+0.058, +0.120] p<.001 | +0.037 [+0.018, +0.056] p<.001 | +0.000 [-0.007, +0.007] p=1.000 | +0.000 [+0.000, +0.000] p=1.000 |
| hs-rerank-1 +Q 24 alone | +0.146 [+0.109, +0.183] p<.001 | +0.099 [+0.067, +0.132] p<.001 | +0.036 [+0.013, +0.058] p=0.002 | +0.013 [+0.000, +0.028] p=0.108 | +0.000 [+0.000, +0.000] p=1.000 |
| hs-rerank-1 +Q 24 fused | +0.090 [+0.062, +0.118] p<.001 | +0.077 [+0.053, +0.102] p<.001 | +0.038 [+0.019, +0.058] p<.001 | +0.009 [+0.000, +0.019] p=0.146 | +0.000 [+0.000, +0.000] p=1.000 |
| hs-rerank-1 +Q 32 alone | +0.160 [+0.120, +0.198] p<.001 | +0.101 [+0.068, +0.135] p<.001 | +0.046 [+0.022, +0.070] p<.001 | +0.015 [+0.000, +0.031] p=0.099 | -0.003 [-0.010, +0.004] p=0.688 |
| hs-rerank-1 +Q 50 alone | +0.179 [+0.138, +0.217] p<.001 | +0.101 [+0.067, +0.136] p<.001 | +0.040 [+0.013, +0.065] p=0.004 | +0.009 [-0.010, +0.028] p=0.451 | -0.004 [-0.016, +0.006] p=0.607 |
| bge-reranker-v2-m3 24 alone | +0.071 [+0.031, +0.111] p<.001 | +0.041 [+0.006, +0.077] p=0.023 | +0.010 [-0.016, +0.037] p=0.510 | -0.001 [-0.019, +0.016] p=1.000 | -0.001 [-0.004, +0.000] p=1.000 |
| bge-reranker-v2-m3 +Q 24 alone | +0.148 [+0.109, +0.186] p<.001 | +0.087 [+0.055, +0.121] p<.001 | +0.047 [+0.022, +0.071] p<.001 | +0.016 [+0.001, +0.033] p=0.061 | +0.000 [+0.000, +0.000] p=1.000 |

The answer shown grows too: with the chosen excerpts +0.074 [+0.020, +0.127] at 1000 tokens (`q3_rerank.log`). Without the
two ShareGPT sets, whose questions stay close to what the person asked, the gain is +0.101 at 500 and +0.044 (p = .006) at 1000.

Leaving out single passages below a bar, against keeping all 24. *used* is tokens of 1000:

| setting | 500 | 1000 | 2000 | used |
|---|---|---|---|---|
| only those above -4 | -0.001 [-0.004, +0.000] p=1.000 | -0.003 [-0.007, +0.000] p=0.500 | -0.012 [-0.021, -0.004] p=0.008 | -57.683 [-68.037, -48.158] |
| only those above -2 | -0.003 [-0.007, +0.000] p=0.500 | -0.006 [-0.012, -0.001] p=0.125 | -0.018 [-0.028, -0.009] p<.001 | -109.272 [-123.934, -95.043] |
| only those above 0 | -0.013 [-0.022, -0.006] p=0.004 | -0.025 [-0.038, -0.015] p<.001 | -0.046 [-0.062, -0.031] p<.001 | -216.950 [-237.649, -196.201] |
| only those above 1 | -0.027 [-0.040, -0.015] p<.001 | -0.047 [-0.064, -0.033] p<.001 | -0.077 [-0.098, -0.058] p<.001 | -293.621 [-316.762, -270.716] |

## 3. Inside a token budget

At 250 / 500 / 1000 / 2000 / 4000 tokens, after reranking. A gold message has an excerpt in the context:

| setting | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| whole messages | 0.167/0.300/0.483/0.604/0.679 | 0.190/0.680/0.950/0.980/0.980 | 0.200/0.750/0.950/0.980/0.980 | 0.290/0.510/0.690/0.800/0.870 | 0.472/0.639/0.750/0.861/0.889 | 0.280/0.530/0.720/0.780/0.850 | 0.266/0.568/0.757/0.834/0.875 |
| passages | 0.358/0.562/0.650/0.742/0.808 | 0.860/0.950/0.980/0.980/0.980 | 0.630/0.930/0.980/0.980/0.980 | 0.400/0.710/0.770/0.850/0.910 | 0.611/0.778/0.861/0.889/0.917 | 0.600/0.700/0.780/0.850/0.870 | 0.577/0.772/0.837/0.882/0.911 |
| passages, neighbours merged | 0.358/0.562/0.650/0.742/0.808 | 0.850/0.960/0.980/0.980/0.980 | 0.630/0.930/0.980/0.980/0.980 | 0.400/0.710/0.770/0.850/0.910 | 0.611/0.778/0.861/0.889/0.917 | 0.600/0.700/0.780/0.850/0.870 | 0.575/0.773/0.837/0.882/0.911 |
| first 3 with both neighbours | 0.338/0.450/0.604/0.708/0.796 | 0.830/0.940/0.980/0.980/0.980 | 0.730/0.900/0.980/0.980/0.980 | 0.520/0.680/0.750/0.830/0.910 | 0.639/0.722/0.833/0.889/0.917 | 0.630/0.710/0.770/0.840/0.870 | 0.614/0.734/0.820/0.871/0.909 |
| passages with both neighbours | 0.342/0.463/0.608/0.662/0.746 | 0.830/0.940/0.970/0.980/0.980 | 0.730/0.900/0.980/0.980/0.980 | 0.530/0.690/0.760/0.830/0.900 | 0.639/0.722/0.833/0.889/0.889 | 0.630/0.720/0.770/0.810/0.860 | 0.617/0.739/0.820/0.859/0.892 |
| half, then up to 1 neighbours a side | 0.221/0.421/0.592/0.667/0.750 | 0.540/0.900/0.970/0.980/0.980 | 0.240/0.720/0.980/0.980/0.980 | 0.250/0.560/0.740/0.820/0.890 | 0.528/0.694/0.861/0.889/0.889 | 0.300/0.680/0.770/0.820/0.860 | 0.346/0.663/0.819/0.859/0.891 |
| passages, 1 per session | 0.333/0.400/0.425/0.442/0.450 | 0.780/0.780/0.780/0.780/0.780 | 0.620/0.840/0.840/0.840/0.840 | 0.350/0.520/0.540/0.560/0.560 | 0.472/0.528/0.528/0.528/0.528 | 0.570/0.610/0.620/0.620/0.640 | 0.521/0.613/0.622/0.628/0.633 |
| passages, 3 per session | 0.358/0.542/0.608/0.662/0.696 | 0.860/0.930/0.940/0.940/0.940 | 0.630/0.930/0.950/0.950/0.950 | 0.400/0.700/0.750/0.780/0.790 | 0.611/0.750/0.833/0.833/0.833 | 0.600/0.700/0.760/0.800/0.810 | 0.577/0.759/0.807/0.828/0.837 |
| passages, 5 per session | 0.358/0.562/0.637/0.704/0.733 | 0.860/0.950/0.980/0.980/0.980 | 0.630/0.930/0.980/0.980/0.980 | 0.400/0.700/0.760/0.810/0.840 | 0.611/0.778/0.861/0.889/0.889 | 0.600/0.700/0.770/0.820/0.830 | 0.577/0.770/0.831/0.864/0.875 |
| 1 by overlap | 0.604/0.688/0.746/0.825/0.846 | 0.980/0.980/0.980/0.980/0.980 | 0.970/0.980/0.980/0.980/0.980 | 0.740/0.790/0.870/0.910/0.910 | 0.750/0.861/0.889/0.917/0.944 | 0.780/0.830/0.850/0.870/0.880 | 0.804/0.855/0.886/0.914/0.923 |
| 3 by overlap | 0.450/0.613/0.688/0.762/0.838 | 0.930/0.980/0.980/0.980/0.980 | 0.930/0.970/0.980/0.980/0.980 | 0.600/0.750/0.810/0.890/0.910 | 0.722/0.833/0.861/0.889/0.944 | 0.700/0.780/0.840/0.860/0.880 | 0.722/0.821/0.860/0.894/0.922 |
| 3 by embedding | 0.454/0.613/0.692/0.762/0.838 | 0.950/0.980/0.980/0.980/0.980 | 0.940/0.970/0.980/0.980/0.980 | 0.600/0.760/0.820/0.890/0.910 | 0.722/0.833/0.861/0.889/0.944 | 0.700/0.770/0.840/0.870/0.880 | 0.728/0.821/0.862/0.895/0.922 |
| 3 by cross-encoder | 0.442/0.608/0.688/0.758/0.838 | 0.930/0.980/0.980/0.980/0.980 | 0.920/0.970/0.980/0.980/0.980 | 0.610/0.750/0.810/0.890/0.910 | 0.722/0.833/0.861/0.889/0.944 | 0.700/0.770/0.840/0.860/0.880 | 0.721/0.819/0.860/0.893/0.922 |

The largest share of one gold message's text that is shown:

| setting | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| whole messages | 0.167/0.300/0.483/0.604/0.679 | 0.190/0.680/0.950/0.980/0.980 | 0.200/0.750/0.950/0.980/0.980 | 0.290/0.510/0.690/0.800/0.870 | 0.472/0.639/0.750/0.861/0.889 | 0.280/0.530/0.720/0.780/0.850 | 0.266/0.568/0.757/0.834/0.875 |
| passages | 0.158/0.267/0.333/0.384/0.440 | 0.410/0.651/0.778/0.798/0.903 | 0.345/0.756/0.888/0.900/0.918 | 0.298/0.539/0.627/0.709/0.778 | 0.395/0.551/0.688/0.725/0.807 | 0.375/0.501/0.598/0.653/0.708 | 0.330/0.544/0.652/0.695/0.759 |
| passages, neighbours merged | 0.160/0.268/0.333/0.384/0.441 | 0.415/0.667/0.783/0.798/0.908 | 0.345/0.762/0.893/0.900/0.920 | 0.298/0.539/0.627/0.709/0.779 | 0.395/0.551/0.688/0.725/0.807 | 0.376/0.509/0.604/0.653/0.715 | 0.332/0.550/0.655/0.695/0.762 |
| first 3 with both neighbours | 0.146/0.282/0.417/0.493/0.544 | 0.454/0.796/0.916/0.933/0.948 | 0.367/0.814/0.943/0.956/0.962 | 0.323/0.551/0.708/0.784/0.851 | 0.423/0.586/0.728/0.773/0.842 | 0.384/0.593/0.695/0.751/0.791 | 0.350/0.604/0.735/0.781/0.823 |
| passages with both neighbours | 0.148/0.284/0.428/0.510/0.583 | 0.454/0.796/0.916/0.936/0.936 | 0.367/0.814/0.943/0.964/0.964 | 0.324/0.552/0.703/0.786/0.864 | 0.384/0.572/0.736/0.812/0.814 | 0.379/0.594/0.704/0.755/0.811 | 0.343/0.602/0.738/0.794/0.829 |
| half, then up to 1 neighbours a side | 0.132/0.276/0.416/0.509/0.581 | 0.219/0.755/0.907/0.936/0.938 | 0.076/0.557/0.935/0.964/0.964 | 0.191/0.453/0.676/0.776/0.845 | 0.482/0.565/0.756/0.788/0.814 | 0.228/0.556/0.695/0.752/0.813 | 0.221/0.527/0.731/0.787/0.826 |
| passages, 1 per session | 0.132/0.157/0.163/0.169/0.174 | 0.352/0.352/0.352/0.352/0.352 | 0.335/0.560/0.560/0.560/0.560 | 0.255/0.372/0.392/0.409/0.409 | 0.280/0.299/0.342/0.342/0.342 | 0.336/0.362/0.370/0.370/0.377 | 0.282/0.350/0.363/0.367/0.369 |
| passages, 3 per session | 0.158/0.247/0.276/0.296/0.316 | 0.410/0.617/0.639/0.639/0.664 | 0.345/0.756/0.842/0.842/0.848 | 0.298/0.529/0.587/0.613/0.622 | 0.372/0.475/0.561/0.570/0.570 | 0.375/0.491/0.550/0.575/0.595 | 0.326/0.519/0.576/0.589/0.603 |
| passages, 5 per session | 0.158/0.267/0.317/0.339/0.365 | 0.410/0.651/0.742/0.742/0.790 | 0.345/0.756/0.888/0.895/0.906 | 0.298/0.529/0.617/0.665/0.694 | 0.395/0.551/0.688/0.725/0.752 | 0.375/0.501/0.596/0.632/0.670 | 0.330/0.543/0.641/0.666/0.696 |
| 1 by overlap | 0.097/0.119/0.155/0.184/0.212 | 0.185/0.195/0.197/0.242/0.242 | 0.138/0.143/0.144/0.159/0.159 | 0.168/0.192/0.227/0.275/0.295 | 0.224/0.304/0.339/0.437/0.451 | 0.142/0.178/0.210/0.227/0.232 | 0.159/0.189/0.212/0.254/0.265 |
| 3 by overlap | 0.125/0.211/0.252/0.300/0.367 | 0.325/0.424/0.448/0.472/0.551 | 0.310/0.355/0.359/0.363/0.390 | 0.262/0.369/0.448/0.494/0.560 | 0.449/0.571/0.632/0.642/0.731 | 0.257/0.323/0.375/0.403/0.447 | 0.288/0.375/0.419/0.445/0.508 |
| 3 by embedding | 0.135/0.213/0.256/0.298/0.368 | 0.329/0.419/0.436/0.474/0.537 | 0.313/0.356/0.361/0.364/0.392 | 0.255/0.365/0.440/0.481/0.547 | 0.422/0.582/0.634/0.642/0.726 | 0.256/0.319/0.365/0.403/0.443 | 0.285/0.376/0.415/0.444/0.502 |
| 3 by cross-encoder | 0.127/0.215/0.250/0.293/0.367 | 0.331/0.422/0.442/0.472/0.546 | 0.308/0.353/0.357/0.360/0.389 | 0.268/0.371/0.448/0.495/0.559 | 0.447/0.572/0.628/0.632/0.715 | 0.261/0.322/0.373/0.405/0.449 | 0.290/0.376/0.416/0.443/0.504 |

The answer that is shown. The sets do not mark the answer. Where several messages state it, we take the rare words they
share that are not in the question, and count how many are in the excerpts of gold messages. 174 questions:

| setting | funes-memory | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|
| whole messages | 0.135/0.268/0.494/0.659/0.761 | 0.332/0.463/0.691/0.778/0.904 | 0.354/0.432/0.568/0.764/0.898 | 0.376/0.613/0.677/0.774/0.891 | 0.299/0.444/0.608/0.744/0.863 |
| passages | 0.157/0.313/0.399/0.464/0.534 | 0.381/0.544/0.611/0.685/0.783 | 0.375/0.473/0.599/0.679/0.737 | 0.461/0.586/0.665/0.717/0.811 | 0.344/0.479/0.568/0.636/0.716 |
| passages, neighbours merged | 0.157/0.313/0.399/0.464/0.534 | 0.381/0.544/0.611/0.685/0.784 | 0.375/0.473/0.599/0.679/0.737 | 0.461/0.592/0.665/0.717/0.811 | 0.344/0.480/0.568/0.636/0.717 |
| first 3 with both neighbours | 0.150/0.318/0.496/0.573/0.657 | 0.409/0.564/0.709/0.800/0.870 | 0.375/0.427/0.580/0.736/0.768 | 0.465/0.656/0.671/0.741/0.826 | 0.350/0.491/0.614/0.712/0.780 |
| passages with both neighbours | 0.150/0.321/0.503/0.579/0.687 | 0.409/0.564/0.714/0.803/0.882 | 0.379/0.427/0.583/0.750/0.781 | 0.465/0.656/0.671/0.787/0.854 | 0.351/0.492/0.618/0.730/0.801 |
| half, then up to 1 neighbours a side | 0.082/0.262/0.477/0.573/0.677 | 0.184/0.487/0.715/0.797/0.865 | 0.232/0.451/0.630/0.712/0.781 | 0.275/0.580/0.671/0.775/0.854 | 0.194/0.445/0.624/0.714/0.794 |
| passages, 1 per session | 0.153/0.202/0.226/0.227/0.232 | 0.281/0.361/0.383/0.411/0.411 | 0.259/0.267/0.272/0.272/0.272 | 0.432/0.462/0.494/0.494/0.494 | 0.281/0.323/0.344/0.351/0.352 |
| passages, 3 per session | 0.157/0.313/0.376/0.394/0.404 | 0.381/0.544/0.574/0.641/0.666 | 0.375/0.423/0.519/0.540/0.540 | 0.461/0.586/0.622/0.650/0.682 | 0.344/0.466/0.523/0.556/0.573 |
| passages, 5 per session | 0.157/0.313/0.386/0.434/0.461 | 0.381/0.544/0.611/0.681/0.742 | 0.375/0.473/0.597/0.676/0.724 | 0.461/0.586/0.660/0.708/0.787 | 0.344/0.479/0.563/0.625/0.678 |
| 1 by overlap | 0.148/0.179/0.227/0.279/0.343 | 0.232/0.299/0.336/0.410/0.435 | 0.193/0.284/0.300/0.346/0.382 | 0.189/0.227/0.255/0.288/0.298 | 0.190/0.248/0.280/0.331/0.364 |
| 3 by overlap | 0.155/0.250/0.318/0.373/0.480 | 0.305/0.417/0.487/0.571/0.655 | 0.350/0.492/0.550/0.591/0.652 | 0.305/0.380/0.448/0.466/0.538 | 0.279/0.385/0.451/0.500/0.581 |
| 3 by embedding | 0.173/0.244/0.315/0.367/0.470 | 0.314/0.437/0.485/0.569/0.665 | 0.291/0.483/0.564/0.612/0.663 | 0.331/0.401/0.466/0.492/0.555 | 0.277/0.392/0.458/0.510/0.588 |
| 3 by cross-encoder | 0.149/0.247/0.308/0.362/0.460 | 0.328/0.423/0.490/0.570/0.662 | 0.350/0.464/0.550/0.569/0.643 | 0.312/0.368/0.436/0.454/0.525 | 0.285/0.376/0.446/0.489/0.572 |

The same against plain passages:

| setting | words 250 | words 500 | words 1000 | words 2000 | words 4000 |
|---|---|---|---|---|---|
| whole messages | -0.040 [-0.089, +0.008] | -0.041 [-0.091, +0.010] | +0.062 [+0.004, +0.119] | +0.131 [+0.079, +0.181] | +0.165 [+0.115, +0.216] |
| passages, neighbours merged | +0.000 [+0.000, +0.000] | +0.001 [+0.000, +0.003] | +0.000 [+0.000, +0.000] | +0.000 [+0.000, +0.000] | +0.000 [+0.000, +0.001] |
| first 3 with both neighbours | +0.005 [-0.014, +0.021] | +0.015 [-0.023, +0.051] | +0.068 [+0.031, +0.103] | +0.089 [+0.053, +0.125] | +0.084 [+0.052, +0.115] |
| passages with both neighbours | +0.005 [-0.013, +0.022] | +0.016 [-0.021, +0.053] | +0.073 [+0.037, +0.108] | +0.103 [+0.064, +0.139] | +0.106 [+0.071, +0.141] |
| half, then up to 1 neighbours a side | -0.135 [-0.190, -0.081] | -0.041 [-0.087, +0.004] | +0.067 [+0.030, +0.105] | +0.092 [+0.053, +0.129] | +0.097 [+0.063, +0.132] |
| passages, 1 per session | -0.047 [-0.078, -0.018] | -0.143 [-0.187, -0.104] | -0.205 [-0.256, -0.155] | -0.264 [-0.319, -0.212] | -0.342 [-0.401, -0.287] |
| passages, 3 per session | +0.000 [+0.000, +0.000] | -0.006 [-0.017, +0.000] | -0.037 [-0.062, -0.014] | -0.071 [-0.103, -0.041] | -0.134 [-0.173, -0.098] |
| passages, 5 per session | +0.000 [+0.000, +0.000] | +0.000 [+0.000, +0.000] | -0.007 [-0.015, -0.001] | -0.017 [-0.033, -0.003] | -0.049 [-0.074, -0.027] |
| 1 by overlap | -0.113 [-0.164, -0.064] | -0.209 [-0.258, -0.161] | -0.256 [-0.309, -0.204] | -0.269 [-0.322, -0.216] | -0.309 [-0.360, -0.258] |
| 3 by overlap | -0.052 [-0.095, -0.011] | -0.096 [-0.137, -0.056] | -0.113 [-0.149, -0.077] | -0.125 [-0.161, -0.090] | -0.116 [-0.156, -0.077] |
| 3 by embedding | -0.044 [-0.088, -0.001] | -0.090 [-0.128, -0.054] | -0.110 [-0.145, -0.075] | -0.122 [-0.157, -0.086] | -0.114 [-0.151, -0.076] |
| 3 by cross-encoder | -0.047 [-0.090, -0.006] | -0.101 [-0.141, -0.063] | -0.119 [-0.154, -0.083] | -0.135 [-0.172, -0.100] | -0.127 [-0.166, -0.088] |

Which way of choosing the window makes no difference; the window itself is the mistake. Passage sizes, gold message:

| setting | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| 400, passages | 0.392/0.571/0.662/0.754/0.838 | 0.930/0.960/0.990/0.990/0.990 | 0.900/0.950/0.970/0.980/0.990 | 0.610/0.730/0.810/0.890/0.910 | 0.722/0.833/0.917/0.889/0.889 | 0.720/0.780/0.850/0.860/0.870 | 0.712/0.804/0.867/0.894/0.914 |
| 400, first 3 with both neighbours | 0.350/0.450/0.637/0.733/0.833 | 0.890/0.960/0.990/0.990/0.990 | 0.880/0.940/0.970/0.980/0.990 | 0.600/0.710/0.800/0.890/0.910 | 0.694/0.750/0.889/0.889/0.889 | 0.640/0.760/0.830/0.860/0.870 | 0.676/0.762/0.853/0.890/0.914 |
| 700, passages | 0.358/0.562/0.650/0.742/0.808 | 0.860/0.950/0.980/0.980/0.980 | 0.630/0.930/0.980/0.980/0.980 | 0.400/0.710/0.770/0.850/0.910 | 0.611/0.778/0.861/0.889/0.917 | 0.600/0.700/0.780/0.850/0.870 | 0.577/0.772/0.837/0.882/0.911 |
| 700, first 3 with both neighbours | 0.338/0.450/0.604/0.708/0.796 | 0.830/0.940/0.980/0.980/0.980 | 0.730/0.900/0.980/0.980/0.980 | 0.520/0.680/0.750/0.830/0.910 | 0.639/0.722/0.833/0.889/0.917 | 0.630/0.710/0.770/0.840/0.870 | 0.614/0.734/0.820/0.871/0.909 |
| 1200, passages | 0.229/0.500/0.629/0.708/0.771 | 0.540/0.920/0.980/0.980/0.980 | 0.350/0.820/0.960/0.970/0.980 | 0.330/0.600/0.730/0.810/0.890 | 0.500/0.722/0.778/0.889/0.917 | 0.410/0.710/0.780/0.860/0.870 | 0.393/0.712/0.809/0.870/0.901 |
| 1200, first 3 with both neighbours | 0.304/0.479/0.575/0.679/0.762 | 0.660/0.910/0.970/0.980/0.980 | 0.350/0.840/0.950/0.970/0.980 | 0.360/0.630/0.740/0.810/0.880 | 0.500/0.694/0.722/0.889/0.917 | 0.560/0.730/0.760/0.850/0.870 | 0.456/0.714/0.786/0.863/0.898 |

and answer shown:

| setting | funes-memory | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|
| 400, passages | 0.110/0.214/0.281/0.327/0.445 | 0.370/0.508/0.637/0.687/0.785 | 0.305/0.509/0.513/0.565/0.740 | 0.345/0.454/0.535/0.556/0.695 | 0.283/0.421/0.491/0.534/0.666 |
| 400, first 3 with both neighbours | 0.115/0.223/0.368/0.419/0.496 | 0.339/0.573/0.664/0.757/0.815 | 0.421/0.537/0.676/0.718/0.785 | 0.416/0.647/0.722/0.734/0.796 | 0.323/0.495/0.608/0.657/0.723 |
| 700, passages | 0.157/0.313/0.399/0.464/0.534 | 0.381/0.544/0.611/0.685/0.783 | 0.375/0.473/0.599/0.679/0.737 | 0.461/0.586/0.665/0.717/0.811 | 0.344/0.479/0.568/0.636/0.716 |
| 700, first 3 with both neighbours | 0.150/0.318/0.496/0.573/0.657 | 0.409/0.564/0.709/0.800/0.870 | 0.375/0.427/0.580/0.736/0.768 | 0.465/0.656/0.671/0.741/0.826 | 0.350/0.491/0.614/0.712/0.780 |
| 1200, passages | 0.135/0.315/0.405/0.543/0.596 | 0.318/0.492/0.671/0.750/0.850 | 0.310/0.521/0.555/0.739/0.764 | 0.415/0.566/0.711/0.827/0.865 | 0.295/0.474/0.585/0.715/0.769 |
| 1200, first 3 with both neighbours | 0.140/0.363/0.475/0.606/0.707 | 0.340/0.513/0.696/0.787/0.865 | 0.261/0.468/0.547/0.799/0.800 | 0.459/0.588/0.708/0.880/0.912 | 0.300/0.483/0.606/0.768/0.821 |

400 finds a little more and shows less, 1200 the reverse. 700 stays.

## 4. A header line

At most 120 bytes: last non-zero exit code, files touched, commands run. hit@8 / MRR / gold in 1000 tokens. The ShareGPT
sets have no tool calls.

| setting | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | mean |
|---|---|---|---|---|---|---|---|
| no header, whole | 0.592/0.346/0.588 | 0.930/0.564/0.940 | 0.850/0.407/0.830 | 0.700/0.361/0.640 | 0.806/0.475/0.806 | 0.710/0.391/0.690 | 0.765/0.424/0.749 |
| header per turn, whole | 0.613/0.351/0.600 | 0.930/0.564/0.940 | 0.850/0.407/0.830 | 0.720/0.366/0.640 | 0.778/0.487/0.806 | 0.710/0.430/0.730 | 0.767/0.434/0.758 |
| header per message, whole | 0.600/0.345/0.579 | 0.930/0.564/0.940 | 0.850/0.407/0.830 | 0.730/0.373/0.660 | 0.778/0.460/0.806 | 0.730/0.421/0.730 | 0.770/0.428/0.757 |
| no header, whole+dense | 0.604/0.366/0.600 | 0.970/0.572/0.970 | 0.960/0.496/0.960 | 0.790/0.404/0.720 | 0.861/0.641/0.889 | 0.740/0.451/0.730 | 0.821/0.488/0.811 |
| header per turn, whole+dense | 0.608/0.364/0.596 | 0.970/0.572/0.970 | 0.960/0.496/0.960 | 0.770/0.403/0.720 | 0.833/0.647/0.889 | 0.740/0.466/0.750 | 0.814/0.491/0.814 |
| header per message, whole+dense | 0.600/0.365/0.579 | 0.970/0.572/0.970 | 0.960/0.496/0.960 | 0.780/0.401/0.740 | 0.861/0.624/0.889 | 0.730/0.451/0.740 | 0.817/0.485/0.813 |

Against no header:

| setting | hit@8 | MRR | 1000 |
|---|---|---|---|
| header per turn, whole+dense | -0.003 [-0.016, +0.010] p=0.824 | +0.002 [-0.006, +0.010] | +0.001 [-0.015, +0.018] p=1.000 |
| header per message, whole+dense | -0.004 [-0.016, +0.007] p=0.629 | -0.001 [-0.010, +0.007] | -0.003 [-0.018, +0.012] p=0.851 |

## 5. "Nothing relevant"

*removed*: the set's own questions with the answering sessions hidden. *foreign*: questions of other sets in the same
language; Portuguese has no second set. Stores grow from the set's own sessions, then with filler from other sets.
LongMemEval starts at 23,560 passages, not 10,000. ROC AUC against questions whose gold is in the first 24:

| | store | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | longmemeval | mean |
|---|---|---|---|---|---|---|---|---|---|
| reranker | 10k | 0.76 | 0.98 | 0.98 | 0.95 | 0.88 | 0.92 | 0.80 | 0.90 |
| reranker | 30k | 0.76 | 0.98 | 0.98 | 0.92 | 0.88 | 0.88 | 0.79 | 0.89 |
| reranker | 100k | 0.76 | 0.97 | 0.98 | 0.89 | 0.89 | 0.88 | 0.74 | 0.87 |
| cosine | 10k | 0.70 | 0.98 | 0.97 | 0.87 | 0.79 | 0.83 | 0.75 | 0.84 |
| cosine | 30k | 0.70 | 0.98 | 0.97 | 0.83 | 0.78 | 0.78 | 0.74 | 0.82 |
| cosine | 100k | 0.69 | 0.97 | 0.97 | 0.81 | 0.79 | 0.78 | 0.68 | 0.81 |
| words | 10k | 0.66 | 0.92 | 0.89 | 0.87 | 0.66 | 0.79 | 0.70 | 0.78 |
| words | 30k | 0.68 | 0.92 | 0.88 | 0.82 | 0.67 | 0.78 | 0.69 | 0.78 |
| words | 100k | 0.68 | 0.91 | 0.87 | 0.81 | 0.66 | 0.79 | 0.63 | 0.76 |
| logistic | 10k | 0.77 | 0.98 | 0.98 | 0.95 | 0.88 | 0.92 | 0.81 | 0.90 |
| logistic | 30k | 0.77 | 0.98 | 0.98 | 0.92 | 0.89 | 0.89 | 0.79 | 0.89 |
| logistic | 100k | 0.77 | 0.97 | 0.98 | 0.89 | 0.90 | 0.89 | 0.74 | 0.88 |

| | store | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | longmemeval | mean |
|---|---|---|---|---|---|---|---|---|---|
| reranker | 10k | 0.99 | 1.00 | 1.00 | 1.00 | - | 1.00 | 1.00 | 1.00 |
| reranker | 30k | 0.99 | 1.00 | 1.00 | 1.00 | - | 0.99 | 1.00 | 1.00 |
| reranker | 100k | 0.99 | 1.00 | 1.00 | 1.00 | - | 0.99 | 0.99 | 1.00 |
| cosine | 10k | 0.97 | 1.00 | 1.00 | 0.99 | - | 0.99 | 0.99 | 0.99 |
| cosine | 30k | 0.96 | 1.00 | 1.00 | 0.99 | - | 0.99 | 0.99 | 0.99 |
| cosine | 100k | 0.96 | 1.00 | 0.99 | 0.98 | - | 0.99 | 0.99 | 0.99 |
| words | 10k | 0.98 | 0.98 | 0.97 | 0.93 | - | 0.90 | 0.99 | 0.96 |
| words | 30k | 0.96 | 0.98 | 0.95 | 0.91 | - | 0.89 | 0.99 | 0.95 |
| words | 100k | 0.96 | 0.98 | 0.95 | 0.91 | - | 0.91 | 0.99 | 0.95 |
| logistic | 10k | 0.99 | 1.00 | 1.00 | 1.00 | - | 1.00 | 1.00 | 1.00 |
| logistic | 30k | 0.99 | 1.00 | 1.00 | 1.00 | - | 0.99 | 1.00 | 1.00 |
| logistic | 100k | 0.99 | 1.00 | 1.00 | 1.00 | - | 0.99 | 1.00 | 1.00 |

The combination was fitted without the set it is judged on and adds nothing to the reranker. The bar that would refuse 5%
of the found answers, set by set:

| | store | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | longmemeval | mean |
|---|---|---|---|---|---|---|---|---|---|
| reranker | 10k | 0.76 | 2.51 | 5.09 | 3.27 | 1.38 | 2.42 | -4.11 | 1.62 |
| reranker | 30k | 1.01 | 2.51 | 5.09 | 3.26 | 1.57 | 3.36 | -4.01 | 1.83 |
| reranker | 100k | 1.01 | 2.51 | 5.09 | 3.25 | 1.57 | 3.36 | -2.52 | 2.04 |

From 10,000 to 100,000 passages it moves by about 0.4 on average, and by up to 9 between sets. A bar that rises with log10 of
the size is no better on sets it was not fitted on (`q5.log`).

Below -2: found answers refused / removed let through / foreign let through:

| | store | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | longmemeval | mean |
|---|---|---|---|---|---|---|---|---|---|
| refuse below -2 | 10k | 0.01/0.97/0.29 | 0.00/0.16/0.01 | 0.00/0.54/0.23 | 0.00/0.96/0.20 | 0.00/0.94/- | 0.00/0.95/0.17 | 0.12/0.51/0.00 | 0.02/0.72/0.15 |
| refuse below -2 | 30k | 0.00/0.97/0.29 | 0.00/0.20/0.01 | 0.00/0.54/0.46 | 0.00/0.98/0.37 | 0.00/0.94/- | 0.00/0.99/0.24 | 0.11/0.54/0.00 | 0.02/0.74/0.23 |
| refuse below -2 | 100k | 0.00/0.97/0.30 | 0.00/0.22/0.02 | 0.00/0.55/0.45 | 0.00/0.98/0.39 | 0.00/0.94/- | 0.00/1.00/0.26 | 0.07/0.73/0.01 | 0.01/0.77/0.24 |

Below 1, the same three:

| | store | funes-memory | sharegpt-en | sharegpt-zh | swe-chat-zh | swe-chat-pt | thomasmustier | longmemeval | mean |
|---|---|---|---|---|---|---|---|---|---|
| call it weak below 1 | 10k | 0.06/0.78/0.04 | 0.01/0.10/0.01 | 0.00/0.20/0.01 | 0.00/0.70/0.04 | 0.03/0.67/- | 0.01/0.63/0.04 | 0.28/0.27/0.00 | 0.06/0.48/0.02 |
| call it weak below 1 | 30k | 0.05/0.77/0.04 | 0.01/0.10/0.01 | 0.00/0.20/0.08 | 0.00/0.78/0.05 | 0.00/0.69/- | 0.01/0.81/0.09 | 0.28/0.29/0.00 | 0.05/0.52/0.04 |
| call it weak below 1 | 100k | 0.05/0.76/0.05 | 0.01/0.11/0.01 | 0.00/0.21/0.08 | 0.00/0.81/0.07 | 0.03/0.67/- | 0.01/0.81/0.09 | 0.24/0.44/0.00 | 0.05/0.54/0.05 |

LongMemEval in its own stores of about 1,000 passages. *no answer* is its 30 unanswerable questions:

| bar | refused although found | removed, let through | no answer, let through | foreign, let through |
|---|---|---|---|---|
| -5 | 0.06 | 0.20 | 0.77 | 0.01 |
| -4 | 0.10 | 0.13 | 0.70 | 0.00 |
| -3 | 0.15 | 0.08 | 0.57 | 0.00 |
| -2 | 0.20 | 0.05 | 0.43 | 0.00 |
| -1 | 0.25 | 0.03 | 0.40 | 0.00 |
| 0 | 0.32 | 0.02 | 0.30 | 0.00 |
| 1 | 0.41 | 0.01 | 0.23 | 0.00 |
| 2 | 0.48 | 0.01 | 0.23 | 0.00 |
| 3 | 0.55 | 0.00 | 0.20 | 0.00 |

## 6. LongMemEval-S

470 answerable questions, each over its own 50 or so sessions, session ids hashed. Session recall, any / all of the
answering sessions in the first 5, then any / all in the first 10:

| setting | LongMemEval-S | mean |
|---|---|---|
| whole | 0.953/0.834/0.981/0.904 | 0.953/0.834/0.981/0.904 |
| dense | 0.983/0.909/0.994/0.966 | 0.983/0.909/0.994/0.966 |
| whole+dense | 0.987/0.913/0.994/0.970 | 0.987/0.913/0.994/0.970 |
| rerank 24 alone | 0.989/0.932/0.998/0.974 | 0.989/0.932/0.998/0.974 |
| rerank 50 alone | 0.987/0.936/0.991/0.972 | 0.987/0.936/0.991/0.972 |

| setting | any @5 | all @5 | any @10 | all @10 |
|---|---|---|---|---|
| whole | -0.034 [-0.051, -0.017] p<.001 | -0.079 [-0.106, -0.053] p<.001 | -0.013 [-0.023, -0.004] p=0.031 | -0.066 [-0.089, -0.045] p<.001 |
| dense | -0.004 [-0.017, +0.009] p=0.727 | -0.004 [-0.021, +0.013] p=0.815 | +0.000 [-0.009, +0.009] p=1.000 | -0.004 [-0.019, +0.013] p=0.791 |
| whole+dense | +0.000 [+0.000, +0.000] p=1.000 | +0.000 [+0.000, +0.000] p=1.000 | +0.000 [+0.000, +0.000] p=1.000 | +0.000 [+0.000, +0.000] p=1.000 |
| rerank 24 alone | +0.002 [-0.006, +0.011] p=1.000 | +0.019 [+0.006, +0.034] p=0.012 | +0.004 [+0.000, +0.011] p=0.500 | +0.004 [+0.000, +0.011] p=0.500 |
| rerank 50 alone | +0.000 [-0.011, +0.011] p=1.000 | +0.023 [+0.009, +0.040] p=0.007 | -0.002 [-0.006, +0.000] p=1.000 | +0.002 [-0.006, +0.011] p=1.000 |

An excerpt of a marked message in the context, at 250 / 500 / 1000 / 2000 / 4000 tokens:

| setting | LongMemEval-S | mean |
|---|---|---|
| whole messages | 0.845/0.877/0.938/0.957/0.968 | 0.845/0.877/0.938/0.957/0.968 |
| passages | 0.853/0.928/0.953/0.968/0.979 | 0.853/0.928/0.953/0.968/0.979 |
| first 3 with both neighbours | 0.800/0.881/0.945/0.968/0.979 | 0.800/0.881/0.945/0.968/0.979 |
| passages, 3 per session | 0.853/0.921/0.943/0.943/0.947 | 0.853/0.921/0.943/0.943/0.947 |
| 1 by overlap | 0.932/0.957/0.966/0.981/0.983 | 0.932/0.957/0.966/0.981/0.983 |
| 3 by overlap | 0.883/0.940/0.960/0.968/0.983 | 0.883/0.940/0.960/0.968/0.983 |
| 1 by cross-encoder | 0.928/0.955/0.966/0.981/0.983 | 0.928/0.955/0.966/0.981/0.983 |
| 3 by cross-encoder | 0.887/0.940/0.960/0.968/0.983 | 0.887/0.940/0.960/0.968/0.983 |

The answer itself, word for word, in an excerpt of a marked message. 149 questions have such an answer:

| setting | LongMemEval-S | mean |
|---|---|---|
| whole messages | 0.725/0.866/0.906/0.933/0.946 | 0.725/0.866/0.906/0.933/0.946 |
| passages | 0.792/0.872/0.913/0.933/0.953 | 0.792/0.872/0.913/0.933/0.953 |
| first 3 with both neighbours | 0.752/0.859/0.919/0.946/0.953 | 0.752/0.859/0.919/0.946/0.953 |
| passages, 3 per session | 0.792/0.872/0.893/0.893/0.893 | 0.792/0.872/0.893/0.893/0.893 |
| 1 by overlap | 0.752/0.779/0.779/0.799/0.799 | 0.752/0.779/0.779/0.799/0.799 |
| 3 by overlap | 0.758/0.852/0.872/0.886/0.906 | 0.758/0.852/0.872/0.886/0.906 |
| 1 by cross-encoder | 0.812/0.839/0.859/0.886/0.886 | 0.812/0.839/0.859/0.886/0.886 |
| 3 by cross-encoder | 0.772/0.866/0.886/0.906/0.926 | 0.772/0.866/0.886/0.906/0.926 |

| setting | answer 250 | answer 500 | answer 1000 | answer 2000 | answer 4000 |
|---|---|---|---|---|---|
| whole messages | -0.067 [-0.128, -0.007] p=0.041 | -0.007 [-0.047, +0.034] p=1.000 | -0.007 [-0.034, +0.020] p=1.000 | +0.000 [-0.027, +0.027] p=1.000 | -0.007 [-0.027, +0.013] p=1.000 |
| first 3 with both neighbours | -0.040 [-0.081, -0.007] p=0.070 | -0.013 [-0.040, +0.013] p=0.625 | +0.007 [-0.013, +0.034] p=1.000 | +0.013 [+0.000, +0.034] p=0.500 | +0.000 [-0.020, +0.020] p=1.000 |
| passages, 3 per session | +0.000 [+0.000, +0.000] p=1.000 | +0.000 [-0.027, +0.027] p=1.000 | -0.020 [-0.047, +0.000] p=0.250 | -0.040 [-0.074, -0.013] p=0.031 | -0.060 [-0.101, -0.027] p=0.004 |
| 1 by overlap | -0.040 [-0.107, +0.034] p=0.362 | -0.094 [-0.154, -0.027] p=0.007 | -0.134 [-0.195, -0.081] p<.001 | -0.134 [-0.195, -0.074] p<.001 | -0.154 [-0.215, -0.101] p<.001 |
| 3 by overlap | -0.034 [-0.081, +0.013] p=0.267 | -0.020 [-0.060, +0.020] p=0.508 | -0.040 [-0.081, -0.007] p=0.070 | -0.047 [-0.081, -0.013] p=0.016 | -0.047 [-0.087, -0.007] p=0.039 |
| 1 by cross-encoder | +0.020 [-0.040, +0.081] p=0.664 | -0.034 [-0.087, +0.020] p=0.302 | -0.054 [-0.101, -0.007] p=0.057 | -0.047 [-0.094, +0.000] p=0.118 | -0.067 [-0.114, -0.027] p=0.006 |
| 3 by cross-encoder | -0.020 [-0.060, +0.020] p=0.549 | -0.007 [-0.040, +0.027] p=1.000 | -0.027 [-0.060, +0.007] p=0.219 | -0.027 [-0.060, +0.007] p=0.219 | -0.027 [-0.060, +0.000] p=0.219 |

## 7. The queries that agents write

In a real session an agent asked `recall` with a question and a long list of keywords, and a rule that the person had
once mentioned was refused at -2. Three agents were therefore asked 240 questions of the six sets, in proportion, as if
the person had typed them in a new chat, and the first query they sent to `recall` was kept: once with the *old*
description of `query` (none), once with the *new* one ("One short question that names the thing you mean. Not a list of
keywords."); both are in `wordings.json`. Added later: 120 questions of LongMemEval, 30 rules mentioned in passing ("we never release on a
Friday", written by hand, put among the sessions of thomasmustier), and a third description, *own*. All queries are in
`asked_queries.jsonl`, all tables in `asked.log`, the shape in `asked_shape.log`; `agent_queries.py` and `asked.py` make them.

### Build this

1. **Show the best 3 between -6 and -2 too.** It costs no time. This section measured it only for answers that had nothing else;
   [section 8](#8-the-bar-again) compares both ways on all questions, and the program has the better one.
2. **Describe `query` as** "One short question that names the thing you mean, in the user's own words if they asked it. Not
   a list of keywords."
3. **None of the repairs for long queries.** Agents do not write them often enough.

**The new description does not solve it.** It turns keywords into questions, and questions of another set bring something back
less often. But the agents' questions find less than the person's own, because they leave out words that matter. For "Can I
release the shop this Friday?" Claude asked 8 of 8 times without the word Friday.

The mean of the three agents against the person's own question, paired:

| | the question | old | new |
|---|---|---|---|
| six sets, hit@8 | 0.779 | 0.772, -0.008 [-0.036, +0.021] | 0.732, -0.047 [-0.071, -0.024] |
| six sets, MRR | 0.606 | 0.575, -0.031 [-0.061, -0.000] | 0.567, -0.040 [-0.064, -0.015] |
| six sets, within 500 tokens | 0.717 | 0.655, -0.062 [-0.097, -0.026] | 0.642, -0.075 [-0.103, -0.047] |
| six sets, within 1000 tokens | 0.746 | 0.713, -0.033 [-0.065, +0.002] | 0.695, -0.051 [-0.077, -0.026] |
| six sets, found but refused at -2 | 0.000 | 0.000 | 0.000 |
| six sets, called weak | 0.037 | 0.020, -0.017 [-0.044, +0.008] | 0.053, +0.015 [-0.003, +0.034] |
| LongMemEval, hit@8 | 0.733 | 0.783, +0.050 [-0.025, +0.125] | 0.758, +0.025 [-0.037, +0.087] |
| LongMemEval, found but refused at -2 | 0.200 | 0.122, -0.075 [-0.150, -0.009] | 0.138, -0.050 [-0.109, +0.009] |
| rules, hit@8 | 0.433 | 0.283, -0.150 [-0.289, -0.017] | 0.383, -0.050 [-0.133, +0.033] |
| another set's questions: something is shown | 0.199 | 0.262, +0.063 [+0.028, +0.097] | 0.185, -0.014 [-0.037, +0.010] |

*Own* against *new*, where an agent wrote a query with all three: on the six sets hit@8 +0.028 [+0.005, +0.053], within
500 tokens +0.049 [+0.019, +0.079], within 1000 +0.027 [+0.001, +0.055]; on LongMemEval no difference (+0.000 [-0.033, +0.033]); on the rules
+0.056 [-0.028, +0.144]; another set's questions +0.011 [-0.010, +0.032]. It is not blind copying: "ok do the second one"
became "What options or list were most recently offered to the user, and what was the second one?" (`asked_short.jsonl`).

**Shape.** Median words: the person 16, old 7 to 10, new 11 to 14 (a Chinese character counts as a word). Old is nearly always a list of keywords, new is a question,
except in 28% of Grok's. Only 21 of 2,879 queries have a second sentence, and some of these are a "Dr." So the
query that failed is rare in a new chat. It came from a long session, which this test does not have.

**The bar is what loses answers.** Of the 30 rules, the person's own short question brings back 13, in the lab and in the
program (`program_asked.log`). "Can I run the migration at noon?" does not look answered by "nothing that locks the
tables between 11 and 2".

| own questions, hit@8 | six sets | LongMemEval | rules | another set's: shown | tokens for these |
|---|---|---|---|---|---|
| the question, bar -2 | 0.779 | 0.733 | 0.433 | 0.199 | 70 |
| bar -4 | +0.008 [+0.000, +0.021] | +0.075 [+0.033, +0.125] | +0.100 [+0.000, +0.200] | 0.419 | 194 |
| bar -6 | +0.008 [+0.000, +0.021] | +0.158 [+0.092, +0.225] | +0.133 [+0.033, +0.267] | 0.641 | 391 |
| else the best 3 from -4 | +0.000 | +0.067 [+0.025, +0.117] | +0.033 [+0.000, +0.100] | 0.419 | 121 |
| **else the best 3 from -6** | +0.000 | **+0.150 [+0.092, +0.217]** | +0.067 [+0.000, +0.167] | 0.641 | 191 |
| else the best 3 from -8 | +0.000 | +0.183 [+0.117, +0.258] | +0.067 [+0.000, +0.167] | 0.903 | 279 |

With the agents' queries (new) the best 3 from -6 give +0.108 [+0.067, +0.154] on LongMemEval and +0.122 [+0.033, +0.233] on the rules.
**The price:** a question about something else now brings back up to 3 weak matches in 0.64 of the cases instead of 0.20, 121 tokens more on
average. All that is added says that it is weak; the share shown as sure stays 0.042. Whoever wants fewer takes -4 and keeps about half of the
gain. Whether an agent is misled by a weak match was not measured.

**Long queries, made by hand:** each question with " Readiness, agreed decisions, blockers, gates, project conventions
and latest results" behind it. On the six sets this costs nothing clear, on LongMemEval 0.092 of hit@8 [0.042, 0.142]. Against that loss:

| repair | six sets, hit@8 | LongMemEval, hit@8 | another set's: shown | time |
|---|---|---|---|---|
| nothing | 0.792 | 0.642 | 0.259 | about 50 ms more than the short question |
| a: the reranker reads the first sentence | +0.008 [+0.000, +0.021] | +0.050 [-0.008, +0.108] | 0.175 | saves these 50 ms |
| b: the first 16 words | -0.029 [-0.058, +0.000] | -0.058 [-0.117, +0.000] | 0.165 | saves some, not timed |
| b: the first 32 words | +0.000 | +0.000 | 0.262 | none |
| c: the larger of first sentence and whole | +0.004 [+0.000, +0.013] | +0.083 [+0.042, +0.133] | 0.270 | a second reading: about as long as the first, which is most of a question's time |
| d: order by the whole, bar by the larger | +0.000 | +0.083 [+0.042, +0.133] | 0.270 | a second reading |
| e: the embedder reads the first sentence | +0.000 [-0.021, +0.021] | +0.000 [-0.025, +0.025] | 0.243 | none |
| e: the mean of both vectors | +0.013 [-0.004, +0.033] | +0.008 [+0.000, +0.025] | 0.264 | a second vector, not timed |
| the best 3 from -6, nothing else | +0.000 | +0.192 [+0.125, +0.267] | 0.749 | none |

On the queries that agents really wrote, a, c, d and e change nothing (all within 0.008). The fallback helps both kinds, and more.
One thing speaks for e: with the list behind the question it finds more of the 30 rules, 0.433 against 0.267, +0.167 [+0.033, +0.300].
If long queries turn out to be common in real sessions, that is the repair to look at again.

**What to know before trusting it**

- The questions of the sets stand alone. In a real session they often do not, which makes *own* look better here than it may be.
- *Own* is one wording, written after seeing that Claude left out Friday. Codex wrote queries with it for only 50 of the 240
  questions, because its allowance was used up; it was not asked about LongMemEval with any description, and wrote 18 to 20 of the 30 queries about the rules.
- -6 was chosen on LongMemEval and 30 rules, together with the false alarms of the six sets. It is not tuned further; -4 to -8 all help.
- The answers of an agent to the same question are nearly the same each time, so 8 of 8 is one observation, not eight. In another run
  *own* also lost the word Friday once in 2.
- The query that was reported scores -1.07 against the sentence alone, above the bar, and the program finds it here. In the real memory
  the sentence stood in other text.
- Agents: claude-opus-5-6 (Claude Code), gpt-6.3-astra (Codex) and grok-4.7 (Cursor), the last two at low effort. The queries were
  collected with an earlier form of `agent_queries.py`. One query was left out because it held the name of its working folder.
- The program gives the same picture as the lab: hit@8 0.783, 0.746 (Claude, new) and 0.779 (question and list) against 0.779, 0.737 and 0.792.

### What it costs to mark quoted lines

A message with line breaks could invent a heading and a note. Every further line of a quoted text now starts with `> `.
Hits and MRR stay as they are. A gold message is in the context as often at 250, 500, 2000 and 4000 tokens (all within
0.002) and less often at 1000: -0.012 [-0.024, -0.001], p = .06 (`program_quoting.log`). An excerpt with several lines
gets 5 to 9% longer in o200k tokens. Two spaces in place of `> ` cost 3 to 6%, and nothing in these scores because the program counts
spaces as free, but they are easier to mistake for a list of ours.

## 8. The bar, again

Asked: what the best three down to -6 cost; where the answers are lost that we miss at 1,000 tokens; what more room brings;
whether a note is easier to find than a passage. All 676 questions of the six sets, the 470 of LongMemEval with marked messages, and the
30 rules said in passing. Tables: `q9.log`, `q10.log`, and the program itself in `program_bar.log`.

### Decided

1. **Built: everything from -2 up, and the best 3 between -6 and -2.** Not only when nothing reaches -2.
2. **The default stays at 1,000 tokens.** The room is not where most is lost. Whoever wants more takes 2,000.
3. **No advantage for notes.** They are refused less often already, and reserved places bring nothing clear.

### 1. What the best three cost

| | -2 alone | best 3 only if nothing reaches -2 | **and the best 3** |
|---|---|---|---|
| LongMemEval, hit@8 | 0.717 | 0.849, +0.132 [+0.102, +0.164] | **0.883, +0.166 [+0.134, +0.200]** |
| six sets, hit@8 | 0.803 | 0.805, +0.001 [+0.000, +0.004] | 0.809, +0.006 [+0.001, +0.012] |
| rules, of 30 | 13 | 15 | **17** |
| rules, the agents' queries, hit@8: old / new / own | 0.283 / 0.383 / 0.439 | 0.472 / 0.506 / 0.506 | 0.517 / 0.522 / 0.561 |
| tokens: LongMemEval, six sets | 357, 886 | 427, 887 | 606, 941 |
| **about something else, 800: something is shown** | 0.205 | 0.667 | 0.667 |
| shown without the warning | 0.043 | 0.043 | 0.043 |
| wrong passages, tokens | 0.5, 109 | 1.6, 317 | 2.0, 375 |
| answer taken out, six sets: shown, tokens | 0.799, 688 | 0.957, 773 | 0.957, 833 |
| answer taken out, LongMemEval: shown, tokens | 0.057, 23 | 0.287, 105 | 0.287, 120 |
| the 30 of LongMemEval without an answer: shown, tokens | 0.433, 162 | 0.833, 295 | 0.833, 376 |

Both ways answer the same questions wrongly. The second finds more: +0.034 [+0.019, +0.051] on LongMemEval against the first, for
179 more tokens. **The price** is that a question about something else gets something back in two of three cases, not in one of five.
Of these answers nearly all say "Weak matches". But when one passage reaches 1, the answer has no such warning, and up to three
doubtful ones stand beside it unmarked. Whether that misleads an agent was not measured.

**The program itself**, before and after: LongMemEval hit@8 0.715 to 0.889, +0.174 [+0.140, +0.209], and "Nothing relevant" for
0.030 of its answerable questions, before 0.223. Rules 13 to 16 of 30. Six sets: hit@8 +0.006 [+0.001, +0.012]; answer in the context at 250 / 500 / 1,000 / 2,000 /
4,000 tokens -0.007, -0.003, +0.001, +0.007, +0.007, none of them clear (all p > .05). About something else: shown 0.204 to 0.666, without the warning 0.043 both times.

### 2. Where the answers are lost at 1,000 tokens

Share of all questions, with the new rule. *First 24*: the reranker never read it. *Bar*: it was read and not kept. *Reranker*: it did
not fit, and would have in the order before the reranker. *Room*: it did not fit either way.

| | questions | found | first 24 | bar (before) | reranker | room |
|---|---|---|---|---|---|---|
| funes-memory | 240 | 0.600 | **0.217** | 0.042 (0.071) | 0.029 | 0.113 |
| sharegpt-en | 100 | 0.970 | 0.020 | 0.010 (0.020) | 0.000 | 0.000 |
| sharegpt-zh | 100 | 0.970 | 0.030 | 0.000 (0.000) | 0.000 | 0.000 |
| swe-chat-zh | 100 | 0.770 | **0.120** | 0.010 (0.010) | 0.040 | 0.060 |
| swe-chat-pt | 36 | 0.833 | **0.111** | 0.000 (0.000) | 0.056 | 0.000 |
| thomasmustier | 100 | 0.750 | **0.150** | 0.000 (0.000) | 0.060 | 0.040 |
| **six sets** | 676 | 0.769 | **0.130** | 0.018 (0.030) | 0.028 | 0.055 |
| LongMemEval | 470 | 0.881 | 0.038 | **0.077** (0.245) | 0.002 | 0.002 |
| rules | 30 | 0.567 | **0.333** | 0.100 (0.233) | 0.000 | 0.000 |

**The first 24 are the largest part.** Reading more is not the way out: 32 or 50 passages instead of 24 bring +0.010 and +0.004 at
1,000 tokens ([section 2](#2-the-reranker)) for 1.5 and 2.1 times the reranker's time. What is missing there needs a better first
search. On funes-memory the bar explains little: the new rule does not raise its share at 1,000 tokens in the program (0.600 before, 0.592 now).

### 3. More room

The answer is in the context / mean tokens of the answer, with the new rule:

| room | funes-memory | swe-chat-zh | swe-chat-pt | thomasmustier | six sets | LongMemEval | more on the six sets per 100 tokens |
|---|---|---|---|---|---|---|---|
| 750 | 0.613 / 717 | 0.760 / 731 | 0.861 / 728 | 0.780 / 726 | 0.778 / 692 | 0.885 / 444 | |
| **1,000** | 0.600 / 971 | 0.770 / 979 | 0.833 / 968 | 0.750 / 978 | 0.769 / 941 | 0.881 / 606 | -0.004 |
| 1,500 | 0.658 / 1,433 | 0.790 / 1,467 | 0.889 / 1,423 | 0.790 / 1,459 | 0.802 / 1,336 | 0.885 / 648 | +0.008 |
| 2,000 | 0.692 / 1,852 | 0.830 / 1,921 | 0.889 / 1,837 | 0.830 / 1,892 | 0.825 / 1,663 | 0.885 / 654 | +0.007 |
| 2,500 | 0.717 / 2,228 | 0.860 / 2,299 | 0.889 / 2,182 | 0.850 / 2,255 | 0.842 / 1,935 | 0.885 / 655 | +0.006 |
| 3,000 | 0.733 / 2,552 | 0.870 / 2,592 | 0.889 / 2,413 | 0.850 / 2,536 | 0.849 / 2,153 | 0.885 / 655 | +0.003 |
| 4,000 | 0.733 / 2,968 | 0.870 / 3,007 | 0.889 / 2,573 | 0.850 / 2,806 | 0.849 / 2,418 | 0.885 / 655 | +0.000 |

It bends at 2,500, not at 1,500. Only the four coding sets gain; the two ShareGPT sets stay at 0.970. All questions with an answer,
against 1,000: 1,500 +0.020 [+0.012, +0.030], 2,000 +0.034 [+0.025, +0.045]. So 2,000 is a fair default for somebody who wants
more found and accepts 1.8 times the tokens on the six sets. We keep 1,000, because every question pays for the room and most do not need it, and an agent can ask
for more. 750 is no worse than 1,000 here, because neighbours come along only from 1,000 on: they show more of the answer and leave room for fewer messages.

### 4. Notes

The 30 rules in four forms. The notes are what Claude wrote with `remember` when it was told the rule. Share found among the first 8:

| | median score | the question, 30: -2 alone | with the best 3 | the agents' queries, 79: -2 alone | with the best 3 |
|---|---|---|---|---|---|
| a message of its own | -2.0 | 0.433 | 0.567 | 0.405 | 0.544 |
| a sentence in a longer message | -3.4 | 0.400 | 0.433, -0.133 [-0.267, -0.033] | 0.354 | 0.443, -0.101 [-0.177, -0.038] |
| **a note** | -0.1 | 0.533 | 0.567, +0.000 [-0.100, +0.100] | 0.544 | 0.633, +0.089 [+0.025, +0.165] |
| a note without its subjects | -0.5 | 0.567 | 0.633, +0.067 [+0.000, +0.167] | 0.544 | 0.658, +0.114 [+0.038, +0.190] |

**A note is easier to find than a sentence in a longer message, and hardly easier than a message that says only this.** Its score is about two
points higher, so the old bar hid it less often. The new rule does the same for the message. A third of the notes is still not among the 24
that are read. Places for notes there, with 300 other notes in the store: 4 places bring nothing; 8 of the 24 let the reranker read 0.767
instead of 0.667, and 19 rules instead of 17 come back, +0.067 [+0.000, +0.167]. That is two questions, so it is not built. It costs nothing visible on the set's own
100 questions (+0.000 [-0.040, +0.040]); if real notes get lost, try it first. Once found, notes stand first in the answer.

**Since 0.2 memories are searched alone, before past chats.** The same 30 notes with their subjects, by the program itself
(`cargo run --release --example memories`, `memories.log`). *Clearly* is a score of at least -2, *nearly* one of at least -4 that is at
most 3 below the best. Past chats are searched too unless one is clearly about it.

| | the question, 30 | the agents' queries, 32 | queries about something else, 96 |
|---|---|---|---|
| right one found, clearly alone | 16 | 15 | |
| right one found, with nearly | 19 | 23 | |
| other memories shown, in all | 2 | 2 | 24 |
| past chats searched too | 14 | 17 | 88 |

All down to -6 would find 22 and 30, with one that is about something else for 7 and 21 of them. One that is about something
else must not pass for an answer, so the bar is higher than for past chats. What is below it may still matter: see section 10. The agents' queries are the 32
different ones of `asked_short.jsonl` about the rules, and the 96 others in it ask for what no rule says.

**What to know before trusting it**

- 30 rules written by hand are few, and the 79 queries of the agents are about the same 30, so their intervals are too narrow.
- -6 and 3 were chosen on these questions. -5 to -8 find nearly the same on the rules and the six sets. On LongMemEval -8 finds 0.030 more, and
  0.916 of the questions about something else then bring something back.
- The longer message is one sentence frame for all 30 rules. Notes are searched here as messages of a store, in the lab, not in the program.
- Note 28 was shortened: it held the path of its working folder.

## 9. When past chats are searched too

Asked: which memory is good enough that nobody has to look in past chats? One that is *relevant* (a score of -2, or without the models a
fifth of the question's words), or only one that answers *clearly* (1, or two fifths)?

The program itself, over 30 made-up chats in which the person says one rule each. First all 30 rules are saved, each with a title and a
place. Then only half of them, and the questions are about the other half. Mean tokens of an answer, and how many answers have the rule:

| | relevant | clearly | **built** |
|---|---|---|---|
| models, saved: the question, 30 | 105, 20 | 179, 20 | **105, 20** |
| models, saved: the agents' queries, 32 | 82, 32 | 190, 32 | **82, 32** |
| models, only said: 30 and 32 | 351, 19 and 450, 16 | 351, 19 and 457, 16 | **351, 19 and 412, 16** |
| models, about something else, 96 | 152 | 185 | **152** |
| words, saved: 30 and 32 | 133, 19 and 133, 16 | 373, 19 and 227, 16 | **226, 19 and 187, 16** |
| words, only said: 30 and 32 | 388, 11 and 146, 3 | 500, 13 and 262, 7 | **438, 13 and 184, 7** |
| words, about something else, 96 | 94 | 138 | **118** |

**Built: relevant if the model read it, clearly if only the words count.** With the models, asking for more brings longer answers and
nothing else. A relevant memory that is not the right one kept past chats away from 1 of 62 questions. Without them it was 19 of 62, and 6 more
answers are right now. And an answer with past chats that nobody asked for has 350 tokens at most if a memory may say it already, not 1,000. No
right answer got lost by that.

The card in a chat shows the same memories. Only those that answer clearly would leave it empty for 27 of the 50 questions whose answer
had the right memory, now for 5. The price: for the 96 about something else, 15 wrong memories are on a card, and not 2.

## 10. What matters without being asked for

Asked: does an app get the memories that matter to an everyday request which does not name them? "Is vegetarian" does not answer "What
should I cook tonight?". Until 0.2 a memory came back only if the reranker found that it answers the query, so the dinner had chicken in it.

Two made-up people, *a* with 100 memories and *b* with 130, and 133 requests to an assistant that say nothing of the memory. To 105 of
them one or two memories matter, and to the other 28 none does. *a* was written by the one who built the rule, *b* by another model that did not know it. Each
request is looked up in four ways: with the person's words, with key words as an app would write them, with a question, and with the words
and the key words together. Those words are in the sets. And as two models ask, Claude Haiku and Claude Sonnet, who were told only what
`recall` says of itself and wrote a query for each request. The program itself,
`cargo run --release --example everyday -- MODELS` (`everyday_a.log`, `everyday_b.log`, `everyday_ab.log`):

| of what matters, in the answer | *a*: before | *a*: **now** | *b*: before | *b*: **now** |
|---|---|---|---|---|
| models: the person's words | 2% | **77%** | 9% | **83%** |
| models: key words | 6% | **92%** | 47% | **95%** |
| models: a question | 44% | **86%** | 53% | **80%** |
| models: words and key words | 3% | **91%** | 38% | **97%** |
| models: as Haiku asks | 5% | **92%** | 27% | **93%** |
| models: as Sonnet asks | 8% | **97%** | 30% | **89%** |
| words alone: the person's words | 6% | **45%** | 6% | **41%** |
| words alone: key words | 64% | **67%** | 74% | **84%** |
| words alone: a question | 38% | **77%** | 43% | **69%** |
| words alone: words and key words | 9% | **72%** | 21% | **84%** |

**Built: an app gets the nearest memories until there are 16, also if none of them answers.** Their order is made of two, the nearest in
meaning and the best for the reranker. That one reads the 24 nearest in meaning and the best 8 others. Taking the first 32 of both
searches together lost a fifth of what the person's own words find, because "What should I do tonight?" shares its words with many
memories. Reading 100 found no more and took three times as long, and with 12 in the answer it was 71 to 94%. The description of `recall`
asks for the words and the key words together.

*Before* is version 0.2.1 itself on the same files, and for the two models the old rule in this version. The logs count all of it by that
rule, which gives one pair more. **As Claude asks, 292 of 316 pairs are found, 92%, before 19%.**

**What it costs**: an answer has 430 to 460 tokens in the mean, where "Nothing about this" was one line. Every request pays for it, and gets 16
memories, also each of the 28 to which none matters. With the words and the key words 149 of the 158 pairs were found, and everything for 96 of the
105 requests, and 7% of all that was shown mattered. So they stand under "Others that may matter here", after those that answer. A bar for them
was tried: one that leaves out a third where nothing matters loses 1 point of what does, and was not worth another number that depends on
the language.

**What a person sees.** The card in a chat names what answers. If nothing does, it names those of the first four others that reach a score of -7.5, as
what may matter. As Claude asks, one that matters is on the card for 118 of 210 requests, and for 17 of the 56 to which nothing matters there is one all
the same. A lower bar, -8, would name one for more of both: it was tried on the recorded scores.

**One that must not be missing.** In a chat about Thai food an app did not hear of the allergy to shellfish, with 12 memories in the answer. More
memories make that rarer and never impossible. So there is one topic, `Me › Must know`, that comes with every answer, besides the 16, and first in the
text that each chat begins with. It holds what the person approved, or the words they typed themselves. Recognising such a sentence by its meaning was tried: insulin and epilepsy came out below harmless ones.

**What to know before trusting it**

- What matters was decided by whoever wrote the set, and a cook may see it differently. 64 and 94 pairs of a request and a memory are few.
- The more memories, the more is missed: with those of both people in one memory of 230 it is 82 and 84% as the two models ask, 89% for
  the words and key words, 87, 78 and 67% for the other three. More than that was not measured.
- Topics were tried: a memory counts more if others of its topic are near. It moved one or two pairs in either direction, so it is not built.
- Whether an app looks at all is up to its model. In 84 chats, every fifth request to Claude Haiku, Claude Sonnet, Gemini Helium and GPT Luna in
  their own apps, 82 looked before they answered, and 77 had everything that mattered.
