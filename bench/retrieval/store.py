"""A searchable store of passages, the way the app keeps them, and the statistics to compare two settings."""
import functools
import numpy as np, tiktoken
from scipy.stats import binomtest
from lab import *

SETS = os.environ["SETS"].split(",") if "SETS" in os.environ else list(QF)
A8M, A25M = "hotchpotch/bekko-embedding-v1-a8m", "hotchpotch/bekko-embedding-v1-a25m"
HS, BGE = "hindsight-ai/hs-rerank-1", "BAAI/bge-reranker-v2-m3"
BUDGETS = (250, 500, 1000, 2000, 4000)
LABEL = 20  # tokens every excerpt costs on top of its text: date, project, agent, speaker, id
O200K = tiktoken.get_encoding("o200k_base")

def count(texts):
    return np.array([len(t) for t in O200K.encode_ordinary_batch(list(texts), num_threads=4)])

@functools.lru_cache(None)
def prose(name):
    """What people and agents said, each message with the last thing the person said before it."""
    out, asked = [], {}
    for m in messages(name):
        if m["r"] in ("user", "assistant") and m["say"].strip():
            out.append({"s": m["s"], "m": m["m"], "r": m["r"], "say": m["say"], "asked": asked.get(m["s"], "")})
            if m["r"] == "user": asked[m["s"]] = m["say"]
    return out

def cut(msgs, size=700, context=False):
    """(message number, passage, the text it is embedded as) for every passage."""
    out = []
    for i, m in enumerate(msgs):
        before = f"Q: {m['asked'][:200]}\nA: " if context and m["r"] == "assistant" and m["asked"] else ""
        after = "\n" + m["head"] if m.get("head") else ""
        out += [(i, p, before + p + after) for p in split(m["say"], size)]
    return out

class Store:
    def __init__(self, msgs, size=700, vec=None):
        """msgs: dicts with s (session), m (position), r (role), say, asked and maybe head, a line added to the index."""
        head = ["\n" + m["head"] if m.get("head") else "" for m in msgs]
        rows = cut(msgs, size)
        self.msgs, self.vec = msgs, vec
        self.key = [(m["s"], m["m"]) for m in msgs]
        self.text = [p for _, p, _ in rows]
        self.of = np.array([i for i, _, _ in rows])                            # passage -> message
        self.start = np.searchsorted(self.of, np.arange(len(msgs) + 1))        # message -> its first passage
        self.whole = BM25([m["say"] + h for m, h in zip(msgs, head)])
        self.words = BM25([p + head[i] for i, p, _ in rows])

    @functools.cached_property
    def tokens(self): return count(self.text)

    def rank(self, question, qvec=None, use=("whole", "dense"), depth=100, hide=None):
        """The first `depth` passages by reciprocal rank fusion. A message found by its words credits its best passage.
        hide: a mask of messages to leave out."""
        total = np.zeros(len(self.text))
        cos = self.vec @ qvec if qvec is not None else None
        seen = np.ones(len(self.msgs)) if hide is None else ~hide
        if cos is not None and hide is not None: cos = np.where(hide[self.of], -1, cos)
        def credit(scores, to=None):
            top = np.argsort(-scores, kind="stable")[:depth]
            top = top[scores[top] > 0]
            np.add.at(total, top if to is None else [to(i) for i in top], 1 / (60 + 1 + np.arange(len(top))))
        words = self.words.scores(question) * seen[self.of] if "words" in use or cos is None else None
        best = cos if cos is not None else words
        one = lambda i: self.start[i] + int(np.argmax(best[self.start[i]:self.start[i + 1]]))
        if "whole" in use: credit(self.whole.scores(question) * seen, one)
        if "words" in use: credit(words)
        if "dense" in use: credit(cos)
        if "closest" in use: credit(np.maximum.reduceat(cos, self.start[:-1]), one)  # only the closest passage of a message
        top = np.argsort(-total, kind="stable")[:depth]
        return top[total[top] > 0]

    def hits(self, order):
        """Passages -> the messages they come from, each once."""
        return list(dict.fromkeys(self.key[self.of[i]] for i in order))

def gold(q): return {(g["session_id"], g["message"]) for g in q["gold"]}
def rr(hits, g, k=8): return next((1 / i for i, h in enumerate(hits[:k], 1) if h in g), 0.0)

def packed(store, order, budget):
    """The passages that fit in the budget, in ranked order; one that does not fit is skipped."""
    out, left = [], budget
    for i in order:
        cost = store.tokens[i] + LABEL
        if cost <= left: out.append(i); left -= cost
        if left < LABEL + 10: break
    return out

def better(a, b, seed=0, n=5000):
    """b against a on the same questions: mean difference with its bootstrap 95% interval; for yes/no also McNemar's p."""
    a, b = np.asarray(a, float), np.asarray(b, float); d = b - a
    means = d[np.random.default_rng(seed).integers(0, len(d), (n, len(d)))].mean(1)
    lo, hi = np.percentile(means, [2.5, 97.5])
    text = f"{d.mean():+.3f} [{lo:+.3f}, {hi:+.3f}]"
    if set(np.unique([a, b])) <= {0, 1}:
        up, down = int((d > 0).sum()), int((d < 0).sum())
        text += f" p={binomtest(up, up + down).pvalue if up + down else 1:.3f}"
    return text

def measure(st, order, g):
    """What one ranked list of passages is worth for one question with gold messages g."""
    hits = st.hits(order)
    return {"used": float(sum(st.tokens[i] + LABEL for i in packed(st, order, 1000))), "hit@8": float(rr(hits, g) > 0), "MRR": rr(hits, g), "in 24": float(any(st.key[st.of[i]] in g for i in order[:24])),
            **{str(b): float(any(st.key[st.of[i]] in g for i in packed(st, order, b))) for b in BUDGETS}}

def report(res, base, keys=("hit@8", "MRR", "1000")):
    """res: set -> setting -> one dict of measures per question. A table, then every setting against the base."""
    first = next(iter(res.values()))
    get = lambda r, label, k: np.array([x[k] for x in r[label]], float)
    print(" / ".join(keys) + ", mean over questions; last column: mean of the sets")
    print("| setting | " + " | ".join(res) + " | mean |\n|" + "---|" * (len(res) + 2))
    for label in first:
        cell = [[np.nanmean(get(r, label, k)) if len(r[label]) else np.nan for k in keys] for r in res.values()]
        print(f"| {label} | " + " | ".join("/".join(f"{x:.3f}" for x in c) for c in cell + [np.nanmean(cell, 0)]) + " |")
    print(f"\nagainst '{base}', all questions of all sets: " + " | ".join(keys) + "\n| setting | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 1))
    for label in first:
        pair = []
        for k in keys:
            a, b = (np.concatenate([get(r, x, k) for r in res.values()]) for x in (base, label))
            ok = ~np.isnan(a + b); pair.append(better(a[ok], b[ok]))
        print(f"| {label} | " + " | ".join(pair) + " |")
    print(flush=True)

# The setting chosen by question 1; the later questions build on it.
MODEL, CONTEXT, USE = A8M, True, ("whole", "dense")
SIZE = int(os.environ.get("SIZE", 700))

def load(name):
    """A set's store at the chosen setting, and its questions' vectors."""
    msgs = prose(name)
    return Store(msgs, SIZE, embed(MODEL, [t for *_, t in cut(msgs, SIZE, CONTEXT)], "d")), \
        embed(MODEL, [q["question"] for q in questions(name)], "q")
RERANK, FUSED = int(os.environ.get("RERANK", 24)), False  # chosen by question 2; the reranker reads the question before an answer too
