"""Question 3: what lands inside a token budget. How to cut, merge and limit excerpts.

hit    a gold message has an excerpt in the context
share  the largest share of one gold message's text that is in the context
words  when several messages state the answer: the words they share, that are rare and not in the question, are taken
       as the answer; this is their idf-weighted share in the excerpts of gold messages

usage: SIZE=700 RERANK=24 q3_budget.py | q3_budget.py sizes | q3_budget.py rerank (these two compare runs)"""
import sys
from concurrent.futures import ProcessPoolExecutor
from store import *
from q2_reranker import first, second, logits

DEPTH = 50
SENTENCE = re.compile(r"(?<=[.!?])\s+|(?<=[。！？])|\n+")

def sentences(text, least=30):
    """Sentences or lines; a very short one is joined to the next."""
    out, cur = [], ""
    for s in SENTENCE.split(text):
        if not s or not s.strip(): continue
        cur = cur + " " + s if cur else s
        if len(cur) >= least: out.append(cur); cur = ""
    if cur: out.append(cur)
    return out or [text]

def around(best, n, size):
    """The numbers of `size` sentences around the best of n: itself, then the next, then the one before."""
    lo, hi = best, best + 1
    while hi - lo < min(size, n):
        if hi < n and (hi - best <= best - lo or lo == 0): hi += 1
        elif lo > 0: lo -= 1
        else: hi += 1
    return lo, hi

def answer_words(st, q, idf):
    said = [set(toks(st.msgs[i]["say"])) for i in (st.at.get((g["session_id"], g["message"])) for g in q["gold"]) if i is not None]
    if len(said) < 2: return {}
    w = (said[0] & set.union(*said[1:])) - set(toks(q["question"]))
    w = {t: idf[t] for t in w if idf[t] > np.log(100)}  # in fewer than 1% of the messages
    return w if len(w) >= 3 else {}

