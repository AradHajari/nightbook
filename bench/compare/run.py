#!/usr/bin/env python3
"""The comparison. `run.py TOOL` does everything for one tool: install, take in each set, ask, and write results/.

    run.py TOOL [SET…]            install, ingest, ask, absent
    run.py STEP TOOL [SET…]       one step: install, ingest, ask, absent, score, time, rest, fresh
    run.py report [write]         the tables, from results/ (write: into README.md and TABLES.md, with the charts)

Text of the sessions never goes to results/: what a tool returned is kept in $COMPARE_ROOT/raw.
"""
import hashlib
import json
import os
import pickle
import re
import shutil
import statistics
import subprocess
import sys
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
import transcripts  # noqa: E402
from harness import DATA, ROOT, TOOLS, Evidence, first_tokens, size, tokens  # noqa: E402

SETS = list(transcripts.SETS)
BUDGETS = [500, 1000, 2000, 4000]
OTHER = {"funes-memory": "sharegpt-en", "sharegpt-en": "funes-memory", "swe-chat-pt": "sharegpt-en"}
OPEN = 4000  # search, then open hits, until this many tokens are read


def adapters():
    from adapters import agentmemory, aimemory, funes, longhand, mempalace, ripgrep, vixi_memory
    from adapters import Tool
    found = {}
    for module in (vixi_memory, funes, mempalace, agentmemory, aimemory, longhand, ripgrep):
        for thing in vars(module).values():
            if isinstance(thing, type) and issubclass(thing, Tool) and thing.__module__ == module.__name__:
                found[thing.id] = thing
    return found


def evidence(name, piece=80):
    """The test for a set, kept between runs because it takes half a minute to make."""
    kept = ROOT / "work" / f"evidence-{name}-{piece}.pickle"
    if kept.exists():
        return pickle.loads(kept.read_bytes())
    messages = {(session, number): transcripts.text_of(message.get("content"))
                for session, found, _, _ in transcripts.sessions(DATA, name) for number, message in enumerate(found)}
    made = Evidence(messages, transcripts.questions(DATA, name), piece)
    kept.parent.mkdir(exist_ok=True)
    kept.write_bytes(pickle.dumps(made))
    return made


def save(tool, name, what, value):
    path = HERE / "results" / f"{tool.id}.{name}.{what}.json"
    path.write_text(laid_out(value).replace(str(Path.home()), "~") + "\n")


def laid_out(value):
    """JSON with one line for each question or repeat."""
    def one(part):
        if isinstance(part, list) and part and isinstance(part[0], dict):
            return "[\n  " + ",\n  ".join(json.dumps(row, ensure_ascii=False) for row in part) + "\n ]"
        return json.dumps(part, ensure_ascii=False)
    return "{\n " + ",\n ".join(f"{json.dumps(key)}: {one(part)}" for key, part in value.items()) + "\n}"


def clean(said):
    """Without colours, spinners and boxes."""
    said = re.sub(r"\x1b\[[0-9;?]*[a-zA-Z]|[│╭╮╰╯─◇├═]", "", said)
    return " ".join(re.sub(r"[◒◐◓◑━•]\s*(scanning files\.*)?", "", said).split())


def install(kind):
    for command in kind.install:
        subprocess.run(command, shell=True, check=True,
                       env={**os.environ, "TOOLS": str(TOOLS), "ROOT": str(ROOT), "REPO": str(HERE.parent.parent)})


def ingest(kind, name):
    if kind.store_of and kind.store_of != "rg":
        return
    tool = kind(name)
    tool.place.stop()
    shutil.rmtree(tool.place.home, ignore_errors=True)
    tool.place.make()
    written = transcripts.write(DATA, name, tool.place.home, tool.place.project)
    before, start = size(tool.place.home), time.time()
    kept = ROOT / "models" / tool.id  # models from an earlier import, laid out as in the home folder: no second download
    if kept.exists():
        shutil.copytree(kept, tool.place.home, dirs_exist_ok=True)
    try:
        said = clean(tool.ingest())
    finally:
        tool.stop()
    save(tool, name, "ingest", {"tool": tool.id, "version": tool.version, "set": name, "given": written, "said": said,
                                "seconds": round(time.time() - start, 1), "disk_mb": round(size(tool.place.home) - before, 1)})
    print(tool.id, name, "ingested in", round(time.time() - start), "s:", said[-300:], flush=True)


def ask_all(tool, questions, raw):
    """Asks every question once, and opens the hits until OPEN tokens have been read."""
    raw.parent.mkdir(parents=True, exist_ok=True)
    with open(raw, "w") as out:
        for question in questions:
            start = time.perf_counter()
            text = tool.ask(question["question"])
            took = time.perf_counter() - start
            opened, read, seen = [], tokens(text), set()
            for call in tool.more(text):
                key = json.dumps(call, sort_keys=True)
                if read >= OPEN or key in seen:
                    continue
                seen.add(key)
                try:
                    opened.append(tool.mcp.call(*call))
                except RuntimeError as error:  # what the agent would read too
                    opened.append(str(error))
                read += tokens(opened[-1])
            line = {"id": question["id"], "text": text, "opened": opened, "seconds": took, "empty": tool.is_empty(text)}
            out.write(json.dumps(line, ensure_ascii=False) + "\n")
            yield question, line


