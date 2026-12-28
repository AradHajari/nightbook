"""Question 9: agents do not ask as people do. How does the search do on the queries that they write, and what helps?

results/asked_queries.jsonl holds 240 questions of the sets and, for three agent programs and two descriptions of `query`,
the query that the program sent to `recall` for each. agent_queries.py made it.
The six sets and 120 questions of LongMemEval.
usage: asked.py shape | asked.py (the search as the program does it, and the cheap repairs)"""
import sys
from concurrent.futures import ProcessPoolExecutor
from program import *
from q5_gate import FOREIGN
from q6_longmemeval import NAME, asked, sessions, vectors, build

ROWS = [json.loads(l) for l in open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "results/asked_queries.jsonl"))]
WHO = list(dict.fromkeys(r["who"] for r in ROWS)); WORDINGS = list(dict.fromkeys(r["wording"] for r in ROWS)); PLAIN = "the question"
# Made by hand, in the shape of the query that failed in a real session: the question, then a list.
LIST = " Readiness, agreed decisions, blockers, gates, project conventions and latest results"
END = re.compile(r".*?(?:[?？!！。]|\.(?=\s))", re.S)

def sentence(q): m = END.match(q); return m.group().strip() if m else q
def sentences(q): return len([s for s in re.split(r"[?？!！。]|\.(?=\s|$)", q) if s.strip()])
def words(q): return re.findall(f"[{CJK}]|[^\\W_{CJK}]+", q)  # a Chinese character counts as a word
def cut_to(n):
    def f(q): w = list(re.finditer(f"[{CJK}]|[^\\W_{CJK}]+", q)); return q[:w[n - 1].end()] if len(w) > n else q
    return f

def styles():
    """style -> (set, number of the question) -> the query"""
    out = {PLAIN: {(r["set"], r["n"]): r["question"] for r in ROWS}}
    for w in WORDINGS:
        for who in WHO: out[f"{who}, {w}"] = {(r["set"], r["n"]): r["query"] for r in ROWS if (r["who"], r["wording"]) == (who, w) and r["query"]}
    out["question + its keywords"] = {k: f"{q} {out[WHO[0] + ', old'][k]}" for k, q in out[PLAIN].items() if k in out[WHO[0] + ", old"]}
    out["question + a general list"] = {k: q + LIST for k, q in out[PLAIN].items()}
    return out

READ = {"whole": lambda q: q, "first": sentence, "16 words": cut_to(16), "32 words": cut_to(32)}
# name: what the embedder reads, what the reranker reads for the order, what it reads for the bar, the bar, and
# from where on the best 3 below the bar are shown too, always or only if none reaches the bar
REPAIRS = {"as it is": ("whole", "whole", "whole"), "a: first sentence": ("whole", "first", "first"),
           "b: 16 words": ("whole", "16 words", "16 words"), "b: 32 words": ("whole", "32 words", "32 words"),
           "c: the larger": ("whole", "larger", "larger"), "d: order whole, bar first": ("whole", "whole", "first"),
           "d: order whole, bar larger": ("whole", "whole", "larger"), "d: order first, bar larger": ("whole", "first", "larger"),
           "e: embed first": ("first", "whole", "whole"), "e: embed mean": ("mean", "whole", "whole"),
           "a + e first": ("first", "first", "first"), "c + e first": ("first", "larger", "larger"), "c + e mean": ("mean", "larger", "larger"),
           **{f"f: bar {b}": ("whole", "whole", "whole", b) for b in (-3, -4, -6)},
           **{f"g: else 3 from {b}": ("whole", "whole", "whole", -2, b) for b in (-4, -6, -8)},
           "h: and 3 from -6": ("whole", "whole", "whole", -2, -6, True), "a + g from -6": ("whole", "first", "first", -2, -6), "c + g from -6": ("whole", "larger", "larger", -2, -6)}
KEYS = ("hit@8", "MRR", "500", "1000", "refused", "weak"); OTHER = ("shown", "sure", "tokens")
NONE = {k: np.nan for k in (*KEYS, *OTHER)}

