"""Question 10: is a note easier to find than what was said? The 30 rules of asked.py among the sessions of thomasmustier:
as a message of their own, in the middle of a longer message, and as the note that Claude wrote of them with `remember`.

Then places for notes among the 24 passages that the reranker reads. 300 short messages that people typed in funes-memory
stand in for other notes, because with 30 notes alone any place would find them."""
from asked import *
from q9_misses import BARS, CHOSEN, passed
from q5_gate import FOREIGN

RULES = [json.loads(l) for l in open(HERE + "asked_rules.jsonl")]
LONGER = "Fix the header on small screens first, it overlaps the menu, and then find out why the tests are so slow. {} Tell me when both are done, I look at it tonight."
FORMS = {"a message of its own": lambda r: r["said"], "inside a longer message": lambda r: LONGER.format(r["said"]),
         "a note": lambda r: f"{', '.join(r['about'])}: {r['note']}", "a note without its subjects": lambda r: r["note"]}
AS_IS = "-2, as it is"

def with_places(st, q, v, places, more):
    """The first 24 with the best notes among them, which take the last places or come on top."""
    notes = np.array([m["s"].startswith(("rule ", "note ")) for m in st.msgs]); top = candidates(st, q, v)
    if not places: return top
    best = candidates(st, q, v, ~notes)[:places]; new = [i for i in best if i not in top]
    return np.concatenate([top if more else top[:24 - len(new)], new]).astype(int)

if __name__ == "__main__":
    rest = prose("thomasmustier"); vec = embed(MODEL, [t for *_, t in cut(rest, SIZE, CONTEXT)], "d")
    def store(msgs): return Store(rest + msgs, SIZE, np.concatenate([vec, embed(MODEL, [m["say"] for m in msgs], "d")]))
    def message(name, text): return {"s": name, "m": 0, "r": "user", "say": text, "asked": ""}
    asks = {PLAIN: [(r["n"], r["question"]) for r in RULES],
            "the agents' queries": [(r["n"], r["query"]) for r in ROWS if r["set"] == "rules" and r["wording"] == "new" and r["query"]]}
    def ask(st, qs, Q, places=0, more=False):
        """For every question: is its rule among those read, and with either bar the first, in the first 8, in 1000 tokens; is anything shown."""
        text = [t for *_, t in cut(st.msgs, SIZE, True)]; tops = [with_places(st, q, v, places, more) for (_, q), v in zip(qs, Q)]
        x = iter(rerank(HS, [(q, text[i]) for (_, q), top in zip(qs, tops) for i in top])); out = []
        for (n, _), top in zip(qs, tops):
            l = np.array([next(x) for _ in top]); g = {(f"rule {n}", 0)}; m = {"read": float(any(st.key[st.of[i]] in g for i in top))}
            for b in (AS_IS, CHOSEN):
                order = top[passed(l, *BARS[b])]; r = rr(st.hits(order), g)
                m |= {b + " first": float(r == 1), b + " first 8": float(r > 0), b + " 1000": float(bool(fits(st, order, 1000) & g)), b + " shown": float(len(order) > 0)}
            out.append(m)
        return out
    def table(title, runs, keys):
        base = next(iter(runs.values())); print(f"| {title} | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 1))
        for label, run in runs.items():
            a, b = ({k: np.array([m[k] for m in x]) for k in keys} for x in (base, run))
            print(f"| {label} | " + " | ".join(f"{b[k].mean():.3f}" + ("" if run is base else " " + better(a[k], b[k])) for k in keys) + " |")
        print(flush=True)
    keys = ["read", AS_IS + " first 8", CHOSEN + " first", CHOSEN + " first 8", CHOSEN + " 1000"]
    others = list(dict.fromkeys(m["say"].strip() for m in prose("funes-memory") if m["r"] == "user" and 40 <= len(m["say"].strip()) <= 250 and "\n" not in m["say"].strip()))
    others = [others[i] for i in np.random.default_rng(0).permutation(len(others))[:300]]; print(f"{len(others)} other notes\n")
    noted = store([message(f"rule {r['n']}", FORMS["a note"](r)) for r in RULES] + [message(f"note {i}", t) for i, t in enumerate(others)])
    places = {"none": (0, False), "4 of the 24": (4, False), "8 of the 24": (8, False), "4 more": (4, True), "8 more": (8, True)}
    for label, qs in asks.items():
        Q = embed(MODEL, [q for _, q in qs], "q")
        own = {form: rerank(HS, [(q, f(RULES[n])) for n, q in qs]) for form, f in FORMS.items()}
        print("the rule alone, median score: " + ", ".join(f"{form} {np.median(x):+.1f}" for form, x in own.items()) + "\n")
        table(f"{label}, {len(qs)}", {form: ask(store([message(f"rule {r['n']}", f(r)) for r in RULES]), qs, Q) for form, f in FORMS.items()}, keys)
        table(f"{label}, places for notes", {p: ask(noted, qs, Q, *how) for p, how in places.items()}, keys)
    real = [q["question"] for q in questions("thomasmustier")]; G = [gold(q) for q in questions("thomasmustier")]; Q = embed(MODEL, real, "q")
    text = [t for *_, t in cut(noted.msgs, SIZE, True)]; runs = {}
    for p, how in places.items():
        tops = [with_places(noted, q, v, *how) for q, v in zip(real, Q)]; x = iter(rerank(HS, [(q, text[i]) for q, top in zip(real, tops) for i in top])); runs[p] = []
        for top, g in zip(tops, G):
            order = top[passed(np.array([next(x) for _ in top]), *BARS[CHOSEN])]; runs[p].append({"first 8": float(rr(noted.hits(order), g) > 0), "1000": float(bool(fits(noted, order, 1000) & g))})
    table("the set's own 100 questions, whose answers are no notes", runs, ["first 8", "1000"])
    other = [(-1, q["question"]) for f in FOREIGN["thomasmustier"] for q in questions(f)[:100]]; Q = embed(MODEL, [q for _, q in other], "q")
    table(f"about something else, {len(other)}", {p: ask(noted, other, Q, *how) for p, how in places.items()}, [CHOSEN + " shown"])
