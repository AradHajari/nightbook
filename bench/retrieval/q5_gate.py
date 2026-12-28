"""Question 5: when is the honest answer "nothing relevant"?

Stores of about 10,000, 30,000 and 100,000 passages grow around each set's gold sessions: first the set's own sessions,
then filler from other sets. Three kinds of question are asked of each store: answerable ones, the same ones with their
gold sessions hidden ("removed"), and questions of another set in the same language ("foreign")."""
import random, sys
from concurrent.futures import ProcessPoolExecutor
from sklearn.linear_model import LogisticRegression
from sklearn.metrics import roc_auc_score
from store import *
from q6_longmemeval import NAME, asked

SETS = [*SETS, NAME]
STEPS = (10_000, 30_000, 100_000)
FOREIGN = {"funes-memory": ("sharegpt-en", "thomasmustier"), "sharegpt-en": ("funes-memory", "thomasmustier"),
           "thomasmustier": ("funes-memory", "sharegpt-en"), "sharegpt-zh": ("swe-chat-zh",), "swe-chat-zh": ("sharegpt-zh",), "swe-chat-pt": (),
           NAME: ("funes-memory", "sharegpt-en", "thomasmustier")}
FILLER = {"funes-memory": ("longmemeval",), "sharegpt-en": ("longmemeval",), "thomasmustier": ("longmemeval",),
          "sharegpt-zh": ("thomasmustier", "longmemeval"), "swe-chat-zh": ("thomasmustier", "longmemeval"), "swe-chat-pt": ("longmemeval",), NAME: ()}
POOL = 24

def own(name): return asked() if name == NAME else questions(name)

def grow(name):
    """The set's messages and filler as (set, index in prose(set)), whole sessions, in the order they join the store."""
    rnd = random.Random(0); order = []
    gold_sessions = {g["session_id"] for q in own(name) for g in q["gold"]}
    for source in (name, *FILLER[name]):
        by = collections.defaultdict(list)
        for i, m in enumerate(prose(source)): by[m["s"]].append(i)
        ids = sorted(by); rnd.shuffle(ids)
        if source == name: ids.sort(key=lambda s: s not in gold_sessions)
        order += [(source, i) for s in ids for i in by[s]]
    return order

def ask(name):
    """For every step and question: kind, whether the gold is in the pool, the pool's texts, top cosine, word coverage."""
    order = grow(name); out = []
    vecs, rows = {}, {}
    for source in (name, *FILLER[name]):
        c = cut(prose(source), SIZE, CONTEXT); rows[source] = np.array([i for i, _, _ in c])
        vecs[source] = embed(MODEL, [t for *_, t in c], "d")
    sizes = {s: np.bincount(r, minlength=len(prose(s))) for s, r in rows.items()}
    start = {s: np.concatenate([[0], np.cumsum(n)]) for s, n in sizes.items()}
    total = np.cumsum([sizes[s][i] for s, i in order])
    mine = own(name)
    all_asked = [("answerable", q) for q in mine] + [("removed", q) for q in mine] + \
            [("foreign", q) for f in FOREIGN[name] for q in questions(f)[:100]]
    Q = embed(MODEL, [q["question"] for _, q in all_asked], "q")
    gold_count = sum(m["s"] in {g["session_id"] for q in mine for g in q["gold"]} for m in prose(name))
    for step in STEPS:
        n = max(int(np.searchsorted(total, step)), gold_count)
        part = order[:n]
        msgs = [prose(s)[i] | {"s": s + "/" + prose(s)[i]["s"]} for s, i in part]
        vec = np.concatenate([vecs[s][start[s][i]:start[s][i + 1]] for s, i in part])
        st = Store(msgs, SIZE, vec)
        shown = [t for *_, t in cut(msgs, SIZE, True)]
        df = collections.Counter(t for p in st.text for t in set(toks(p)))
        for (kind, q), v in zip(all_asked, Q):
            g = {(name + "/" + s, m) for s, m in gold(q)} if kind != "foreign" else set()
            hide = np.array([m["s"] in {s for s, _ in g} for m in msgs]) if kind == "removed" else None
            top = st.rank(q["question"], v, USE, hide=hide)[:POOL]
            idf = {t: np.log(1 + len(st.text) / (1 + df[t])) for t in set(toks(q["question"]))}
            cover = [sum(x for t, x in idf.items() if t in set(toks(st.text[i]))) / sum(idf.values()) for i in top]
            out.append({"set": name, "step": step, "size": len(st.text), "kind": kind, "question": q["question"],
                        "found": any(st.key[st.of[i]] in g for i in top), "texts": [shown[i] for i in top],
                        "cosine": float(max(vec[top] @ v)), "words": max(cover)})
    return out

