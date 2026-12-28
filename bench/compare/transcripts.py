"""Write a question set's sessions as Claude Code transcripts, the one format every tool here reads.

The public sets hold converted messages, not the agents' own files, so each message is written back the way Claude Code
writes it: one line per content block, tool output on a user line, text the harness injected marked `isMeta`. Nothing is
left out. All sessions of a set get one project folder, so that a tool that searches one project is neither helped nor
hurt. Real times are kept as each session's first and last time, with the messages spread evenly between.
"""
import datetime as dt
import json
import re
import uuid
from pathlib import Path

import pyarrow.parquet as pq

SETS = {
    "funes-memory": ("funes-memory/traces.parquet", "funes-memory/sessions.jsonl", "funes-memory/questions.jsonl"),
    "sharegpt-en": ("sharegpt/traces-en.parquet", "sharegpt/sessions-en.jsonl", "sharegpt/questions-en.jsonl"),
    "swe-chat-pt": ("swe-chat/traces.parquet", "swe-chat/sessions-pt.jsonl", "swe-chat/questions-pt.jsonl"),
}
TIME = re.compile(r'"(?:ts|timestamp)":"(\d{4}-\d\d-\d\dT[^"]+)"')


def lines(path):
    return [json.loads(line) for line in open(path, encoding="utf-8")]


def questions(data, name):
    return lines(Path(data) / SETS[name][2])


def sessions(data, name):
    """The set's sessions as (id, messages, first time, last time), in the order of the file."""
    traces, listed, _ = SETS[name]
    wanted = {line["session_id"] for line in lines(Path(data) / listed)}
    table = pq.read_table(Path(data) / traces, columns=["session_id", "messages", "trace"])
    number = 0
    for batch in table.to_batches(64):
        for row in batch.to_pylist():
            if row["session_id"] not in wanted:
                continue
            number += 1
            messages = [json.loads(message) for message in row["messages"]]
            times = sorted(dt.datetime.fromisoformat(t.replace("Z", "+00:00")) for t in TIME.findall(row["trace"]))
            if not times:  # sharegpt has no times: four chats an hour from 1 June 2026
                start = dt.datetime(2026, 6, 1, tzinfo=dt.timezone.utc) + dt.timedelta(minutes=15 * number)
                times = [start, start + dt.timedelta(seconds=20 * len(messages))]
            yield row["session_id"], messages, times[0], times[-1]


def text_of(content):
    if isinstance(content, list):
        return "\n".join(part.get("text", "") if isinstance(part, dict) else str(part) for part in content)
    return content if isinstance(content, str) else "" if content is None else json.dumps(content, ensure_ascii=False)


def native(session):
    """Claude Code names a session by a UUID. Ids that are not one get a stable one."""
    try:
        return str(uuid.UUID(session))
    except ValueError:
        return str(uuid.uuid5(uuid.NAMESPACE_URL, "session:" + session))


def records(session, messages, first, last, folder):
    own, parent = native(session), None
    step = (last - first) / max(1, len(messages) - 1)
    for number, message in enumerate(messages):
        when = (first + step * number).astimezone(dt.timezone.utc).isoformat(timespec="milliseconds").replace("+00:00", "Z")
        text = text_of(message.get("content"))
        role, bodies = message["role"], []
        if role == "assistant":
            blocks = []
            if message.get("reasoning_content"):
                blocks.append({"type": "thinking", "thinking": message["reasoning_content"], "signature": ""})
            if text:
                blocks.append({"type": "text", "text": text})
            for call in message.get("tool_calls") or []:
                function = call.get("function") or {}
                given = function.get("arguments")
                try:
                    given = json.loads(given) if isinstance(given, str) else given
                except ValueError:
                    pass
                given = given if isinstance(given, dict) else {"input": given}
                blocks.append({"type": "tool_use", "id": call.get("id") or f"toolu_{own[:8]}_{number}",
                               "name": function.get("name") or "tool", "input": given})
            for block in blocks:
                bodies.append({"type": "assistant", "message": {
                    "id": f"msg_{own[:8]}_{number}", "type": "message", "role": "assistant", "model": "claude-opus-4-8",
                    "content": [block], "stop_reason": None, "usage": {"input_tokens": 1, "output_tokens": 1}}})
        elif role == "tool":
            block = {"type": "tool_result", "tool_use_id": message.get("tool_call_id") or f"toolu_{own[:8]}_{number}",
                     "content": text}
            bodies.append({"type": "user", "message": {"role": "user", "content": [block]}})
        else:
            body = {"type": "user", "message": {"role": "user", "content": text}}
            if role == "system":
                body["isMeta"] = True
            bodies.append(body)
        for part, body in enumerate(bodies):
            this = str(uuid.uuid5(uuid.UUID(own), f"{number}.{part}"))
            yield {"parentUuid": parent, "isSidechain": False, "userType": "external", "cwd": str(folder),
                   "sessionId": own, "version": "2.1.0", "gitBranch": "main", **body, "uuid": this, "timestamp": when}
            parent = this


def write(data, name, home, folder):
    """Writes the set under `home`/.claude/projects and returns how many sessions and lines there are."""
    place = Path(home) / ".claude/projects" / re.sub(r"[^A-Za-z0-9]", "-", str(folder))
    place.mkdir(parents=True, exist_ok=True)
    count = total = 0
    for session, messages, first, last in sessions(data, name):
        with open(place / f"{native(session)}.jsonl", "w", encoding="utf-8") as out:
            for record in records(session, messages, first, last, folder):
                out.write(json.dumps(record, ensure_ascii=False, separators=(",", ":")) + "\n")
                total += 1
        count += 1
        when = last.timestamp()
        import os
        os.utime(place / f"{native(session)}.jsonl", (when, when))
    return {"sessions": count, "lines": total}
