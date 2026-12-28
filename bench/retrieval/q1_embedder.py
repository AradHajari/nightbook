"""Question 1: embedder, passage size, and the question before an answer as context.
usage: q1_embedder.py embed MODEL | q1_embedder.py"""
import sys, itertools, time
from concurrent.futures import ProcessPoolExecutor
from store import *

SIZES = (400, 700, 1200)
USES = (("dense",), ("whole", "dense"), ("whole", "closest"), ("words", "dense"), ("whole", "words", "dense"))

def vectors(name, size, model, context):
    return embed(model, [t for _, _, t in cut(prose(name), size, context)], "d")

def run(job):
    name, size = job
    qs = questions(name); out = {}
    st = Store(prose(name), size)
    def keep(label, orders): out[label] = [measure(st, o, gold(q)) for o, q in zip(orders, qs)]
    keep(f"{size} words only", [st.rank(q["question"], use=("whole",)) for q in qs])
    for model, context in itertools.product((A8M, A25M), (False, True)):
        st.vec = vectors(name, size, model, context)
        Q = embed(model, [q["question"] for q in qs], "q")
        for use in USES:
            keep(f"{size} {model.rsplit('-')[-1]} {'+Q' if context else 'plain'} {'+'.join(use)}",
                 [st.rank(q["question"], v, use) for q, v in zip(qs, Q)])
    return name, out

if __name__ == "__main__":
    if sys.argv[1:2] == ["embed"]:
        for name, size, context in itertools.product(SETS, SIZES, (False, True)):
            t = time.time(); v = vectors(name, size, sys.argv[2], context)
            embed(sys.argv[2], [q["question"] for q in questions(name)], "q")
            print(sys.argv[2], name, size, context, len(v), f"{time.time() - t:.1f} s", flush=True)
        sys.exit()
    res = {n: {} for n in SETS}
    with ProcessPoolExecutor(9) as ex:
        for name, out in ex.map(run, itertools.product(SETS, SIZES)): res[name].update(out)
    keys = ("hit@8", "MRR", "in 24", "1000")
    report(res, "700 a25m plain whole+dense", keys)
    # the close calls, each against its own twin
    pick = lambda *labels: {n: {l: r[l] for l in labels} for n, r in res.items()}
    for size in SIZES: report(pick(f"{size} a25m +Q whole+dense", f"{size} a8m +Q whole+dense", f"{size} a25m plain whole+dense", f"{size} a8m plain whole+dense"), f"{size} a25m +Q whole+dense", keys)
    report(pick("700 a8m plain whole+dense", "700 a8m +Q whole+dense"), "700 a8m plain whole+dense", keys)
    report(pick(*(f"{size} {m} +Q whole+dense" for m in ("a8m", "a25m") for size in SIZES)), "700 a8m +Q whole+dense", keys)
