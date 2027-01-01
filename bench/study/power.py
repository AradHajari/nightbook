"""Power of the study, estimated on the development data (recall-eval's coding sets). See POWER.md.

usage: power.py measure SET   retrieve for one set, write runs/power-SET.jsonl (sets run side by side)
       power.py simulate      read those files, write runs/power.json
       power.py final N..     the same for N projects with 19 answerable questions each, the mean of the study; writes runs/power-final.json

A stand-in for a correct answer: an excerpt of a message known to hold the answer is inside the 1,000 packed tokens.
Search is the program's without vectors: words (SQLite FTS5), then the second model reads the best 24 passages.
"""
import collections, json, os, re, sqlite3, sys
from pathlib import Path
import numpy as np

LAB = Path(os.environ.get("VIXI_MEMORY_LAB", Path.home() / "dev/vixi-memory-lab"))
RUNS = Path(__file__).parent / "runs"
SETS = {"funes-memory": "funes-memory/questions", "swe-chat-zh": "swe-chat/questions-zh",
        "swe-chat-pt": "swe-chat/questions-pt", "thomasmustier": "thomasmustier-pi-sessions/questions"}
SEED, BUDGET, READ, RELEVANT, PER_SESSION = 20261227, 1000, 24, -2.0, 3
CJK = "\u3040-\u30ff\u3400-\u4dbf\u4e00-\u9fff\uf900-\ufaff"
WORD = re.compile(f"[{CJK}]+|[^\\W_{CJK}]+")


def words(text):
    out = []
    for run in WORD.findall(text.lower()):
        pairs = re.match(f"[{CJK}]", run)
        out += [run[i:i + 2] for i in range(max(1, len(run) - 1))] if pairs else [run]
    return out


def tokens(text):
    """The program's estimate of what a text costs a reader (src/text.rs)."""
    count = 0.0
    for part in re.findall(f"[{CJK}]|[^\\W{CJK}]+|\\n|[^\\w\\s]|_", text):
        if part == "\n": count += .5
        elif re.fullmatch(f"[{CJK}]", part): count += .9
        elif part[0].isalnum(): count += 1 if len(part) <= 7 else len(part) / 5
        else: count += .8
    return int(np.ceil(count))


def passages(text, size=700):
    out, now = [], ""
    for line in text.splitlines(keepends=True):
        for piece in [line[i:i + size] for i in range(0, len(line), size)]:
            if now and len(now) + len(piece) > size: out.append(now); now = ""
            now += piece
    return [p for p in out + [now] if p.strip()]


def best(parts, terms):
    return max(parts, key=lambda p: len(terms & set(words(p))))


def excerpt(passage, terms, size=500):
    parts = [s for s in re.split(r"(?<=[.!?])\s+|(?<=[。！？])|\n", passage) if s.strip()]
    first = last = parts.index(best(parts, terms))
    length = len(parts[first])
    while True:
        if last + 1 < len(parts) and length + len(parts[last + 1]) <= size: last += 1; length += len(parts[last])
        elif first and length + len(parts[first - 1]) <= size: first -= 1; length += len(parts[first])
        else: return " ".join(parts[first:last + 1])[:2 * size]


def measure(name):
    questions = [json.loads(l) for l in open(LAB / "data/recall-eval" / (SETS[name] + ".jsonl"))]
    items = []  # session, message, is it tool text, is it conversation, text
    for line in open(LAB / "lab/sets" / (name + ".jsonl")):
        m = json.loads(line); talk = m["r"] in ("user", "assistant")
        for text, tool, said in ((m["say"], m["r"] == "tool", talk), (m["think"], False, False), (m["calls"], True, False)):
            if text.strip(): items.append((m["s"], m["m"], tool, said, text))
    found = {}
    for index in ("conversation", "full"):
        rows = [i for i, item in enumerate(items) if index == "full" or item[3]]
        db = sqlite3.connect(":memory:")
        db.execute("create virtual table f using fts5(t, content='', tokenize='porter unicode61')")
        db.executemany("insert into f(rowid, t) values (?, ?)", ((i, " ".join(words(items[i][4]))) for i in rows))
        for q in questions:
            match = " OR ".join(f'"{w}"' for w in dict.fromkeys(words(q["question"])))
            hits, seen = [], set()
            for (i,) in db.execute("select rowid from f where f match ? order by bm25(f), rowid limit 100", (match,)):
                if items[i][4] not in seen: seen.add(items[i][4]); hits.append(i)
            found[index, q["id"]] = hits[:READ]
    pairs, terms = [], {q["id"]: set(words(q["question"])) for q in questions}
    for q in questions:
        for i in sorted({i for index in ("conversation", "full") for i in found[index, q["id"]]}):
            pairs.append((q["id"], i, best(passages(items[i][4]), terms[q["id"]])))
    from sentence_transformers import CrossEncoder
    model = CrossEncoder("hindsight-ai/hs-rerank-1", revision="6bc7caf42bfcd5873ed76309cd0785cb1f550f51", max_length=512)
    ask = {q["id"]: q["question"] for q in questions}
    import torch
    scores = model.predict([(ask[q], p) for q, _, p in pairs], batch_size=64, activation_fn=torch.nn.Identity(), show_progress_bar=False)
    read = {(q, i): (float(s), p) for (q, i, p), s in zip(pairs, scores)}
    project = projects(name)
    with open(RUNS / f"power-{name}.jsonl", "w") as out:
        for q in questions:
            gold = {(g["session_id"], g["message"]) for g in q["gold"]}
            row = {"id": f"{name}/{q['id']}", "project": project[q["gold"][0]["session_id"]]}
            for condition in ("conversation", "full", "balanced"):
                hits = found["conversation" if condition == "conversation" else "full", q["id"]]
                ranked = sorted((h for h in hits if read[q["id"], h][0] > RELEVANT), key=lambda h: -read[q["id"], h][0])
                left, tool_left, sessions, heads, ok = BUDGET - 20, BUDGET // 2, collections.Counter(), set(), False
                for h in ranked:
                    sid, at, tool, _, _ = items[h]
                    sessions[sid] += 1
                    if sessions[sid] > PER_SESSION: continue
                    cost = tokens(excerpt(read[q["id"], h][1], terms[q["id"]])) + 10 + (0 if sid in heads else 25)
                    if cost > left or condition == "balanced" and tool and cost > tool_left: continue
                    left -= cost; heads.add(sid); ok |= (sid, at) in gold
                    if tool: tool_left -= cost
                row[condition] = int(ok)
            out.write(json.dumps(row) + "\n")


