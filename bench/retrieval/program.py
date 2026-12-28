"""The shipped program against this lab, question by question, and which of the program's differences costs or gains what.

First `cargo run --release --example recall_eval -- FOLDER SET…`, which writes FOLDER/answers/<set>.jsonl. Then
usage: PROGRAM=FOLDER program.py | PROGRAM=FOLDER program.py longmemeval (its questions may be split over several files)
Words alone, with an empty FOLDER/models: PROGRAM=FOLDER program.py foreign writes questions of another set for the program
to be asked too, and program.py words ANSWERS… compares runs kept under other names than `answers`.
program.py change BEFORE AFTER: two folders of answers, question by question.
program.py bar BEFORE AFTER: the same for LongMemEval, the rules, and questions about something else.

lab          the first 24 passages reordered, the rest after them, up to 50; from 1000 tokens the first 3 with neighbours
no weak      the same without what scores below -2 and without the passages the second model did not read
one each     and only the closest passage of a message, 300 passages deep, each text once: the program's rules in Python"""
import glob, sys
from concurrent.futures import ProcessPoolExecutor
from store import *
from q2_reranker import first, second, logits

FOLDER = os.path.expanduser(os.environ["PROGRAM"])
KEYS = ("hit@1", "hit@5", "hit@8", "MRR", *map(str, BUDGETS))

def candidates(st, question, qvec, hide=None):
    """The program's first 24: messages by their words and by their closest passage, joined by rank. `hide` leaves messages out."""
    total = collections.defaultdict(float); words = st.whole.scores(question); cos = st.vec @ qvec
    if hide is not None: words = np.where(hide, 0, words); cos = np.where(hide[st.of], -1, cos)
    for r, i in enumerate(np.argsort(-words, kind="stable")[:100]):
        if words[i] > 0: total[i] += 1 / (60 + r)
    for r, i in enumerate(dict.fromkeys(st.of[np.argsort(-cos, kind="stable")[:300]])): total[i] += 1 / (60 + r)
    out, seen = [], set()
    for i in sorted(total, key=lambda i: -total[i]):
        if st.msgs[i]["say"] in seen: continue
        seen.add(st.msgs[i]["say"])
        out.append(st.start[i] + int(np.argmax(cos[st.start[i]:st.start[i + 1]])))
        if len(out) == 24: break
    return np.array(out)

def laid(st, order, budget):
    """The messages in the context, its tokens and its number of excerpts. From 1000 tokens on, the first 3 passages come with their neighbours if these fit."""
    left, got, have, many = budget, set(), set(), 0
    for at, i in enumerate(order):
        near = [j for j in (i - 1, i, i + 1) if 0 <= j < len(st.of) and st.of[j] == st.of[i]] if budget >= 1000 and at < 3 else [i]
        for some in (near, [i]):
            cost = sum(st.tokens[j] for j in some if j not in have) + LABEL
            if cost <= left: left -= cost; got.add(st.key[st.of[i]]); have.update(some); many += 1; break
    return got, budget - left, many

def fits(st, order, budget): return laid(st, order, budget)[0]

def judge(hits, g, within):
    r = next((i for i, h in enumerate(hits[:8], 1) if h in g), 0)
    return {"hit@1": float(r == 1), "hit@5": float(0 < r <= 5), "hit@8": float(r > 0), "MRR": 1 / r if r else 0.0, **{str(b): float(x) for b, x in zip(BUDGETS, within)}}

def ready(name):
    st, qs, orders = first(name); st.tokens
    Q = embed(MODEL, [q["question"] for q in qs], "q")
    return st, qs, orders, [candidates(st, q["question"], v) for q, v in zip(qs, Q)]

def longmemeval():
    """Every question has a memory of its own. The 30 whose id ends in _abs have no answer."""
    qs = [json.loads(l) for l in open(L + "sets/longmemeval-questions.jsonl")]
    said = {a["question"]: a for f in glob.glob(f"{FOLDER}/answers/longmemeval*.jsonl") for a in map(json.loads, open(f))}
    kinds = collections.defaultdict(list); none = [said[q["question"]] for q in qs if q["id"].endswith("_abs")]
    for q in (q for q in qs if not q["id"].endswith("_abs")):
        a, want = said[q["question"]], set(q["sessions"]); ids = list(dict.fromkeys(a["sessions"]))
        m = {f"{w} @{k}": float((any if w == "any" else all)(s in ids[:k] for s in want)) for k in (5, 10) for w in ("any", "all")}
        m |= {str(b): float(x) if q["gold"] else np.nan for b, x in zip(BUDGETS, a["within"])} | {"nothing": float(not ids), "weak": float(a["weak"])}
        for kind in ("all", q["kind"]): kinds[kind].append(m)
    keys = list(kinds["all"][0]); print("| questions | n | " + " | ".join(keys) + " |\n|" + "---|" * (len(keys) + 2))
    for kind, ms in kinds.items(): print(f"| {kind} | {len(ms)} | " + " | ".join(f"{np.nanmean([m[k] for m in ms]):.3f}" for k in keys) + " |")
    print(f"\nthe {len(none)} without an answer: nothing {np.mean([not a['gold'] for a in none]):.2f}, a weak match {np.mean([a['weak'] for a in none]):.2f}")