SCORES = ("reranker", "cosine", "words")

def scores(r): return [r["reranker"], r["cosine"], r["words"]]
def answered(r): return r["kind"] == "answerable" and r["found"]

def logistic(train):
    """A small logistic combination; every set, size and kind of question weighs the same."""
    train = [r for r in train if r["kind"] != "answerable" or r["found"]]
    n = collections.Counter((r["set"], r["step"], answered(r)) for r in train)
    m = LogisticRegression(alpha=0.1, max_iter=5000)
    m.fit([scores(r) for r in train], [answered(r) for r in train],
          sample_weight=[1 / n[r["set"], r["step"], answered(r)] for r in train])
    return m

def bar(rows, score, lost=0.05):
    """The bar that refuses the share `lost` of the questions whose answer was found."""
    return float(np.quantile([r[score] for r in rows if answered(r)], lost))

def rates(rows, score, bar):
    """Refused although the answer was found; let through although there is none, for removed and foreign questions."""
    share = lambda x: np.mean(x) if x else np.nan
    return (share([r[score] < bar for r in rows if answered(r)]),
            *(share([r[score] >= bar for r in rows if r["kind"] == k]) for k in ("removed", "foreign")))

def by_set(title, cell):
    """One line per store size, one column per set."""
    print(f"\n#### {title}\n\n| | store | " + " | ".join(SETS) + " | mean |\n|" + "---|" * (len(SETS) + 3))
    for label, step, values in cell:
        v = np.array(values, float)
        print(f"| {label} | {step // 1000}k | " + " | ".join("/".join("-" if np.isnan(x) else f"{x:.2f}" for x in np.atleast_1d(c)) for c in [*v, np.nanmean(v, 0)]) + " |")

def analyse(rows):
    part = lambda name, step: [r for r in rows if r["set"] == name and r["step"] == step]
    for name in SETS:  # each set is judged by a combination fitted on the others
        m = logistic([r for r in rows if r["set"] != name])
        for r in rows:
            if r["set"] == name: r["logistic"] = float(m.decision_function([scores(r)])[0])
    def auc(rs, score, kind):
        y = [r for r in rs if answered(r) or r["kind"] == kind]
        return roc_auc_score([answered(r) for r in y], [r[score] for r in y]) if any(not answered(r) for r in y) else np.nan
    for kind in ("removed", "foreign"):
        by_set(f"ROC AUC, answerable against {kind}", [(s, step, [auc(part(n, step), s, kind) for n in SETS]) for s in (*SCORES, "logistic") for step in STEPS])
    for s in (*SCORES, "logistic"):
        by_set(f"{s}: the bar that loses 5% of the found answers, on each set by itself", [(s, step, [bar(part(n, step), s) for n in SETS]) for step in STEPS])
        by_set(f"{s}: removed/foreign questions let through at that bar", [(s, step, [rates(part(n, step), s, bar(part(n, step), s))[1:] for n in SETS]) for step in STEPS])

    print("\n#### One bar for every set, fitted on the other sets\n")
    print("lost/removed let through/foreign let through")
    def held_out(label, fit):
        """fit(train) gives a function row -> score, already with its bar at 0."""
        for name in SETS:
            f = fit([r for r in rows if r["set"] != name])
            for r in rows:
                if r["set"] == name: r[label] = f(r)
        by_set(label, [(label, step, [rates(part(n, step), label, 0) for n in SETS]) for step in STEPS])
        f = fit(rows); print("fitted on all sets:", f.words)
    held_out("one fixed bar", lambda tr: fixed(tr, "reranker"))
    held_out("bar that rises with the store", rising)
    held_out("combination, fixed bar", combined)

    for b, name in ((-2, "refuse below -2"), (1, "call it weak below 1")):
        by_set(f"{name}: found answers below the bar/removed/foreign questions at or above it", [(name, step, [rates(part(n, step), "reranker", b) for n in SETS]) for step in STEPS])

    print("\n#### The same bar everywhere, all sizes together\n\nlost/removed let through/foreign let through")
    print("| score | bar | " + " | ".join(SETS) + " | mean |\n|" + "---|" * (len(SETS) + 3))
    for s, bars in (("reranker", np.arange(-4, 3.1, 0.5)), ("cosine", np.arange(0.44, 0.62, 0.03)), ("words", np.arange(0.1, 0.51, 0.05))):
        for b in bars:
            v = np.array([rates([r for r in rows if r["set"] == n], s, b) for n in SETS])
            print(f"| {s} | {b:.2f} | " + " | ".join("/".join("-" if np.isnan(x) else f"{x:.2f}" for x in c) for c in [*v, np.nanmean(v, 0)]) + " |")

