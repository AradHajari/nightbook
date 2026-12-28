# Sessions

The rules in this section were committed before any project was counted, chosen or read. The list and the counts below
were added by `sessions.py` afterwards.

## Where they come from

Hugging Face was searched on 27 December 2026 for datasets of agent sessions: the tags `format:agent-traces`,
`agent-traces`, `pi-share-hf`, `dataclaw`, `coding-agent` and `coding-sessions`, and the words *sessions*,
*pi-sessions*, *claude-code*, *codex*, *opencode*, *cursor*, *transcripts*, *swe-chat*, *dataclaw* and *vibe-coding*.
Five formats are read: the Hub's own trace format, dataclaw exports, and the raw logs of Claude Code, Codex and pi.

**SWE-chat is not used.** Its authors ask readers to sign in and accept their terms, and no account of ours has done
so. Copies of it without that gate exist; we left them alone.

## Rules

1. **A dataset counts** if people did their own coding work in it and it holds tool output. Runs of benchmarks and
   evaluations, sessions generated in bulk from scripted prompts, copies of another dataset, and logs that do not say
   which project they belong to do not count. `sources.json` names each dataset we looked into and the reason.
2. **A session counts** if a person typed at least one message in it and it holds tool output. Logs of sub-agents do
   not. Neither do sessions a program started: those whose first request is over 200 characters long and begins with
   the same 60 characters as the first requests of four others in the project. If a session was published more than
   once, the longest copy is kept.
3. **A project** is one publisher's repository or folder, whichever agent they used in it. Worktrees belong to their
   repository. Places that are not projects are left out: a home folder, the root, Desktop, Downloads, Documents,
   temporary folders, an agent's own workspace, folders with the name the system gave them, and names that are only a
   hash.
4. **recall-eval**: a project is left out if its name is that of any project in recall-eval, whoever published it. So is
   any session in recall-eval.
5. **Enough**: at least 5 sessions and 200 messages, after the rules above. A message is what a person typed, what the
   agent answered or called, or one tool's output, as in recall-eval. The newest 60 sessions of a project are taken.
6. **At most 60 projects**, drawn at random with seed 20261227 from the qualifying ones, sorted by name.

Images, long encoded data and usage records are removed. Text that a program put into a person's message, such as
reminders, instruction files and expanded skills, is kept apart: it is not part of the conversation, and is indexed
with the tool text.


## Notes, 27 December 2026

- Two more formats turned up while the logs were being read, before the rules were applied: the Hub's session format
  (the messages of the OpenAI interface) and zipped sessions of omp, which is a pi. So seven are read.
- The list was drawn twice. After the first draw we looked at a sample of first requests and saw logs of sub-agents that
  rule 2 excludes but the code had missed: in dataclaw exports and Codex logs nothing marks them. Now a session is also
  taken for a sub-agent's if its log says so, or if its first request (40 characters or more) stands in a call by which
  another session of the same publisher starts an agent. The rule did not change. The first draw had 145 projects to
  choose from and the second 140. No question had been written and no session read beyond its first request.
- Some sessions that an agent or a program started are surely left, where the log that started them was not published.
- Reference answers are written within a limited quota. The first 15 projects were done in the order of the list (p01 to
  p12) or as a trial on small ones (p17, p30, p57). The order of the other 45 was then drawn at random with the same seed, before
  any of them was done, so that they are a fair sample if not all can be.
- No quote from a log is in this repository, because many datasets state no licence and logs can hold secrets. A place
  is given by session, message, position and hash, and the public dataset at the revision named here has the words.

## What was dropped

120 datasets were looked into; 64 are used, and `sources.json` gives the reason for each of the others.

| Dropped | Count |
|---|---|
| sessions: no tool output | 4,588 |
| sessions: in a place that is not a project | 624 |
| sessions: another copy | 103 |
| sessions: nothing a person typed | 342 |
| sessions: a sub-agent's | 978 |
| sessions: started by a program | 2,467 |
| projects: too small | 365 |
| projects: in recall-eval | 2 |
| sessions: of those projects | 2 |
| projects: qualified, not drawn | 80 |

## The 60 projects

1,058 sessions, 699,126 messages, 1,192 MB of text, from 21 publishers. `sessions.jsonl` lists every session with its dataset and
revision. 27 projects come from three publishers, so projects are not 60 independent people.

