"""What each condition may index, made from the logs: $STUDY/parts/<project>.jsonl, one line a piece of text.

A piece is {"s": session, "m": message, "kind", "said": milliseconds, "text"}. Besides the kinds of the log there are two:
failure: the lines of a tool's output that report an error, up to 2,000 bytes an output.
header: a turn's tool use in 120 bytes: exit status if it was not zero, files changed, last command. A turn is a person's
message with everything up to the next one.
"""
import datetime, json, re, sys
from concurrent.futures import ProcessPoolExecutor
from ask import HERE, STUDY, rows
from questions import EDITS, PATCH, PATH

ERROR = re.compile(r"\b(?:\w*(?:error|exception|panic(?:ked)?|traceback)|fail(?:ed|ure|s)?|fatal|denied|cannot|not found|no such file|undefined|unresolved|segfault|abort(?:ed)?)\b", re.I)
STATUS = re.compile(r"(?:exit(?:ed)?(?: with)?(?: code| status)?|exit_code\"?)[: ]+(\d+)", re.I)
COMMAND = re.compile(r"^(?:cmd|command|script|input): (.+)", re.M)


def failures(text):
    out, size = [], 0
    for line in text.splitlines():
        line = line.strip()[:400]
        if not line or not ERROR.search(line) and not ((m := STATUS.search(line)) and m[1] != "0"): continue
        size += len(line.encode()) + 1
        if size > 2000: break
        out.append(line)
    return "\n".join(out)


def cut(text, most): return text.encode()[:most].decode(errors="ignore").strip()


def header(files, command, status):
    parts = [f"exit {status}"] if status not in (None, "0") else []
    if files: parts.append("files: " + ", ".join(dict.fromkeys(files)))
    if command: parts.append("ran: " + " ".join(command.split()))
    if len(parts) > 1 and len(" | ".join(parts).encode()) > 120: parts = [cut(p, 55) for p in parts]
    return cut(" | ".join(parts), 120)


def write(project):
    start = {s["id"]: s["start"] for s in rows(HERE / "sessions.jsonl")}
    count = {}
    with open(STUDY / "parts" / f"{project}.jsonl", "w") as f:
        for path in sorted((STUDY / "logs/records" / project).glob("*.jsonl")):
            begun = moment(start[path.stem]) or 1
            files, command, status, said, last = [], None, None, begun, 0
            def put(m, kind, text):
                if text.strip(): f.write(json.dumps({"s": path.stem, "m": m, "kind": kind, "said": said, "text": text}, ensure_ascii=False) + "\n"); count[kind] = count.get(kind, 0) + len(text.encode())
            for r in rows(path):
                m = int(r["place"].split(":")[1])
                if r["kind"] == "person":
                    put(last, "header", header(files, command, status)); files, command, status = [], None, None
                said, last = moment(r["time"]) or said, m
                put(m, r["kind"], r["text"])
                if r["kind"] == "output":
                    put(m, "failure", failures(r["text"]))
                    if found := STATUS.search(r["text"][:3000]): status = found[1]
                if r["kind"] == "call":
                    found = PATCH.findall(r["text"]) + (PATH.findall(r["text"])[:1] if (r.get("name") or "").lower() in EDITS else [])
                    files += [re.split(r"[/\\]+", x.strip())[-1] for x in found]
                    if not found and (ran := COMMAND.search(r["text"])): command = ran[1]
            put(last, "header", header(files, command, status))
    return project, count


def moment(text):
    try: return int(datetime.datetime.fromisoformat(text[:19]).replace(tzinfo=datetime.timezone.utc).timestamp() * 1000)
    except (ValueError, TypeError): return None


if __name__ == "__main__":
    (STUDY / "parts").mkdir(exist_ok=True)
    with ProcessPoolExecutor(4) as pool:
        for project, count in pool.map(write, sys.argv[1:] or [p["id"] for p in rows(HERE / "projects.jsonl")]): print(project, json.dumps(count), flush=True)