def ask(kind, name):
    tool = kind(name)
    try:
        tool.start()
        standing = tool.mcp.standing_tokens() if tool.mcp else {"tools": 0, "definitions": 0, "instructions": 0}
        tool.ask("What was decided?")  # warm
        raw = ROOT / "raw" / f"{tool.id}.{name}.jsonl"
        for _ in ask_all(tool, transcripts.questions(DATA, name), raw):
            pass
        (raw.parent / f"{tool.id}.{name}.standing.json").write_text(json.dumps(standing))
    finally:
        tool.stop()
    score(kind, name)


def whole_hits(tool, text, budget):
    """The answer, cut after the last hit that fits in the budget."""
    fitting = [end for end in [*tool.ends(text), len(text)] if tokens(text[:end]) <= budget]
    return text[:max(fitting, default=0)]


def score(kind, name):
    """Applies the test for evidence to what was kept of the answers."""
    raw, rows, tool = ROOT / "raw" / f"{kind.id}.{name}.jsonl", [], kind(name)
    test, wide = evidence(name), evidence(name, 200)
    questions = {question["id"]: question for question in transcripts.questions(DATA, name)}
    for line in map(json.loads, open(raw)):
        key, text = line["id"], line["text"]
        whole = "\n".join([text, *line["opened"]])
        rows.append({
            "id": key, "kind": questions[key]["kind"],
            "session": hashlib.sha1(questions[key]["gold"][0]["session_id"].encode()).hexdigest()[:8],
            "usable": test.usable(key), "empty": line["empty"], "doubtful": tool.is_doubtful(text),
            "tokens": tokens(text),
            "found": test.found(key, text), "found_200": wide.found(key, text),
            "open_200": wide.found(key, first_tokens(whole, OPEN)),
            "within": {str(n): test.found(key, first_tokens(text, n)) for n in BUDGETS},
            "hits": len(tool.ends(text)), "first_hit": tokens(text[:min(tool.ends(text), default=len(text))]),
            "whole": {str(n): test.found(key, whole_hits(tool, text, n)) for n in BUDGETS},
            "session_named": any(str(transcripts.native(gold["session_id"])) in text for gold in questions[key]["gold"]),
            "opened": len(line["opened"]), "open_tokens": tokens(whole),
            "open_within": {str(n): test.found(key, first_tokens(whole, n)) for n in BUDGETS}})
    if len(rows) != len(questions):
        raise SystemExit(f"{raw.name} holds {len(rows)} of {len(questions)} answers")
    standing = json.loads((raw.parent / f"{kind.id}.{name}.standing.json").read_text())
    save(kind, name, "ask", {"tool": kind.id, "version": kind.version, "set": name, "standing": standing, "questions": rows})
    good = [row for row in rows if row["usable"]]
    print(kind.id, name, f"found {sum(r['found'] for r in good)}/{len(good)}, opened "
          f"{sum(r['open_within'][str(OPEN)] for r in good)}, tokens {statistics.median(r['tokens'] for r in rows)}, "
          f"empty {sum(r['empty'] for r in rows)}", flush=True)


def absent(kind, name):
    """100 questions about sessions the store does not hold: evenly spread over the other set."""
    tool, others = kind(name), transcripts.questions(DATA, OTHER[name])
    others = [others[at * len(others) // 100] for at in range(100)]
    rows = []
    try:
        tool.start()
        tool.ask("What was decided?")
        for question in others:
            text = tool.ask(question["question"])
            rows.append({"id": question["id"], "empty": tool.is_empty(text),
                         "doubtful": tool.is_doubtful(text), "tokens": tokens(text)})
    finally:
        tool.stop()
    save(tool, name, "absent", {"tool": tool.id, "version": tool.version, "set": name, "asked_from": OTHER[name],
                                "questions": rows})
    print(tool.id, name, f"absent: empty {sum(r['empty'] for r in rows)}/100, tokens "
          f"{statistics.median(r['tokens'] for r in rows)}", flush=True)


def main():
    given = sys.argv[1:]
    tools = adapters()
    steps = {"install": install, "ingest": ingest, "ask": ask, "absent": absent, "score": score}
    if given[:1] == ["report"]:
        import report
        return report.write() if given[1:] == ["write"] else report.main()
    if given[:1] in (["time"], ["rest"], ["fresh"]):
        import machine
        return getattr(machine, given[0])(tools[given[1]], given[2:] or SETS)
    chosen = [given.pop(0)] if given and given[0] in steps else ["install", "ingest", "ask", "absent"]
    if not given or given[0] not in tools:
        sys.exit(__doc__ + "\nTools: " + ", ".join(tools))
    kind, names = tools[given[0]], given[1:] or SETS
    for step in chosen:
        if step == "install":
            install(kind)
        else:
            for name in names:
                steps[step](kind, name)


if __name__ == "__main__":
    main()
