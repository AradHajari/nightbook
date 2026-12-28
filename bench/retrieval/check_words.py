"""Do our words equal those of SQLite's `porter unicode61`? And what does stemming change for words alone?"""
import sqlite3
from store import *

for name in ("funes-memory", "swe-chat-pt", "swe-chat-zh"):
    said = [m["say"] for m in prose(name)][:3000]
    db = sqlite3.connect(":memory:"); db.execute("create virtual table t using fts5(x, tokenize='porter unicode61')")
    db.execute("create virtual table v using fts5vocab(t, 'row')"); db.executemany("insert into t values(?)", [(s,) for s in said])
    theirs = {w for w, in db.execute("select term from v") if not RUN.search(w)}
    ours = {w for s in said for w in toks(s) if not RUN.search(w)}
    print(f"{name}: {len(theirs)} words in SQLite, {len(ours)} here, {len(ours & theirs)} the same", sorted(ours ^ theirs)[:8])
for name in SETS:
    qs = questions(name); msgs = prose(name); key = [(m["s"], m["m"]) for m in msgs]; row = []
    for stem in ("0", "1"):
        os.environ["STEM"] = stem; word.cache_clear(); b = BM25([m["say"] for m in msgs])
        row.append([rr([key[i] for i in np.argsort(-b.scores(q["question"]), kind="stable")[:8]], gold(q)) for q in qs])
    a, b = map(np.array, row)
    print(f"{name}: plain {(a > 0).sum()}/{a.mean():.3f}, stemmed {(b > 0).sum()}/{b.mean():.3f}; hit@8 {better(a > 0, b > 0)}; MRR {better(a, b)}")
