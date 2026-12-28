"""Question 6: LongMemEval-S with the chosen setting. Every question has its own store of about 50 sessions.
usage: q6_longmemeval.py embed | q6_longmemeval.py | q6_longmemeval.py gate"""
import sys, itertools
from concurrent.futures import ProcessPoolExecutor
from store import *
from q2_reranker import second
from q3_budget import DEPTH, Cutter, pack, judge, sentences

NAME = "longmemeval"

def asked(answerable=True):
    """Questions with an answer, or the 30 whose id ends in _abs, which have none."""
    qs = [json.loads(l) for l in open(L + "sets/longmemeval-questions.jsonl")]
    return [q for q in qs if q["id"].endswith("_abs") != answerable]

def sessions():
    by = collections.defaultdict(list)
    for i, m in enumerate(prose(NAME)): by[m["s"]].append(i)
    return by

def build(q, msgs, by, vec, start):
    ids = [i for s in dict.fromkeys(q["haystack"]) for i in by[s]]
    return Store([msgs[i] for i in ids], SIZE, np.concatenate([vec[start[i]:start[i + 1]] for i in ids]))

def vectors():
    rows = cut(prose(NAME), SIZE, CONTEXT)
    return embed(MODEL, [t for *_, t in rows], "d"), np.searchsorted([i for i, *_ in rows], np.arange(len(prose(NAME)) + 1))

def first(part):
    """Passages for every question, for words alone, meaning alone and both."""
    qs = asked(); Q = embed(MODEL, [q["question"] for q in qs], "q"); msgs, by, (vec, start) = prose(NAME), sessions(), vectors()
    out = []
    for j in range(part, len(qs), 8):
        st = build(qs[j], msgs, by, vec, start)
        orders = {"+".join(u): st.rank(qs[j]["question"], Q[j], u) for u in (("whole",), ("dense",), USE)}
        out.append((j, st, Q[j], orders))
    return out

def recall(st, order, q):
    """Session recall: any and all of the answering sessions among the first 5 and 10."""
    ids = list(dict.fromkeys(st.key[st.of[i]][0] for i in order)); want = set(q["sessions"])
    return {f"{w} @{k}": float((any if w == "any" else all)(s in ids[:k] for s in want)) for k in (5, 10) for w in ("any", "all")}

def said(q, st, rows):
    """Is the answer, word for word, in an excerpt of a marked message? Only for answers that are written there."""
    g, a = gold(q), " ".join(toks(q["answer"]))
    inside = lambda text: f" {a} " in f" {' '.join(toks(text))} "
    if len(a) < 4 or not any(k in g and inside(m["say"]) for k, m in zip(st.key, st.msgs)): return np.nan
    return float(any(st.key[r[0]] in g and inside(r[2]) for r in rows))

def pieces(job):
    q, st, qv, order, logit, vec = job; res = {}
    for label, (rows, opt) in Cutter(st).ways(q["question"], qv, order, logit, vec).items():
        m = {}
        for b in BUDGETS:
            got = pack(rows, b, **opt); h, s, _ = judge(st, q, {}, got)
            m |= {f"hit {b}": h if q["gold"] else np.nan, f"share {b}": s if q["gold"] else np.nan, f"answer {b}": said(q, st, got)}
        res[label] = m
    return res

def signals(part):
    """What the gate can look at, for answerable questions, the same with the answering sessions hidden, the 30 without an
    answer, and questions about code asked of the same stores."""
    msgs, by, (vec, start) = prose(NAME), sessions(), vectors(); out = []
    qs = asked(); none = asked(False); code = [q for n in ("funes-memory", "sharegpt-en", "thomasmustier") for q in questions(n)[:100]]
    jobs = [("answerable", q, q) for q in qs] + [("removed", q, q) for q in qs] + [("no answer", q, q) for q in none] + \
           [("foreign", q, qs[i]) for i, q in enumerate(code)]
    Q = embed(MODEL, [q["question"] for _, q, _ in jobs], "q")
    for j in range(part, len(jobs), 8):
        kind, q, home = jobs[j]; st = build(home, msgs, by, vec, start); text = [t for *_, t in cut(st.msgs, SIZE, True)]
        hide = np.array([m["s"] in q["sessions"] for m in st.msgs]) if kind == "removed" else None
        top = st.rank(q["question"], Q[j], USE, hide=hide)[:24]; ask = set(toks(q["question"]))
        df = collections.Counter(t for p in st.text for t in set(toks(p)))
        idf = {t: np.log(1 + len(st.text) / (1 + df[t])) for t in ask}
        out.append({"set": NAME, "kind": kind, "question": q["question"], "type": q.get("kind"), "texts": [text[i] for i in top],
                    "found": kind == "answerable" and any(st.key[st.of[i]] in gold(q) for i in top), "cosine": float(max(st.vec[top] @ Q[j])),
                    "words": max(sum(x for t, x in idf.items() if t in set(toks(st.text[i]))) for i in top) / sum(idf.values())})
    return out