HERE = os.path.dirname(os.path.abspath(__file__)) + "/results/"
def rules():
    """30 rules that a person mentions in passing, written by hand, among the sessions of a set."""
    said = [json.loads(l)["said"] for l in open(HERE + "asked_rules.jsonl")]; rest = prose("thomasmustier")
    msgs = [{"s": f"rule {i}", "m": 0, "r": "user", "say": t, "asked": ""} for i, t in enumerate(said)]
    vec = [embed(MODEL, [t for *_, t in cut(m, SIZE, CONTEXT)], "d") for m in (rest, msgs)]
    return Store(rest + msgs, SIZE, np.concatenate(vec))
def store(name): st, _ = load(name); st.tokens; return st
def own_stores():
    """Every question of LongMemEval has a memory of its own."""
    msgs, by, (vec, start), qs = prose(NAME), sessions(), vectors(), asked()
    return {(NAME, n): build(qs[n], msgs, by, vec, start) for n in sorted({r["n"] for r in ROWS if r["set"] == NAME})}

def run():
    """repair -> style -> set -> key -> measures; a question of another set has a key of its own and no answer."""
    with ProcessPoolExecutor(7) as ex: mine = ex.submit(own_stores); stores = dict(zip(SETS, ex.map(store, SETS))) | mine.result() | {"rules": rules()}
    texts = {n: [t for *_, t in cut(st.msgs, SIZE, True)] for n, st in stores.items()}
    G = {n: [gold(q) for q in (asked() if n == NAME else questions(n))] for n in (*SETS, NAME)} | {"rules": [{(f"rule {i}", 0)} for i in range(30)]}
    code = [k for k in styles()[PLAIN] if k[0] in FOREIGN[NAME]]; home = dict(zip(code, [n for n in stores if n[0] == NAME]))
    asks = [(s, n, k, q) for s, qs in styles().items() for k, q in qs.items() for n in stores if n in (k[0], k) or n in SETS and k[0] in FOREIGN[n] or home.get(k) == n]
    vec = {r: embed(MODEL, [READ[r](a[3]) for a in asks], "q") for r in ("whole", "first")}
    vec["mean"] = vec["whole"] + vec["first"]
    known = {}
    def pool(e, i):
        s, n, k, q = asks[i]; at = (n, q, READ["first"](q) if e != "whole" else "", e)
        if at not in known: known[at] = candidates(stores[n], q, vec[e][i])
        return known[at]
    pools = {e: [pool(e, i) for i in range(len(asks))] for e in vec}
    score = {}
    for s in styles():  # one style at a time, so that each is kept when another changes
        pairs = list(dict.fromkeys((f(a[3]), texts[a[1]][p]) for r, f in READ.items() for e in vec for a, ps in zip(asks, pools[e])
                                   if a[0] == s and (e == "whole" or r in ("whole", "first")) for p in ps))
        start = time.time(); score |= zip(pairs, rerank(HS, pairs)); print(s, len(pairs), "pairs", f"{time.time() - start:.0f} s", file=sys.stderr, flush=True)
    @functools.lru_cache(None)
    def judged(n, k, kept):
        st, g = stores[n], G[k[0]][k[1]]
        return judge(st.hits(kept), g, [bool(fits(st, kept, x) & g) for x in BUDGETS])
    out = {}
    for name, (e, order, reads, *more) in REPAIRS.items():
        bar, rest, always = (*more, *(-2, None, False)[len(more):])
        out[name] = collections.defaultdict(dict)
        for (s, n, k, q), ps in zip(asks, pools[e]):
            def read(r):
                if r == "larger": return np.maximum(read("whole"), read("first"))
                return np.array([score[READ[r](q), texts[n][p]] for p in ps])
            l, b = read(order), read(reads); by = np.argsort(-l, kind="stable"); some = by[b[by] >= bar]
            if rest is not None and (always or not len(some)): some = np.concatenate([some, by[(b[by] < bar) & (b[by] >= rest)][:3]])
            by = some
            st, kept = stores[n], ps[by]; best = b[by].max() if len(by) else -99
            if n in (k[0], k):
                m = judged(n, k, tuple(kept.tolist())); found = any(st.key[st.of[p]] in G[k[0]][k[1]] for p in ps)
                out[name][s][k[0], k] = NONE | m | {"refused": float(not len(by)) if found else np.nan, "weak": float(best < 1) if len(by) else np.nan}
            else: out[name][s][n if n in SETS else NAME, k] = NONE | {"shown": float(len(by) > 0), "sure": float(best >= 1), "tokens": float(sum(st.tokens[i] + LABEL for i in packed(st, kept, 1000)))}
    return out