def foreign():
    from q5_gate import FOREIGN
    for name in SETS:
        rows = [json.dumps({"question": q["question"], "gold": []}, ensure_ascii=False) + "\n" for f in FOREIGN[name] for q in questions(f)[:100]]
        if rows: open(f"{FOLDER}/questions/foreign-{name}.jsonl", "w").writelines(rows)

def change(before, after):
    said = lambda folder, name: [json.loads(l) for l in open(f"{os.path.expanduser(folder)}/{name}.jsonl")]
    res = {n: {k: [judge(a["gold"], {True}, a["within"]) for a in said(f, n)] for k, f in (("before", before), ("after", after))} for n in SETS}
    report(res, "before", KEYS)

def bar(before, after):
    def said(folder, pattern): return [json.loads(l) for f in sorted(glob.glob(f"{os.path.expanduser(folder)}/{pattern}.jsonl")) for l in open(f)]
    none = {q["question"] for q in map(json.loads, open(L + "sets/longmemeval-questions.jsonl")) if q["id"].endswith("_abs")}
    answered = lambda a: a["question"] not in none
    kinds = {"LongMemEval": ("longmemeval*", answered), "rules": ("rules", lambda a: "blockers" not in a["question"]),
             "LongMemEval, no answer": ("longmemeval*", lambda a: not answered(a)), "about something else": ("foreign-*", lambda a: True)}
    measure = lambda a: judge(a["gold"], {True}, a["within"]) | {"shown": float(bool(a["gold"])), "sure": float(bool(a["gold"]) and not a["weak"])}
    keys = ("hit@1", "hit@8", "MRR", "500", "1000", "2000", "shown", "sure")
    for kind, (pattern, take) in kinds.items():
        old, new = ([measure(a) for a in said(f, pattern) if take(a)] for f in (before, after)); assert len(old) == len(new) > 0
        print(f"| {kind}, {len(old)} | before | now | difference |\n|---|---|---|---|")
        for k in keys if "no answer" not in kind and "else" not in kind else keys[-2:]:
            a, b = (np.array([m[k] for m in x]) for x in (old, new)); print(f"| {k} | {a.mean():.3f} | {b.mean():.3f} | {better(a, b)} |")
        print()

def words(runs):
    print("own questions: hit@8, MRR, answer within 1000 tokens, nothing, a weak match; questions of another set: nothing, a weak match\n")
    print("| run | " + " | ".join(SETS) + " |\n|" + "---|" * (len(SETS) + 1))
    for run in runs:
        cell = []
        for name in SETS:
            mine, other = ([json.loads(l) for l in open(f)] if os.path.exists(f := f"{FOLDER}/{run}/{x}{name}.jsonl") else [] for x in ("", "foreign-"))
            quiet = lambda said: [np.mean([not a["gold"] for a in said]), np.mean([a["weak"] for a in said])] if said else [np.nan] * 2
            m = [judge(a["gold"], {True}, a["within"]) for a in mine]
            cell.append(" ".join(f"{x:.2f}" for x in [np.mean([x[k] for x in m]) for k in ("hit@8", "MRR", "1000")] + quiet(mine)) + "; " + " ".join(f"{x:.2f}" for x in quiet(other)))
        print(f"| {run} | " + " | ".join(cell) + " |")

if __name__ == "__main__":
    if sys.argv[1:] == ["foreign"]: foreign(); sys.exit()
    if sys.argv[1:2] == ["words"]: words(sys.argv[2:]); sys.exit()
    if sys.argv[1:] == ["longmemeval"]: longmemeval(); sys.exit()
    if sys.argv[1:2] == ["bar"]: bar(*sys.argv[2:]); sys.exit()
    if sys.argv[1:2] == ["change"]: change(*sys.argv[2:]); sys.exit()
    res = {}
    with ProcessPoolExecutor(3) as ex: stores = list(ex.map(ready, SETS))
    for name, (st, qs, orders, each) in zip(SETS, stores):
        G = [gold(q) for q in qs]; out = res[name] = {}
        def add(label, orders): out[label] = [judge(st.hits(o), g, [bool(fits(st, o, b) & g) for b in BUDGETS]) for o, g in zip(orders, G)]
        strong = lambda orders, L: [second(o[:24], l, 24, False)[:int((l >= -2).sum())] for o, l in zip(orders, L)]
        L = logits(st, qs, orders, HS, 24, True)
        add("lab", [second(o, l, 24, False)[:50] for o, l in zip(orders, L)])
        add("no weak", strong(orders, L))
        add("one each", strong(each, logits(st, qs, each, HS, 24, True)))
        said = [json.loads(l) for l in open(f"{FOLDER}/answers/{name}.jsonl")]
        assert [a["question"] for a in said] == [q["question"] for q in qs]
        out["the program"] = [judge(a["gold"], {True}, a["within"]) for a in said]
    report(res, "lab", KEYS[:4]); report(res, "lab", KEYS[4:])
    report({n: {k: r[k] for k in ("one each", "the program")} for n, r in res.items()}, "one each", KEYS)