def gate():
    with ProcessPoolExecutor(8) as ex: rows = [r for out in ex.map(signals, range(8)) for r in out]
    x, at = rerank(HS, [(r["question"], t) for r in rows for t in r["texts"]]), 0
    for r in rows: n = len(r.pop("texts")); r["reranker"] = float(x[at:at + n].max()); at += n
    json.dump(rows, open(L + "gate-longmemeval.json", "w"))
    kinds = ("removed", "no answer", "foreign")
    print("stores of about 1,000 passages; questions:", {k: sum(r["kind"] == k for r in rows) for k in ("answerable", *kinds)}, "found", sum(r["found"] for r in rows))
    print("| bar | refused although found | " + " | ".join(f"{k}, let through" for k in kinds) + " |\n|" + "---|" * 5)
    for b in (-5, -4, -3, -2, -1, 0, 1, 2, 3):
        print(f"| {b} | {np.mean([r['reranker'] < b for r in rows if r['found']]):.2f} | " + " | ".join(f"{np.mean([r['reranker'] >= b for r in rows if r['kind'] == k]):.2f}" for k in kinds) + " |")

if __name__ == "__main__":
    if sys.argv[1:] == ["gate"]: gate(); sys.exit()
    if sys.argv[1:] == ["embed"]: print(len(vectors()[0]), "passages"); sys.exit()
    qs = asked()
    with ProcessPoolExecutor(8) as ex: ready = sorted((r for out in ex.map(first, range(8)) for r in out), key=lambda r: r[0])
    print(len(qs), "questions; passages in a store, median", int(np.median([len(st.text) for _, st, *_ in ready])))
    pool = []
    for q, (_, st, _, o) in zip(qs, ready):
        text = [t for *_, t in cut(st.msgs, SIZE, True)]
        pool += [(q["question"], text[i]) for i in o["+".join(USE)][:50]]
    x, at, found, final = rerank(HS, pool), 0, collections.defaultdict(list), []
    for q, (_, st, _, orders) in zip(qs, ready):
        base = orders["+".join(USE)]; l = x[at:at + len(base[:50])]; at += len(l)
        orders |= {f"rerank {n} {'fused' if f else 'alone'}": second(base, l, n, f) for n in (16, 24, 32, 50) for f in (False, True)}
        for label, o in orders.items(): found[label].append(recall(st, o, q))
        final.append((orders[f"rerank {RERANK} {'fused' if FUSED else 'alone'}"] if RERANK else base)[:DEPTH])
    print("\n### session recall\n"); report({"LongMemEval-S": found}, "+".join(USE), ["any @5", "all @5", "any @10", "all @10"])
    kinds = {k: {l: [m for m, q in zip(ms, qs) if q["kind"] == k] for l, ms in found.items()} for k in sorted({q["kind"] for q in qs})}
    report(kinds, "+".join(USE), ["any @5", "all @5"])
    pairs = [(q["question"], s) for q, (_, st, *_), o in zip(qs, ready, final) for i in o for s in sentences(st.text[i])]
    logit, vec, at, jobs = rerank(HS, pairs), embed(MODEL, [s for _, s in pairs], "d"), 0, []
    for q, (_, st, qv, _), o in zip(qs, ready, final):
        n = sum(len(sentences(st.text[i])) for i in o)
        jobs.append((q, st, qv, o, logit[at:at + n], vec[at:at + n])); at += n
    with ProcessPoolExecutor(10) as ex: got = list(ex.map(pieces, jobs, chunksize=8))
    res = {l: [g[l] for g in got] for l in got[0]}
    print(sum(not np.isnan(m["answer 250"]) for m in res["passages"]), "questions have an answer written word for word in the evidence")
    for kind in ("hit", "share", "answer"):
        print(f"\n### {kind} at {BUDGETS} tokens\n"); report({"LongMemEval-S": res}, "passages", [f"{kind} {b}" for b in BUDGETS])
