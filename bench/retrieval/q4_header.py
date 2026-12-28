"""Question 4: does a line with the files, commands and failures of a turn help the index?"""
import os, re, sys
from concurrent.futures import ProcessPoolExecutor
from store import *

FAILED = re.compile(r'exit(?:ed)?[ _]*(?:with )?(?:code|status)"?[ :]*([1-9]\d*)', re.I)
QUOTED = re.compile(r"<<-?\s*['\"]?(\w+).*?^\s*\1|'[^']*'|\"(?:[^\"\\]|\\.)*\"", re.S | re.M)
SKIP = {"cd", "echo", "cat", "ls", "sudo", "export", "true", "set", "sleep", "head", "tail", "grep", "sed", "for", "do", "done",
        "if", "then", "else", "fi", "while", "wc", "sort", "printf", "xargs", "tr", "awk", "read", "EOF"}

def arguments(calls):
    for line in calls.split("\n"):
        try: a = json.loads(line)
        except ValueError: continue
        if isinstance(a, dict): yield a

def programs(command):
    """'cargo test', 'git commit': what a shell command runs, without its strings and options."""
    for part in re.split(r"&&|\|\||[;|\n]", QUOTED.sub(" ", command)):
        w = [x for x in part.split() if "=" not in x]
        if w and re.fullmatch(r"[\w./-]*[A-Za-z][\w.-]*", w[0]) and os.path.basename(w[0]) not in SKIP:
            sub = w[1] if len(w) > 1 and re.fullmatch(r"[a-z][a-z:-]+", w[1]) else ""
            yield (os.path.basename(w[0]) + " " + sub).strip()

def header(calls, results):
    """At most 120 bytes: the last exit code that was not zero, names of files touched, names of programs run."""
    files, names = {}, {}
    for a in (a for c in calls for a in arguments(c)):
        path = next((a[k] for k in ("file_path", "path", "filePath") if isinstance(a.get(k), str)), "")
        if path: files[os.path.basename(path.rstrip("/"))] = 1
        command = a.get("command") or a.get("cmd") or ""
        if isinstance(command, list): command = " ".join(map(str, command))
        if isinstance(command, str): names.update(dict.fromkeys(programs(command)))
    codes = [x for r in results for x in FAILED.findall(r[:300] + "\n" + r[-300:])]
    text = " ".join((["exit " + codes[-1]] if codes else []) + list(files) + list(names))
    return text.encode()[:120].decode(errors="ignore")

def with_headers(name, where):
    """prose(name) with a head line. where: 'turn', on the last thing the agent said in a turn;
    'message', on each thing it said, for the calls since the one before."""
    out = {(m["s"], m["m"]): dict(m) for m in prose(name)}
    calls, results, last, now = [], [], None, None
    def close():
        if last and (calls or results): out[last]["head"] = header(calls, results)
    for m in messages(name):
        key = (m["s"], m["m"])
        if m["s"] != now or m["r"] == "user" and m["say"].strip():
            if where == "turn": close()
            calls, results, last, now = [], [], None, m["s"]
        if m["r"] == "assistant" and key in out:
            last = key
            if where == "message": close(); calls, results = [], []
        if m["calls"]: calls.append(m["calls"])
        if m["r"] == "tool": results.append(m["say"])
    if where == "turn": close()
    return list(out.values())

VARIANTS = {"no header": None, "header per turn": "turn", "header per message": "message"}

def run(name):
    qs = questions(name); Q = embed(MODEL, [q["question"] for q in qs], "q"); out = {}
    share = {}
    for label, where in VARIANTS.items():
        msgs = with_headers(name, where) if where else prose(name)
        st = Store(msgs, SIZE, embed(MODEL, [t for *_, t in cut(msgs, SIZE, CONTEXT)], "d"))
        share[label] = round(sum(bool(m.get("head")) for m in msgs) / len(msgs), 2)
        for use in (("whole",), USE):
            out[f"{label}, {'+'.join(use)}"] = [measure(st, st.rank(q["question"], v, use), gold(q)) for q, v in zip(qs, Q)]
    return name, out, share

if __name__ == "__main__":
    if sys.argv[1:] == ["show"]:
        for name in ("funes-memory", "swe-chat-zh"):
            print(*[m["head"] for m in with_headers(name, "turn") if m.get("head")][100:112], sep="\n")
        sys.exit()
    for name in SETS:  # one at a time on the GPU
        for where in ("turn", "message"): embed(MODEL, [t for *_, t in cut(with_headers(name, where), SIZE, CONTEXT)], "d")
    with ProcessPoolExecutor(6) as ex: rows = list(ex.map(run, SETS))
    for name, _, share in rows: print(name, "share of messages with a header", share)
    res = {n: o for n, o, _ in rows}
    report(res, "no header, whole")
    report(res, "no header, " + "+".join(USE))
