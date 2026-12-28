"""Question 2: is a cross-encoder over the first passages worth its time?
usage: q2_reranker.py small (hs-rerank-1 only) | q2_reranker.py (with bge-reranker-v2-m3, minutes on a GPU)"""
import sys
from concurrent.futures import ProcessPoolExecutor
from store import *

POOLS = (16, 24, 32, 50)

def first(name):
    st, Q = load(name)
    qs = questions(name)
    return st, qs, [st.rank(q["question"], v) for q, v in zip(qs, Q)]

def second(order, logit, n, fused):
    """Passages with the first n reordered by the cross-encoder, alone or fused with their first rank."""
    by = np.argsort(-logit[:n], kind="stable")
    if fused:
        place = np.empty(len(by)); place[by] = np.arange(len(by))
        by = np.argsort(-(1 / (61 + np.arange(len(by))) + 1 / (61 + place)), kind="stable")
    return np.concatenate([order[by], order[n:]])

def logits(st, qs, orders, model, n=max(POOLS), context=False):
    """The cross-encoder's logit for each question's first n passages."""
    text = [t for *_, t in cut(st.msgs, SIZE, True)] if context else st.text
    x = rerank(model, [(q["question"], text[i]) for q, o in zip(qs, orders) for i in o[:n]])
    return np.split(x, np.cumsum([len(o[:n]) for o in orders])[:-1])

if __name__ == "__main__":
    small, res, bars = "small" in sys.argv, {}, {}
    with ProcessPoolExecutor(6) as ex: ready = list(ex.map(first, SETS))
    for name, (st, qs, orders) in zip(SETS, ready):
        G = [gold(q) for q in qs]
        out = res[name] = {"no reranker": [measure(st, o, g) for o, g in zip(orders, G)]}
        for model, context in ((HS, False), (HS, True)) if small else ((HS, False), (HS, True), (BGE, False), (BGE, True)):
            L = logits(st, qs, orders, model, context=context)
            if (model, context) == (HS, True):
                bars[name] = {f"only those above {b}": [measure(st, o[:24][np.argsort(-l[:24], kind="stable")][:int((l[:24] >= b).sum())], g)
                                                        for o, l, g in zip(orders, L, G)] for b in (-99, -4, -2, 0, 1, 2)}
            for n in POOLS:
                for fused in (False, True):
                    label = f"{model.split('/')[1]}{' +Q' if context else ''} {n} {'fused' if fused else 'alone'}"
                    out[label] = [measure(st, second(o, l, n, fused), g) for o, l, g in zip(orders, L, G)]
    report(res, "no reranker")
    print("\n### leaving out each passage below a bar\n")
    report({n: {"hs-rerank-1 +Q 24 alone": r["hs-rerank-1 +Q 24 alone"], **bars[n]} for n, r in res.items()}, "hs-rerank-1 +Q 24 alone", ["500", "1000", "2000", "used"])
    print("\n### evidence in a token budget\n")
    report(res, "no reranker", [str(b) for b in BUDGETS])
    print("\n### the four sets of coding agents only: the ShareGPT questions stay close to what the person asked\n")
    report({n: r for n, r in res.items() if not n.startswith("sharegpt")}, "no reranker", ["hit@8", "MRR"] + [str(b) for b in BUDGETS])
    pick = lambda labels: {n: {l: r[l] for l in labels} for n, r in res.items()}
    for n in () if small else POOLS: report(pick([f"{m} {n} {how}" for m in ("hs-rerank-1 +Q", "bge-reranker-v2-m3 +Q") for how in ("alone", "fused")]), f"hs-rerank-1 +Q {n} alone", ("hit@8", "MRR", "500", "1000"))
    report(pick([f"hs-rerank-1 +Q {n} alone" for n in POOLS]), "hs-rerank-1 +Q 24 alone", ("hit@8", "MRR", "250", "500", "1000", "2000"))