def projects(name):
    """Which project each session belongs to."""
    import pyarrow.parquet as pq
    if name == "funes-memory": return collections.defaultdict(lambda: "huggingface/funes")
    lists = {"thomasmustier": "thomasmustier-pi-sessions/sessions", "swe-chat-zh": "swe-chat/sessions-zh", "swe-chat-pt": "swe-chat/sessions-pt"}
    rows = [json.loads(l) for l in open(LAB / "data/recall-eval" / (lists[name] + ".jsonl"))]
    out = {r["session_id"]: r["repo"] for r in rows}
    if name != "thomasmustier":
        t = pq.read_table(LAB / "data/recall-eval/swe-chat/traces.parquet", columns=["session_id", "metadata"]).to_pylist()
        out |= {r["session_id"]: json.loads(r["metadata"])["repo_id"] for r in t if r["session_id"] in out}
    return out


def simulate(projects=(20, 30, 40, 50, 60), each=(12, 16, 20), file="power"):
    """Chance that both comparisons pass when the indexes are equal, with projects as clusters."""
    rows = [json.loads(l) for s in SETS for l in open(RUNS / f"power-{s}.jsonl")]
    pair = np.array([[r["conversation"] - r["full"], r["conversation"] - r["balanced"]] for r in rows])
    project = np.array([r["project"] for r in rows])
    out = {"questions": len(rows), "projects": len(set(project)), "comparisons": {}}
    for k, name in enumerate(("full", "balanced")):
        x = pair[:, k]
        out["comparisons"][name] = {"conversation right, other wrong": int((x > 0).sum()), "other right, conversation wrong": int((x < 0).sum()),
                                    "discordance": round(float((x != 0).mean()), 4), "difference": round(float(x.mean()), 4)}
    # How far projects differ from each other: the between-project variance of d (one-way analysis of variance).
    groups = [pair[project == p, 0] for p in sorted(set(project))]
    n, k = len(rows), len(groups)
    within = sum(((g - g.mean()) ** 2).sum() for g in groups) / (n - k)
    between = sum(len(g) * (g.mean() - pair[:, 0].mean()) ** 2 for g in groups) / (k - 1)
    size = (n - sum(len(g) ** 2 for g in groups) / n) / (k - 1)
    spread = max(0.0, (between - within) / size)
    out["between-project sd of d"] = round(spread ** .5, 4)
    # Every project's questions are drawn from the development outcomes, both comparisons together. A discordant one
    # favours the conversation with a chance that averages one half and varies between projects by the spread above.
    rng = np.random.default_rng(SEED)
    rate = float((pair[:, 0] != 0).mean())
    tilt = max(spread ** .5 / rate / 2, 1e-6)  # sd of that chance: d of a project is rate * (2 * chance - 1)
    beta = max((1 / (4 * tilt ** 2) - 1) / 2, .05)
    out["power"] = {}
    for scale in (1.0, .75, .5):  # the discordance as measured, and lower, to show what the answer hangs on
        for projects_ in projects:
            for answerable in each:
                out["power"][f"{projects_} projects, {answerable} answerable each, discordance {rate * scale:.3f}"] = \
                    round(power(rng, pair, projects_, answerable, beta, scale), 3)
    (RUNS / f"{file}.json").write_text(json.dumps(out, indent=1) + "\n")
    print(json.dumps(out, indent=1))


def power(rng, pair, projects_, each, beta, scale, runs=1500, boots=1000, margin=-.03):
    passed = 0
    for _ in range(runs):
        pick = rng.integers(len(pair), size=(projects_, each))
        keep = rng.random((projects_, each)) < scale
        chance = rng.beta(beta, beta, size=(projects_, 1))
        # Both comparisons share the question, so they turn together.
        turn = np.where(rng.random((projects_, each)) < chance, 1, -1) * np.where(pair[pick].sum(-1) < 0, -1, 1)
        d = (pair[pick] * (turn * keep)[..., None]).mean(1)
        again = rng.integers(projects_, size=(boots, projects_))
        low = np.percentile(d[again].mean(1), 2.5, axis=0)
        passed += bool((low > margin).all())
    return passed / runs


if __name__ == "__main__":
    RUNS.mkdir(exist_ok=True)
    measure(sys.argv[2]) if sys.argv[1] == "measure" else simulate([int(n) for n in sys.argv[2:]], (19,), "power-final") if sys.argv[1] == "final" else simulate()
