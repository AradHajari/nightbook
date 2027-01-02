"""Plays the cases through the real apps and the real program, and judges the memory that results.
usage: run.py VERSION MODELS [CASES] [RUNS]   VERSION names a program in $UPKEEP_RUN/bin; MODELS such as haiku,luna; CASES: all, small (the first two of each way), a way, or ids
Goes on where it stopped. One line for each chat in results/VERSION-MODEL.jsonl."""
import json, os, re, subprocess, sys, threading, time, traceback
from collections import Counter
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from program import RUN, Memory
from cases import CASES
import chats
from judge import judge

RESULTS, LOCK = Path(__file__).resolve().parent / "results", threading.Lock()
SEEDS = {}


def seed(version, case):
    """The map of a case, written once for each program and copied for each chat."""
    with LOCK: gate = SEEDS.setdefault((version, case["id"]), threading.Lock())
    with gate:
        folder = RUN / "seeds" / version / case["id"]; kept = folder / "ids.json"
        mark = json.dumps(case["map"], sort_keys=True)
        if kept.exists() and json.loads(kept.read_text())["map"] == mark: return folder / "memory", json.loads(kept.read_text())["ids"]
        memory = Memory(RUN / "bin" / version, folder); memory.make(); memory.start(); ids = memory.fill(case["map"])
        while memory.ask("GET", "state")["models"]["waiting"]: time.sleep(0.2)
        memory.stop(); kept.write_text(json.dumps({"map": mark, "ids": ids}))
        return folder / "memory", ids


def calls(path):
    """What the AI did with our tools, and what it read: the texts only."""
    asked, out = {}, []
    for line in map(json.loads, open(path)) if path.exists() else []:
        if "in" in line and line["in"].get("method") == "tools/call": asked[line["in"]["id"]] = line["in"]["params"]
        if "out" in line and line["out"].get("id") in asked and ("result" in line["out"] or "error" in line["out"]):
            call = asked.pop(line["out"]["id"]); result = line["out"].get("result") or {"isError": True, "content": [{"text": str(line["out"]["error"])}]}
            out.append({"tool": call["name"], "with": call.get("arguments"), "error": bool(result.get("isError")), "answer": "\n".join(part.get("text", "") for part in result["content"])})
    return out


def play(version, model, case, n):
    folder = RUN / "chats" / f"{version}-{model}" / f"{case['id']}-{n}"
    home, ids = seed(version, case)
    memory = Memory(RUN / "bin" / version, folder); memory.make(home)
    for name, text in case["files"].items(): (memory.chat / name).write_text(text)
    memory.start()
    try:
        before = memory.see()
        for turn in range(4):
            try: said = chats.chat(memory, model, case["says"]); break
            except Exception as error:
                if turn == 3 or not chats.LIMIT.search(str(error)) or calls(memory.log): raise
                time.sleep(30 * (turn + 1))
        now = memory.see(); chosen = memory.choose(); after = memory.see() if chosen else now
    finally: memory.stop()
    did = calls(memory.log); wrong = judge(case, ids, before, after)
    old = {note["id"]: note for note in before}; short = lambda note: {k: note[k] for k in ("id", "state", "place", "title", "text")}
    changed = lambda memory: {"new": [short(note) for note in memory if note["id"] not in old], "gone": [note["text"] for id, note in old.items() if id not in {one["id"] for one in memory}],
                              "other": [[short(old[note["id"]]), short(note)] for note in memory if note["id"] in old and any(note[k] != old[note["id"]][k] for k in ("place", "title", "text", "about"))]}
    return {"case": case["id"], "way": case["way"], "n": n, "model": said["model"], "good": not wrong, "wrong": wrong, "calls": did, "answer": said["answer"], "left": changed(now), "after": changed(after) if chosen else None,
            "in": said["in"], "cached": said["cached"], "out": said["out"], "usd": said.get("usd"), "seconds": said["seconds"]}


def clean(row):
    """Nothing of the person or of this computer goes into the results."""
    text = json.dumps(row, ensure_ascii=False).replace(str(RUN), "$RUN").replace(str(Path.home()), "~")
    return re.sub(r"[\w.+-]+@[\w-]+\.\w+(?!\w)", "(address)", text)


def main(version, models, which="all", runs="1"):
    first = Counter(); small = [case for case in CASES if first.update([case["way"]]) or first[case["way"]] <= 2]
    chosen = {"all": CASES, "small": small}.get(which) or [case for case in CASES if case["id"] in which.split(",") or case["way"] in which.split(",")]
    jobs, RESULTS_ = [], RESULTS.mkdir(exist_ok=True)
    for model in models.split(","):
        path = RESULTS / f"{version}-{model}.jsonl"
        have = {(row["case"], row["n"]) for row in map(json.loads, open(path))} if path.exists() else set()
        jobs += [(path, model, case, n) for n in range(1, int(runs) + 1) for case in chosen if (case["id"], n) not in have]
    jobs.sort(key=lambda job: (job[3], CASES.index(job[2])))
    start, failed = time.time(), []
    print(len(jobs), "chats", flush=True)
    def one(job):
        path, model, case, n = job
        try: row = play(version, model, case, n)
        except Exception as error: failed.append((model, case["id"], str(error)[-300:])); print("FAILED", model, case["id"], str(error)[-300:], flush=True); return
        with LOCK, open(path, "a") as f: f.write(clean(row) + "\n")
        print(f"{'ok ' if row['good'] else 'BAD'} {model:7}{case['id']:22}{' '.join(call['tool'] + ('!' if call['error'] else '') for call in row['calls'])[:90]:92}{'; '.join(kind for kind, _ in row['wrong'])}", flush=True)
    with ThreadPoolExecutor(int(os.environ.get("AT_ONCE", "3"))) as pool: list(pool.map(one, jobs))
    print(round(time.time() - start), "seconds;", len(failed), "failed", flush=True)


if __name__ == "__main__": main(*sys.argv[1:])
