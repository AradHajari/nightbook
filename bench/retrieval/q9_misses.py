"""Question 9: what the bar costs, where the answers that we miss at 1000 tokens get lost, and what more room brings.

All 676 questions of the six sets, those of LongMemEval that have marked messages, and the 30 rules of asked.py. The first
24 and their order are the program's. `better` pairs the questions."""
import sys
from concurrent.futures import ProcessPoolExecutor
from program import *
from asked import rules
from q5_gate import FOREIGN
from q6_longmemeval import NAME, asked, sessions, vectors, build

RULES = "rules"; ALL = (*SETS, NAME, RULES)
ROOM = (500, 750, 1000, 1250, 1500, 2000, 2500, 3000, 4000)
# name: the bar, how many below it are shown too, and from where on. "else": only if nothing reaches the bar
BARS = {"-2, as it is": (-2, 0, 0), "-3": (-3, 0, 0), "-4": (-4, 0, 0), "-6": (-6, 0, 0), "else 1 from -6": (-2, 1, -6), "else 2 from -6": (-2, 2, -6),
        "else 3 from -4": (-2, 3, -4), "else 3 from -5": (-2, 3, -5), "else 3 from -6": (-2, 3, -6), "else 3 from -8": (-2, 3, -8), "else 5 from -6": (-2, 5, -6),
        **{f"and {n} from {b}": (-2, n, b) for n, b in ((1, -6), (2, -6), (3, -4), (3, -5), (3, -6), (3, -8), (5, -6))}}
CHOSEN = "and 3 from -6"

def passed(l, bar, most, rest, only_if_none=False):
    """The places in the first 24 that are shown, best first."""
    by = np.argsort(-l, kind="stable"); some = by[l[by] >= bar]
    if only_if_none and len(some): return some
    return np.concatenate([some, by[(l[by] < bar) & (l[by] >= rest)][:most]])

def row(st, text, name, kind, q, v, g):
    """One question: its store is reduced to what the later steps need."""
    sess = {s for s, _ in g}; hide = np.array([m["s"] in sess for m in st.msgs]) if kind == "removed" else None
    top = candidates(st, q, v, hide)
    return {"set": name, "kind": kind, "q": q, "g": g if kind == "answerable" else set(), "top": top, "texts": [text[i] for i in top]}

def measures(st, r):
    """For every bar and room: is the answer in the context, its tokens and excerpts; and where a missed one was lost."""
    l, top, g = r["l"], r["top"], r["g"]; is_gold = np.array([st.key[st.of[i]] in g for i in top]); out = {}
    for name, how in BARS.items():
        kept = passed(l, *how, name.startswith("else")); order = top[kept]
        m = out[name] = {"shown": float(len(kept) > 0), "sure": float(len(kept) > 0 and l[kept].max() >= 1), "hit@8": float(rr(st.hits(order), g) > 0)}
        for b in ROOM if name in ("-2, as it is", CHOSEN) else (1000,):
            got, used, many = laid(st, order, b); m |= {f"{b}": float(bool(got & g)), f"tokens {b}": float(used), f"excerpts {b}": float(many)}
        if m["1000"]: m["lost"] = "found"
        elif not is_gold.any(): m["lost"] = "first 24"
        elif not is_gold[kept].any(): m["lost"] = "bar"
        # It passed the bar and did not fit. Would it have fitted in the order that it came in?
        elif fits(st, top[np.sort(kept)], 1000) & g: m["lost"] = "reranker"
        else: m["lost"] = "room"
    return out

def six(name):
    st, qs = store_of(name); text = [t for *_, t in cut(st.msgs, SIZE, True)]; st.tokens
    G = [gold(q) if name != RULES else {(f"rule {i}", 0)} for i, q in enumerate(qs)]
    jobs = [(k, q["question"], g) for k in ("answerable", "removed") for q, g in zip(qs, G)] + [("foreign", q["question"], set()) for f in FOREIGN.get(name, ()) for q in questions(f)[:100]]
    Q = embed(MODEL, [q for _, q, _ in jobs], "q")
    return [row(st, text, name, k, q, v, g) for (k, q, g), v in zip(jobs, Q)], st

def store_of(name):
    if name == RULES: return rules(), [json.loads(l) for l in open(os.path.dirname(os.path.abspath(__file__)) + "/results/asked_rules.jsonl")]
    return load(name)[0], questions(name)

def own(part):
    """Every question of LongMemEval has a memory of its own. 30 have no answer there."""
    msgs, by, (vec, start) = prose(NAME), sessions(), vectors(); qs = [q for q in asked() if q["gold"]]
    code = [q for f in FOREIGN[NAME] for q in questions(f)[:40]]
    jobs = [(k, q["question"], gold(q), q) for k in ("answerable", "removed") for q in qs] + [("no answer", q["question"], set(), q) for q in asked(False)] + \
           [("foreign", q["question"], set(), qs[i]) for i, q in enumerate(code)]
    Q = embed(MODEL, [j[1] for j in jobs], "q"); out, stores, seen = [], [], {}
    for j in range(part, len(jobs), PARTS):
        k, q, g, home = jobs[j]
        st = build(home, msgs, by, vec, start); st.tokens
        out.append(row(st, [t for *_, t in cut(st.msgs, SIZE, True)], NAME, k, q, Q[j], g)); stores.append(st.small())
    return out, stores

