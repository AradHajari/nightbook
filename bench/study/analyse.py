"""The analysis of PREREGISTRATION.md, at 1,000 tokens: runs/results.json and a readable summary.

usage: analyse.py          after the cut-off: everything
       analyse.py count    before it: how much is complete, and nothing about the conditions
       analyse.py ready    at 22:00 UTC: which projects are complete, into runs/ready-2200.json; nothing about the conditions

The result is given twice: for the projects complete at 22:00 UTC, and for all complete at 24:00 UTC (see "Changes").
"""
import collections, json, sys, time
import numpy as np
from ask import HERE, rows

SEED, BOOTS, MARGIN = 20261227, 10_000, -3.0
CONDITIONS = ["conversation", "full", "balanced", "failures", "headers", "none"]


def complete(reader="qwen"):
    """Projects whose every kept question has a grade in every condition."""
    need = collections.defaultdict(set)
    for r in rows(HERE / "references.jsonl"): need[r["id"][:3]] |= {(r["id"], c) for c in CONDITIONS}
    have = {(g["id"], g["condition"]) for g in rows(HERE / "grades.jsonl") if g["reader"] == reader}
    return sorted(p for p, wanted in need.items() if wanted <= have)


def table(ids, reader):
    """right[question, condition] as an array, with the project of each question."""
    at = {id: n for n, id in enumerate(ids)}
    right = np.full((len(ids), len(CONDITIONS)), np.nan)
    for g in rows(HERE / "grades.jsonl"):
        if g["reader"] == reader and g["id"] in at: right[at[g["id"]], CONDITIONS.index(g["condition"])] = g["right"]
    return right, np.array([id[:3] for id in ids])


def resample(projects):
    """How often each question counts in each of the 10,000 samples of whole projects."""
    names = sorted(set(projects)); rng = np.random.default_rng(SEED)
    times = np.stack([np.bincount(rng.integers(len(names), size=len(names)), minlength=len(names)) for _ in range(BOOTS)])
    return times[:, [names.index(p) for p in projects]]


def summary(ids, reader):
    right, projects = table(ids, reader)
    if not len(ids) or np.isnan(right).any(): return None
    times = resample(projects); share = times @ right / times.sum(1, keepdims=True) * 100
    interval = lambda x: [round(float(v), 2) for v in np.percentile(x, [2.5, 97.5])]
    out = {"questions": len(ids), "projects": len(set(projects)), "accuracy": {c: {"percent": round(float(right[:, k].mean() * 100), 2), "interval": interval(share[:, k])} for k, c in enumerate(CONDITIONS)}, "conversation minus": {}}
    for k, c in enumerate(CONDITIONS[1:], 1):
        d = right[:, 0] - right[:, k]
        out["conversation minus"][c] = {"points": round(float(d.mean() * 100), 2), "interval": interval(share[:, 0] - share[:, k]), "only conversation right": int((d > 0).sum()), "only the other right": int((d < 0).sum())}
    return out


def result(done, second):
    """Everything about these projects; `second` are those that the second reader has completed too."""
    refs = [r for r in rows(HERE / "references.jsonl") if r["id"][:3] in done]
    ids = [r["id"] for r in refs if r["answerable"]]; label = {r["id"]: r["label"] for r in refs}
    size = sizes(done)
    out = {"projects": done, "readers": {}, "size": size, "size ratio": round(size["conversation"] / size["full"], 4)}
    for reader in ("qwen", "inkling"):
        both = [p for p in done if reader == "qwen" or p in second]; mine = [i for i in ids if i[:3] in both]
        out["readers"][reader] = {"answerable": summary(mine, reader), "not answerable": summary([r["id"] for r in refs if not r["answerable"] and r["id"][:3] in both], reader),
                                  "by label": {l: summary([i for i in mine if label[i] == l], reader) for l in sorted({label[i] for i in mine})},
                                  "stress set": summary([r["id"] for r in rows(HERE / "stress-references.jsonl") if r["id"][:3] in both], reader)}
    billed = collections.defaultdict(list)
    for g in rows(HERE / "grades.jsonl"):
        if g["reader"] == "qwen" and g["id"][:3] in done and g["id"][3] == "q": billed[g["condition"]].append((g["tokens"], g["billed"]))
    out["mean tokens"] = {c: {"counted by the program": round(float(np.mean([t for t, _ in v])), 1), "read by the reader, with the prompt": round(float(np.mean([b for _, b in v])), 1)} for c, v in billed.items()}
    d = out["readers"]["qwen"]["answerable"]["conversation minus"]; low = [d[c]["interval"][0] for c in ("full", "balanced")]; high = [d[c]["interval"][1] for c in ("full", "balanced")]
    out["accuracy verdict"] = "supported" if min(low) > MARGIN else "refuted" if min(high) < MARGIN else "inconclusive"
    return out


def sizes(projects):
    """Bytes of each index: the database, the text in it, and what it takes encrypted on a shared route."""
    size = collections.Counter()
    for r in rows(HERE / "runs/sealed.jsonl"):
        if r["project"] in projects: size.update({index + " sealed": n for index, n in r["sealed"].items()})
    for r in rows(HERE / "runs/sizes.jsonl"):
        if r["project"] not in projects: continue
        for index, s in r["sizes"].items(): size[index] += s["database"]; size[index + " text"] += s["text"]
    return dict(size)


def main():
    done, second = complete(), complete("inkling")
    print(len(done), "projects complete with the first reader,", len(second), "with the second")
    if sys.argv[1:] == ["count"]: return
    at = HERE / "runs/ready-2200.json"
    if sys.argv[1:] == ["ready"]:
        at.write_text(json.dumps({"written": time.strftime("%Y-%m-%d %H:%M:%S UTC", time.gmtime()), "first reader": done, "second reader": second}, indent=1) + "\n"); return
    early = json.loads(at.read_text())
    out = {"24:00 UTC": result(done, second), "22:00 UTC": result(early["first reader"], early["second reader"])}
    every = sorted(r["project"] for r in rows(HERE / "runs/sizes.jsonl")); size = sizes(every)
    out["size of all indexed"] = {"projects": every, "size": size, "size ratio": round(size["conversation"] / size["full"], 4)}
    small = out["size of all indexed"]["size ratio"] <= .10
    for when in ("24:00 UTC", "22:00 UTC"):
        said = out[when]["accuracy verdict"]; out[when]["verdict"] = "refuted" if not small or said == "refuted" else said
    (HERE / "runs/results.json").write_text(json.dumps(out, indent=1) + "\n"); print(json.dumps(out, indent=1))


if __name__ == "__main__": main()