| Id | Project | Publisher | Sessions | Messages | MB | From | To | Licence |
|---|---|---|---|---|---|---|---|---|
| p01 | gogobar | Becks723 | 13 | 3,847 | 7.1 | 2026-05-24 | 2026-07-15 | none stated |
| p02 | 实习 | Becks723 | 7 | 251 | 0.4 | 2026-05-23 | 2026-05-31 | none stated |
| p03 | ChatGRM | DedeProGames | 5 | 570 | 0.7 | 2026-04-19 | 2026-05-11 | none stated |
| p04 | llm-mafia-game-main | DedeProGames | 9 | 1,216 | 2.4 | 2026-02-08 | 2026-03-05 | none stated |
| p05 | MadeByChatGPT | DedeProGames | 7 | 2,188 | 2.9 | 2026-02-12 | 2026-03-11 | none stated |
| p06 | Minecraft | DedeProGames | 6 | 885 | 1.1 | 2026-02-21 | 2026-02-21 | none stated |
| p07 | RocketSimVis-og-3 | DedeProGames | 5 | 1,286 | 2.0 | 2026-02-13 | 2026-05-09 | none stated |
| p08 | approvaltests-java | LarsEckart | 13 | 1,794 | 1.3 | 2025-12-01 | 2026-04-06 | other |
| p09 | HF_Neurips | Neurips-2026-MLIntern-Repro | 8 | 3,382 | 3.8 | 2026-12-01 | 2026-12-13 | cc-by-4.0 |
| p10 | shiying | Ouzhang | 5 | 6,838 | 12.6 | 2026-07-20 | 2026-07-28 | other |
| p11 | neurips-2026-mlintern-repro-&lt;user> | Ruo-ning | 16 | 2,490 | 3.3 | 2026-11-23 | 2026-12-08 | mit |
| p12 | music-test-3 | aadishvdotdev | 12 | 806 | 1.4 | 2026-05-07 | 2026-05-15 | none stated |
| p13 | gridcraft | allallallal | 29 | 20,471 | 22.8 | 2026-10-17 | 2026-11-09 | mit, none stated |
| p14 | omp-archive | allallallal | 11 | 6,007 | 7.8 | 2026-10-09 | 2026-10-27 | mit |
| p15 | Kirana Detective | build-small-hackathon | 11 | 1,252 | 2.2 | 2026-06-10 | 2026-06-11 | mit |
| p16 | huggingface.js | julien-c | 7 | 603 | 0.6 | 2026-04-24 | 2026-04-24 | cc-by-4.0 |
| p17 | Blindbot | lane | 6 | 273 | 0.3 | 2026-06-11 | 2026-06-12 | mit |
| p18 | cc | lane | 7 | 626 | 0.4 | 2026-06-10 | 2026-06-10 | agpl-3.0 |
| p19 | GR | lane | 6 | 1,931 | 1.9 | 2026-06-12 | 2026-06-13 | agpl-3.0, mit |
| p20 | masterclass-baskerville-good-start-labs-summarize-simple-scripts-sae-pipeline | michaelwaves | 5 | 635 | 0.9 | 2026-01-21 | 2026-01-29 | mit |
| p21 | sae-experiments | michaelwaves | 7 | 411 | 0.4 | 2026-02-25 | 2026-02-27 | mit |
| p22 | saege | michaelwaves | 11 | 1,051 | 1.3 | 2026-02-05 | 2026-02-26 | mit |
| p23 | tutordesk_ai | naazimsnh02 | 6 | 931 | 0.9 | 2026-06-11 | 2026-06-14 | mit |
| p24 | nexus | nixjoe | 8 | 41,851 | 27.9 | 2026-03-03 | 2026-03-09 | mit |
| p25 | BCBPParser | nmuendler | 6 | 740 | 0.8 | 2026-02-23 | 2026-05-18 | cc-by-4.0 |
| p26 | constrained-diffusion | nmuendler | 9 | 898 | 1.2 | 2025-11-13 | 2026-02-27 | cc-by-4.0 |
| p27 | fosswallet | nmuendler | 26 | 10,007 | 11.6 | 2026-02-11 | 2026-05-18 | cc-by-4.0 |
| p28 | grammars | nmuendler | 7 | 1,322 | 0.9 | 2025-12-25 | 2025-12-28 | cc-by-4.0 |
| p29 | grammars4 | nmuendler | 53 | 8,284 | 16.3 | 2026-01-01 | 2026-04-09 | cc-by-4.0 |
| p30 | GreyscaleScheduler | nmuendler | 6 | 490 | 0.4 | 2026-01-30 | 2026-01-30 | cc-by-4.0 |
| p31 | langlib | nmuendler | 60 | 84,245 | 220.3 | 2026-05-02 | 2026-08-06 | cc-by-4.0 |
| p32 | llmeval | nmuendler | 10 | 992 | 1.4 | 2026-01-22 | 2026-01-23 | cc-by-4.0 |
| p33 | mathlib4 | nmuendler | 12 | 1,739 | 2.4 | 2026-01-16 | 2026-03-25 | cc-by-4.0 |
| p34 | opshin | nmuendler | 60 | 18,683 | 27.7 | 2025-12-23 | 2026-05-20 | cc-by-4.0 |
| p35 | uplc-viewer | nmuendler | 10 | 1,014 | 0.8 | 2025-10-20 | 2025-10-22 | cc-by-4.0 |
| p36 | ados | peteromallet | 10 | 1,010 | 3.9 | 2026-03-22 | 2026-04-21 | mit |
| p37 | all-codex | peteromallet | 7 | 728 | 2.1 | 2026-05-02 | 2026-05-05 | mit |
| p38 | brain-of-bndc | peteromallet | 22 | 12,412 | 24.7 | 2026-03-24 | 2026-05-14 | mit |
| p39 | dataclaw | peteromallet | 7 | 8,504 | 12.5 | 2026-02-24 | 2026-05-15 | mit |
| p40 | Headless-Wan2GP | peteromallet | 60 | 78,618 | 147.2 | 2026-01-16 | 2026-03-18 | mit |
| p41 | hermes-agent | peteromallet | 22 | 8,595 | 18.7 | 2026-03-13 | 2026-04-13 | mit |
| p42 | newer-banodoco-website | peteromallet | 6 | 3,450 | 4.7 | 2026-02-12 | 2026-03-02 | mit |
| p43 | reigh | peteromallet | 60 | 71,231 | 128.0 | 2026-03-06 | 2026-03-20 | mit |
| p44 | reigh-workspace | peteromallet | 60 | 82,263 | 143.6 | 2026-04-10 | 2026-05-13 | mit |
| p45 | Veas | peteromallet | 60 | 19,198 | 37.0 | 2026-05-01 | 2026-05-15 | mit |
| p46 | combust-labs/pi-mono-docker | rgruchalski | 25 | 2,698 | 1.2 | 2026-04-16 | 2026-04-26 | apache-2.0 |
| p47 | efgrabber | segin | 8 | 4,703 | 5.3 | 2026-02-07 | 2026-02-27 | none stated |
| p48 | progman | segin | 7 | 7,743 | 16.5 | 2026-01-12 | 2026-02-12 | none stated |
| p49 | test | segin | 39 | 99,476 | 135.8 | 2025-12-31 | 2026-03-07 | none stated |
| p50 | llama-cpp | woctordho | 6 | 329 | 0.7 | 2026-01-12 | 2026-03-03 | mit |
| p51 | rocm-libraries | woctordho | 6 | 1,132 | 2.8 | 2026-01-08 | 2026-04-13 | mit |
| p52 | rocm-systems | woctordho | 20 | 7,220 | 17.4 | 2026-01-28 | 2026-04-13 | mit |
| p53 | test_nunchaku | woctordho | 6 | 1,193 | 2.1 | 2026-01-20 | 2026-01-21 | mit |
| p54 | test_unsloth | woctordho | 7 | 1,945 | 4.0 | 2026-03-16 | 2026-04-06 | mit |
| p55 | transformers-qwen3-moe-fused | woctordho | 56 | 7,841 | 18.5 | 2025-11-06 | 2026-03-17 | mit |
| p56 | conda-forge | xhochy | 15 | 1,517 | 2.5 | 2026-06-18 | 2026-07-23 | bsd-3-clause |
| p57 | blog | zhiyaowang | 7 | 324 | 0.6 | 2026-04-29 | 2026-05-15 | mit |
| p58 | graduate | zhiyaowang | 34 | 40,372 | 63.4 | 2026-03-16 | 2026-05-21 | mit |
| p59 | HUSTPaperTemp-master | zhiyaowang | 15 | 5,805 | 8.1 | 2026-03-12 | 2026-03-12 | mit |
| p60 | probe-sala | zhiyaowang | 14 | 810 | 0.9 | 2026-04-03 | 2026-04-27 | mit |