def mean_bar(rows, score):
    """The mean over sets of the bar at the smallest size, so that a large set does not decide alone."""
    return np.mean([bar([r for r in rows if r["set"] == n and r["step"] == s], score) for n in {r["set"] for r in rows} for s in STEPS])

def fixed(train, score):
    b = mean_bar(train, score); f = lambda r: r[score] - b
    f.words = f"{score} >= {b:.2f}"; return f

def rising(train):
    """The bar follows what unanswerable questions reach: the 90th percentile of removed and foreign ones, against log10(size)."""
    names = {r["set"] for r in train}; x, y = [], []
    for n in names:
        for s in STEPS:
            rs = [r for r in train if r["set"] == n and r["step"] == s]
            x.append(rs[0]["grown"]); y.append(np.mean([np.mean([r["reranker"] for r in rs if r["kind"] == k]) for k in ("removed", "foreign") if any(r["kind"] == k for r in rs)]))
    slope = np.polyfit(x, y, 1)[0]
    lift = lambda r: r["reranker"] - slope * r["grown"]
    b = np.mean([np.quantile([lift(r) for r in train if r["set"] == n and answered(r)], 0.05) for n in names])
    f = lambda r: lift(r) - b
    f.words = f"reranker >= {b:.2f} + {slope:.2f} * log10(passages / 10000)"; return f

def combined(train):
    m = logistic(train); value = lambda r: float(m.decision_function([scores(r)])[0])
    b = np.mean([np.quantile([value(r) for r in train if r["set"] == n and answered(r)], 0.05) for n in {r["set"] for r in train}])
    f = lambda r: value(r) - b
    f.words = " + ".join(f"{c:.3f} * {k}" for c, k in zip(m.coef_[0], SCORES)) + f" >= {b - m.intercept_[0]:.3f}"; return f

if __name__ == "__main__":
    if sys.argv[1:] == ["show"]: analyse(json.load(open(L + "gate.json"))); sys.exit()
    with ProcessPoolExecutor(7) as ex: rows = [r for out in ex.map(ask, SETS) for r in out]
    x = rerank(HS, [(r["question"], t) for r in rows for t in r["texts"]]); at = 0
    for r in rows:
        n = len(r.pop("texts")); r["all"] = x[at:at + n].tolist(); r["reranker"] = max(r["all"]); at += n
        r["grown"] = np.log10(r["size"] / 10_000)
    json.dump(rows, open(L + "gate.json", "w"))
    for name in SETS:
        print(name, "store sizes", sorted({r["size"] for r in rows if r["set"] == name}),
              "found", [f"{np.mean([r['found'] for r in rows if r['set'] == name and r['kind'] == 'answerable' and r['step'] == s]):.2f}" for s in STEPS])
    analyse(rows)
