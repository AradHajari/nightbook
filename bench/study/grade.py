"""Grades the readers' answers, blind to reader and condition.

usage: grade.py first     GPT grades all answers of the projects that are complete
       grade.py second    Claude Sonnet grades those of a random 20% of the questions, and prints the agreement
       grade.py all       if kappa is below 0.7: Sonnet grades everything, and Gemini decides where the two differ

All different answers to a question are graded together, in random order. "I do not know" needs no model: it is wrong if
the question can be answered, and right if not. grades.jsonl has one line for each question, reader and condition.
"""
import collections, hashlib, json, random, re, sys
from ask import HERE, STUDY, Full, ask, each, gemini, gpt, prompt, rows, sonnet, write

SEED, EACH, CONDITIONS = 20261227, 15, 6
UNKNOWN = re.compile(r"\W*i (?:do not|don.?t) know\W*", re.I)
READERS = ("qwen", "inkling")


def questions(): return {q["id"]: q["question"] for name in ("questions", "stress") for q in rows(HERE / f"{name}.jsonl")}


def references(): return {r["id"]: r for name in ("references", "stress-references") for r in rows(HERE / f"{name}.jsonl")}


def answers():
    """{question: [different answers in random order]}, without those that say they do not know. Only of questions that both
    readers have answered under every condition."""
    out, seen = collections.defaultdict(set), collections.Counter()
    for name in READERS:
        path = STUDY / "read" / f"{name}.jsonl"
        for r in rows(path) if path.exists() else []:
            seen[r["id"]] += 1
            if r["answer"] and not UNKNOWN.fullmatch(r["answer"]): out[r["id"]].add(r["answer"])
    return {id: random.Random(f"{SEED} {id}").sample(sorted(found), len(found)) for id, found in out.items() if seen[id] == len(READERS) * CONDITIONS}


def whole(ids):
    """The questions of the projects in which all questions have been answered, so that a group never changes later."""
    seen = collections.Counter(r["id"] for name in READERS for r in rows(STUDY / "read" / f"{name}.jsonl"))
    open_ = {id[:3] for id in ids if seen[id] < len(READERS) * CONDITIONS}
    return [id for id in ids if id[:3] not in open_]


def grade(step, model, ids, keys=None):
    """{(question, answer): right} for all answers to these questions."""
    refs, asks, found = references(), questions(), answers()
    items = [{"id": id, "question": asks[id], "reference": refs[id]["answer"] if refs[id]["answerable"] else "not answerable",
              "answers": {n: a for n, a in enumerate(found[id], 1) if not keys or (id, a) in keys}} for id in sorted(ids) if id in refs and found.get(id)]
    items = [i for i in items if i["answers"]]
    projects = [[i for i in items if i["id"][:3] == p] for p in sorted({i["id"][:3] for i in items})]
    groups = [part[i:i + EACH] for part in projects for i in range(0, len(part), EACH)]
    def one(group):
        text = json.dumps(group, ensure_ascii=False, indent=0)
        want = {i["id"] for i in group}
        check = lambda a: None if isinstance(a, list) and {x.get("id") for x in a} >= want and all(isinstance(x.get("correct"), list) for x in a) else "ids are missing"
        try: said = ask(step, hashlib.sha256(text.encode()).hexdigest()[:12], model, prompt("grade", items=text), check=check) or []
        except Full: return {}
        right = {x["id"]: {int(n) for n in x["correct"]} for x in said}
        return {(i["id"], a): n in right[i["id"]] for i in group if i["id"] in right for n, a in i["answers"].items()}
    out = {}
    for part in each(one, groups, 3): out |= part
    return out, sum(len(i["answers"]) for i in items)


def kappa(a, b):
    both = [(a[k], b[k]) for k in a.keys() & b.keys()]
    if not both: return None, 0
    same = sum(x == y for x, y in both) / len(both)
    p, q = sum(x for x, _ in both) / len(both), sum(y for _, y in both) / len(both)
    chance = p * q + (1 - p) * (1 - q)
    return round((same - chance) / (1 - chance), 3) if chance < 1 else 1.0, len(both)


def main(step):
    refs = references(); every = whole(sorted(refs))
    first, n = grade("grades", gpt, every)
    print(len(first), "of", n, "different answers graded")
    fifth = [id for id in every if random.Random(f"{SEED} second {id}").random() < .2]
    final, extra = dict(first), {}
    if step in ("second", "all"):
        second, _ = grade("grades-second", sonnet, fifth if step == "second" else every)
        value, both = kappa(first, second); extra = {"kappa": value, "graded by both": both, "same": sum(first[k] == second[k] for k in first.keys() & second.keys())}
        print(extra)
        if step == "all":
            differ = {k for k in first.keys() & second.keys() if first[k] != second[k]}
            final |= grade("grades-third", gemini, {id for id, _ in differ}, differ)[0]
    out = []
    for name in READERS:
        path = STUDY / "read" / f"{name}.jsonl"
        for r in rows(path) if path.exists() else []:
            if r["id"] not in refs: continue
            known = not r["answer"] or UNKNOWN.fullmatch(r["answer"])
            right = (not refs[r["id"]]["answerable"] and bool(r["answer"])) if known else final.get((r["id"], r["answer"]))
            if right is not None: out.append({"id": r["id"], "reader": name, "condition": r["condition"], "right": bool(right), "tokens": r["tokens"], "billed": r["billed"], "unknown": bool(known)})
    write(HERE / "grades.jsonl", out); print(len(out), "grades")
    if extra: (HERE / f"runs/kappa.json").write_text(json.dumps(extra) + "\n")


if __name__ == "__main__": main(sys.argv[1])