def table(rows, base):
    """rows: label -> (set, key) -> measures. Means, then each against the base on the same questions."""
    for title, sets, mine in (("own questions, the six sets", SETS, True), ("own questions, LongMemEval", [NAME], True), ("rules said in passing", ["rules"], True),
                              ("questions of another set, the six sets", SETS, False), ("questions about code, LongMemEval", [NAME], False)):
        keys = KEYS if mine else OTHER
        print(f"| {title} | n | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 2))
        for label, r in rows.items():
            ks = [k for k in rows[base] if k in r and k[0] in sets and (k[0] == k[1][0]) == mine]; cells = []
            if not ks: continue
            for x in keys:
                a, b = (np.array([rows[l][k][x] for k in ks], float) for l in (base, label)); ok = ~np.isnan(a + b)
                cells.append(f"{np.nanmean(b):.3f}" + ("" if label == base else " " + better(a[ok], b[ok]).split(" p=")[0]))
            print(f"| {label} | {len(ks)} | " + " | ".join(cells) + " |")
        print()

def together(parts):
    """The mean over the agents that asked, so that a question counts once."""
    mean = lambda v: np.nan if np.isnan(v).any() else float(np.mean(v))
    return {k: {x: mean([p[k][x] for p in parts if k in p]) for x in NONE} for k in {k: 0 for p in parts for k in p}}

if __name__ == "__main__":
    S = styles()
    if sys.argv[1:] == ["shape"]:
        print("| | queries | characters, median | words, median | most words | more than one sentence | a question mark | as asked |\n|" + "---|" * 8)
        for s, qs in S.items():
            n = [len(words(q)) for q in qs.values()]; share = lambda f: f"{np.mean([f(k, q) for k, q in qs.items()]):.2f}"
            print(f"| {s} | {len(qs)} | {np.median([len(q) for q in qs.values()]):.0f} | {np.median(n):.0f} | {max(n)} | {share(lambda k, q: sentences(q) > 1)} | {share(lambda k, q: '?' in q or '？' in q)} | {share(lambda k, q: q.strip() == S[PLAIN][k].strip())} |")
        sys.exit()
    R = run(); now = R["as it is"]
    print("### The search as it is\n"); table(now, PLAIN)
    print("### The same by set: hit@8, MRR, 500, 1000, refused\n\n| | " + " | ".join((*SETS, NAME, "rules")) + " |\n|" + "---|" * (len(SETS) + 3))
    for s, r in now.items():
        some = lambda n: [m for k, m in r.items() if k[0] == k[1][0] == n]
        print(f"| {s} | " + " | ".join("/".join(f"{np.nanmean([m[x] for m in some(n)]):.2f}" for x in KEYS[:5]) if some(n) else "-" for n in (*SETS, NAME, "rules")) + " |")
    groups = {PLAIN: [PLAIN], **{f"agents, {w} description": [f"{who}, {w}" for who in WHO] for w in WORDINGS},
              "question + its keywords": ["question + its keywords"], "question + a general list": ["question + a general list"]}
    print("\n### The three agents together\n"); mean = {g: together([now[s] for s in some]) for g, some in groups.items()}; table(mean, PLAIN)
    # Only where an agent wrote a query with every description.
    every = lambda who, w: {k: m for k, m in now[f"{who}, {w}"].items() if all(k in now[f"{who}, {x}"] for x in WORDINGS)}
    print("### Against the new description\n"); table({w: together([every(who, w) for who in WHO]) for w in ("new", "old", "own")}, "new")
    for g, some in groups.items():
        print(f"\n### Repairs: {g}\n"); table({name: together([r[s] for s in some]) for name, r in R.items()}, "as it is")