def pack(rows, budget, per_session=99, merge=False, grow=None):
    """rows: (message, passage, text, tokens, session), best first. grow: a passage's neighbours, as rows. Then half the
    budget goes to the best passages, and the rest first to the neighbours of those, then to further passages."""
    if grow is not None:
        some = pack(rows, budget // 2)
        rows = some + [n for r in some for n in grow[r[1]]] + rows; merge = True
    out, left, seen, have = [], budget, collections.Counter(), set()
    for r in rows:
        joined = merge and ({(r[0], r[1] - 1), (r[0], r[1] + 1)} & have)
        cost = r[3] + (0 if joined else LABEL)
        if cost > left or seen[r[4]] >= per_session or (r[0], r[1]) in have: continue
        out.append(r); left -= cost; seen[r[4]] += 1; have.add((r[0], r[1]))
    return out

def judge(st, q, words, picked):
    g = gold(q); by = collections.defaultdict(list)
    for r in picked:
        if st.key[r[0]] in g: by[r[0]].append(r[2])
    share = max((min(1, sum(map(len, t)) / len(st.msgs[i]["say"])) for i, t in by.items()), default=0)
    got = {t for ts in by.values() for x in ts for t in toks(x)}
    return float(bool(by)), share, sum(v for t, v in words.items() if t in got) / sum(words.values()) if words else np.nan

class Cutter:
    """Turns ranked passages into excerpts, in every way we compare."""
    def __init__(self, st):
        self.st, self.memo = st, {}
        df = collections.Counter(t for m in st.msgs for t in set(toks(m["say"])))
        self.idf = {t: np.log(len(st.msgs) / c) for t, c in df.items()}
        st.at = {k: i for i, k in enumerate(st.key)}

    def rows(self, texts, ids):
        texts, st = list(texts), self.st
        new = [t for t in dict.fromkeys(texts) if t not in self.memo]
        if new: self.memo.update(zip(new, count(new)))
        return [(st.of[i], int(i), t, self.memo[t], st.key[st.of[i]][0]) for t, i in zip(texts, ids)]

    def ways(self, question, qvec, order, logit, vec):
        """label -> (excerpts, options for pack). logit and vec: one entry for each sentence of the passages, in order."""
        st, rows, ask = self.st, self.rows, set(toks(question))
        lead = {}
        for i in order: lead.setdefault(st.of[i], i)
        plain = rows([st.text[i] for i in order], order)
        beside = lambda i, *steps: [i + d for d in steps if 0 <= i + d < len(st.text) and st.of[i + d] == st.of[i]]
        near = [j for i in order for j in beside(i, 0, 1, -1)]
        near3 = [j for at, i in enumerate(order) for j in (beside(i, 0, 1, -1) if at < 3 else [i])]
        out = {"whole messages": (rows([st.msgs[m]["say"] for m in lead], lead.values()), {}),
               "passages": (plain, {}), "passages, neighbours merged": (plain, {"merge": True}),
               "passages with both neighbours": (rows([st.text[j] for j in near], near), {"merge": True}),
               "first 3 with both neighbours": (rows([st.text[j] for j in near3], near3), {"merge": True})}
        for reach in (1, 2):
            steps = [s * d for d in range(1, reach + 1) for s in (1, -1)]
            grow = {int(i): rows([st.text[j] for j in beside(i, *steps)], beside(i, *steps)) for i in order}
            out[f"half, then up to {reach} neighbours a side"] = (plain, {"grow": grow})
        for n in (1, 2, 3, 5): out[f"passages, {n} per session"] = (plain, {"per_session": n})
        parts = [sentences(st.text[i]) for i in order]
        ends = np.cumsum([0] + [len(p) for p in parts])
        best = {"overlap": [int(np.argmax([sum(self.idf.get(t, 0) for t in ask & set(toks(x))) for x in p])) for p in parts],
                "embedding": [int(np.argmax(vec[a:b] @ qvec)) for a, b in zip(ends, ends[1:])],
                "cross-encoder": [int(np.argmax(logit[a:b])) for a, b in zip(ends, ends[1:])]}
        for how, picks in best.items():
            for size in (1, 2, 3):
                texts = [" ".join(p[slice(*around(b, len(p), size))]) for p, b in zip(parts, picks)]
                out[f"{size} by {how}"] = (rows(texts, order), {})
        return out

def show(res, base):
    print("questions with answer words:", {n: sum(not np.isnan(m["words 250"]) for m in r[base]) for n, r in res.items()})
    for kind in ("hit", "share", "words"):
        print(f"\n### {kind} at {BUDGETS} tokens\n")
        report({n: r for n, r in res.items() if kind != "words" or not n.startswith("sharegpt")}, base, [f"{kind} {b}" for b in BUDGETS])

def run(job):
    name, st, qs, orders, ce, vec, Q = job
    cutter = Cutter(st); res, at = collections.defaultdict(list), 0
    for q, order, qv in zip(qs, orders, Q):
        order = order[:DEPTH]; words = answer_words(st, q, cutter.idf)
        n = sum(len(sentences(st.text[i])) for i in order)
        for label, (rows, opt) in cutter.ways(q["question"], qv, order, ce[at:at + n], vec[at:at + n]).items():
            m = {}
            for b in BUDGETS:
                h, s, w = judge(st, q, words, pack(rows, b, **opt))
                m |= {f"hit {b}": h, f"share {b}": s, f"words {b}": w}
            res[label].append(m)
        at += n
    return name, dict(res)

if __name__ == "__main__":
    if sys.argv[1:] == ["sizes"]:
        by = {s: json.load(open(L + f"budget-{s}.json")) for s in (400, 700, 1200) if os.path.exists(L + f"budget-{s}.json")}
        keep = ("passages", "first 3 with both neighbours", "passages with both neighbours", "whole messages")
        show({n: {f"{s}, {k}": by[s][n][k] for s in by for k in keep} for n in SETS}, "700, first 3 with both neighbours"); sys.exit()
    if sys.argv[1:] == ["rerank"]:
        old, new = (json.load(open(L + f"budget-700{x}.json")) for x in ("-first", ""))
        rule = "first 3 with both neighbours"
        show({n: {f"{how}, {k}": r[n][k] for how, r in (("no reranker", old), ("reranker", new)) for k in ("passages", rule)} for n in SETS}, "no reranker, passages")
        show({n: {f"{how}, {rule}": r[n][rule] for how, r in (("no reranker", old), ("reranker", new))} for n in SETS}, f"no reranker, {rule}"); sys.exit()
    with ProcessPoolExecutor(6) as ex:
        ready = list(ex.map(first, SETS)); jobs = []
        for name, (st, qs, orders) in zip(SETS, ready):
            if RERANK: orders = [second(o, l, RERANK, FUSED) for o, l in zip(orders, logits(st, qs, orders, HS, RERANK, True))]
            pairs = [(q["question"], s) for q, o in zip(qs, orders) for i in o[:DEPTH] for s in sentences(st.text[i])]
            jobs.append((name, st, qs, orders, rerank(HS, pairs), embed(MODEL, [s for _, s in pairs], "d"), embed(MODEL, [q["question"] for q in qs], "q")))
            print(name, len(pairs), "sentences", flush=True)
        res = dict(ex.map(run, jobs))
    json.dump(res, open(L + f"budget-{SIZE}{'' if RERANK else '-first'}.json", "w"))
    show(res, "passages")