class Small:
    """What `measures` needs of a store."""
    def __init__(self, st): self.of, self.key, self.tokens = st.of, st.key, st.tokens
    hits = Store.hits
Store.small = lambda self: Small(self)
PARTS = 8

def one_table(title, rows, bars, kinds, keys, base="-2, as it is"):
    print(f"### {title}\n")
    for label, some in kinds.items():
        rs = [r for r in rows if some(r)]
        print(f"| {label}, {len(rs)} | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 1))
        for b in bars:
            cells = []
            for k in keys:
                a, x = ([r["m"][n][k] for r in rs] for n in (base, b)); cells.append(f"{np.mean(x):.3f}" + ("" if b == base else " " + better(a, x).split(" p=")[0]))
            print(f"| {b} | " + " | ".join(cells) + " |")
        print()

if __name__ == "__main__":
    with ProcessPoolExecutor(7) as ex:
        a = [ex.submit(six, n) for n in (*SETS, RULES)]; vectors(); b = [ex.submit(own, p) for p in range(PARTS)]
        rows, stores = [], []
        for f in a: x, st = f.result(); rows += x; stores += [st.small()] * len(x)
        for f in b: x, s = f.result(); rows += x; stores += s
    pairs = [(r["q"], t) for r in rows for t in r["texts"]]; print(len(rows), "questions,", len(pairs), "pairs", file=sys.stderr, flush=True)
    x = rerank(HS, pairs); at = 0
    for r, st in zip(rows, stores): n = len(r.pop("texts")); r["l"] = x[at:at + n]; at += n; r["m"] = measures(st, r)
    of = lambda kind, sets: lambda r: r["kind"] == kind and r["set"] in sets
    one_table("What the bar costs: questions with an answer", rows, BARS, {"six sets": of("answerable", SETS), "LongMemEval": of("answerable", [NAME]), "rules": of("answerable", [RULES])}, ("hit@8", "1000", "shown", "tokens 1000", "excerpts 1000"))
    one_table("What the bar costs: questions without an answer", rows, BARS, {"about something else, six sets": of("foreign", SETS), "about something else, LongMemEval": of("foreign", [NAME]),
              "the answer taken out, six sets": of("removed", SETS), "the answer taken out, LongMemEval": of("removed", [NAME]), "the 30 of LongMemEval": of("no answer", [NAME])}, ("shown", "sure", "tokens 1000", "excerpts 1000"))
    print("### The two ways against each other, questions with an answer: hit@8, tokens\n")
    for label, sets in (("six sets", SETS), ("LongMemEval", [NAME]), ("rules", [RULES])):
        x, y = ([r["m"][b] for r in rows if of("answerable", sets)(r)] for b in ("else 3 from -6", "and 3 from -6"))
        print(f"{label}: " + ", ".join(better([m[k] for m in x], [m[k] for m in y]) for k in ("hit@8", "tokens 1000")))
    print()
    print("### Where the answers missed at 1000 tokens are lost, share of all questions\n")
    for b in ("-2, as it is", "else 3 from -6", CHOSEN):
        print(f"| {b} | n | found | first 24 | bar | reranker | room |\n|---|---|---|---|---|---|---|")
        for n in (*ALL, "six sets, all questions"):
            rs = [r["m"][b]["lost"] for r in rows if r["kind"] == "answerable" and (r["set"] == n or n.startswith("six") and r["set"] in SETS)]
            print(f"| {n} | {len(rs)} | " + " | ".join(f"{np.mean([x == k for x in rs]):.3f}" for k in ("found", "first 24", "bar", "reranker", "room")) + " |")
        print()
    print(f"### More room, with {CHOSEN}: the answer is in the context / mean tokens\n\n| room | " + " | ".join(ALL) + " | six sets | against 1000, all with an answer |\n|" + "---|" * (len(ALL) + 3))
    for b in ROOM:
        some = lambda n: [r["m"][CHOSEN] for r in rows if r["kind"] == "answerable" and (r["set"] in n)]
        cell = lambda n: f"{np.mean([m[str(b)] for m in some(n)]):.3f}/{np.mean([m[f'tokens {b}'] for m in some(n)]):.0f}"
        print(f"| {b} | " + " | ".join(cell([n]) for n in ALL) + f" | {cell(SETS)} | {better([m['1000'] for m in some(ALL)], [m[str(b)] for m in some(ALL)])} |")
