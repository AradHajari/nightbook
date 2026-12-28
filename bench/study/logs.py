"""Reads public agent logs in their several formats into one form.

A session is {"id", "folder", "start", "messages"}, and a message is {"kind", "text", "time", "name"?}. Kinds:
person (what they typed), agent (what it answered), reasoning, call, output, program (text a program put in a
person's message: reminders, instruction files, expanded skills).
"""
import json, re

ENCODED = re.compile(r"(?:data:[\w/+.-]+;base64,)?[A-Za-z0-9+/_-]{800,}={0,2}")
# Text that programs add to a person's message, whole blocks first.
TAGS = ("system-reminder|system_reminder|local-command-caveat|local-command-stdout|local-command-stderr|command-message|command-name|"
        "recommended_plugins|environment_context|environment_details|user_instructions|INSTRUCTIONS|permissions instructions|ide_opened_file|"
        "ide_selection|task-notification|skill|cu_window_hints|browser_instruction|collaboration_mode|turn_aborted|"
        "subagent_notification|file|bash-stdout|bash-stderr|user_info|git_status|project_layout|rules|agent_skills|"
        "open_and_recently_viewed_files|additional_data|attached_files|timestamp|plugins_instructions|apps_instructions|"
        "skills_instructions|user-prompt-submit-hook|hook_context|codex_internal_context|goal_context")
BLOCK = re.compile(rf"<({TAGS})\b[^>]*>.*?</\1>", re.S)
PROGRAM = re.compile(r"\s*(# AGENTS\.md instructions|Caveat: The messages below|This session is being continued from a previous|"
                     r"\[Request interrupted by user|Base directory for this skill:|# Context from my IDE setup:(?!.*## My request)|"
                     r"\[SYSTEM NOTIFICATION|\[Image: source:|Your task is to create a detailed summary|<session_context>|"
                     r"This is the Gemini CLI\. We are setting up|Stop hook feedback:|\[SUGGESTION MODE|"
                     r"Another language model started to solve this problem|Warning: The maximum number of unified exec)", re.S)
UNWRAP = re.compile(r"</?(?:command-args|user_query|bash-input|user_message|text)>")


def plain(value):
    """The words of a content field, whatever its shape. Images are named, never kept."""
    if value is None: return ""
    if isinstance(value, str): return ENCODED.sub("[encoded data removed]", value)
    if isinstance(value, list): return "\n".join(t for t in map(plain, value) if t)
    if isinstance(value, dict):
        kind = str(value.get("type", ""))
        if "image" in kind: return "[image removed]"
        for key in ("text", "content", "output"):
            if key in value and set(value) <= {"type", key, "annotations", "id", "tool_use_id", "is_error", "cache_control", "citations", "textSignature", "logprobs", "caller"}:
                return plain(value[key])
        return ENCODED.sub("[encoded data removed]", json.dumps(value, ensure_ascii=False))
    return str(value)


def typed(text):
    """Splits a person's message into what they typed and what programs added."""
    added = []
    def keep(match): added.append(match[0]); return "\n"
    before = None
    while before != text: before, text = text, BLOCK.sub(keep, text)
    mark = "## My request for Codex:"
    if mark in text: head, text = text.split(mark, 1); added.append(head)
    text = UNWRAP.sub("", text)
    if PROGRAM.match(text): added.append(text); text = ""
    return text.strip(), "\n".join(added).strip()


class Session:
    def __init__(self, id, folder=None, start=None):
        self.id, self.folder, self.start, self.messages, self.sub = id, folder, start, [], False

    def add(self, kind, text, time=None, name=None):
        text = plain(text).strip() if not isinstance(text, str) else ENCODED.sub("[encoded data removed]", text).strip()
        if kind == "person":
            text, added = typed(text)
            if added: self.messages.append({"kind": "program", "text": added, "time": time})
        if text:
            message = {"kind": kind, "text": text, "time": time}
            if name: message["name"] = name
            self.messages.append(message)

    def call(self, name, arguments, time=None):
        if isinstance(arguments, str):
            try: arguments = json.loads(arguments)
            except ValueError: pass
        # One argument a line, so that a command or a file reads as it was written.
        body = "\n".join(f"{k}: {v if isinstance(v, str) else json.dumps(v, ensure_ascii=False)}" for k, v in arguments.items()) \
            if isinstance(arguments, dict) else plain(arguments)
        self.add("call", f"{name}\n{body}", time, name)


def dataclaw(row):
    """One session of a dataclaw export."""
    folder = re.sub(r"^(codex|opencode|gemini|cursor|openclaw|hermes|kimi|claude):", "", row.get("project") or "")
    s = Session(row["session_id"], folder, row.get("start_time"))
    for m in row["messages"]:
        m = json.loads(m) if isinstance(m, str) else m
        time = m.get("timestamp")
        if m["role"] == "user":
            s.add("person", plain(m.get("content")) + "\n" + plain(m.get("content_parts")), time); continue
        s.add("reasoning", plain(m.get("thinking")), time)
        s.add("agent", plain(m.get("content")), time)
        for tool in m.get("tool_uses") or []:
            s.call(tool.get("tool"), tool.get("input"), time)
            out = tool.get("output")
            if isinstance(out, dict):
                out = "\n".join(plain(v) if k in ("text", "output", "raw", "content", "stdout") else f"{k}: {plain(v)}" for k, v in out.items() if v not in (None, "", [], {}))
            s.add("output", plain(out), time, tool.get("tool"))
    return s


def hub(row):
    """One row of the Hub's own trace format."""
    meta = json.loads(row.get("metadata") or "{}")
    trace = row.get("trace")
    if isinstance(trace, str): trace = json.loads(trace) if trace.startswith('"') else trace
    trace = trace if isinstance(trace, str) else "\n".join(map(str, trace or []))
    cwd = meta.get("cwd") or (m := re.search(r'"cwd":\s*"((?:[^"\\]|\\.)*)"', trace)) and json.loads(f'"{m[1]}"')
    s = Session(row["session_id"], cwd, str(row.get("sent_at") or meta.get("first_message_timestamp") or ""))
    openai(s, [json.loads(m) if isinstance(m, str) else m for m in row["messages"] or []], {})
    return s


def chat(row):
    """A session as a list of messages in the form of the OpenAI interface (share-codex)."""
    meta = row.get("metadata") or {}
    remote = (meta.get("git") or {}).get("repository_url")
    folder = remote and re.sub(r"\.git$", "", re.split("[/:]", remote.rstrip("/"))[-1]) or meta.get("cwd") or (m := re.search(r"<cwd>([^<]+)</cwd>", plain([x.get("content") for x in row["messages"][:3]]))) and m[1]
    s = Session(row["id"], folder, meta.get("timestamp") or meta.get("started_at") or meta.get("session_timestamp"))
    s.sub = meta.get("thread_source") == "subagent"
    openai(s, row["messages"], {})
    return s


def openai(s, messages, names, time=None):
    for m in messages:
        time = m.get("timestamp") or time
        if m["role"] == "tool":
            text = m.get("content")
            if isinstance(text, str) and text.startswith('[{"') and '"type"' in text[-60:]:
                try: text = json.loads(text)
                except ValueError: pass
            s.add("output", plain(text), time, m.get("name") or names.get(m.get("tool_call_id") or m.get("toolCallId"))); continue
        if m["role"] in ("system", "developer"): s.add("program", plain(m.get("content")), time); continue
        if m["role"] == "user": s.add("person", plain(m.get("content")), time); continue
        s.add("reasoning", plain(m.get("reasoning_content") or m.get("reasoningContent")), time); s.add("agent", plain(m.get("content")), time)
        for c in m.get("tool_calls") or m.get("toolCalls") or []:
            f = c.get("function") or {}; names[c.get("id")] = f.get("name"); s.call(f.get("name"), f.get("arguments"), time)


def raw(lines, name):
    """A raw log of Claude Code, Codex or pi, or the Hub's session format, told apart by its records."""
    s, names = Session(name), {}
    for line in lines:
        try: r = json.loads(line)
        except ValueError: continue
        if not isinstance(r, dict): continue
        time, kind = r.get("timestamp"), r.get("type")
        if kind == "session": s.id, s.folder, s.start = r["id"], r.get("cwd"), time or r.get("created_at")  # pi
        elif kind == "session_meta": p = r["payload"]; s.id, s.folder, s.start = p["id"], p.get("cwd"), p.get("timestamp"); s.sub = p.get("thread_source") == "subagent" or isinstance(p.get("source"), dict)  # Codex
        elif kind == "message":  # pi
            m = r["message"]
            if m["role"] == "user": s.add("person", plain(m.get("content")), time)
            elif m["role"] == "toolResult": s.add("output", plain(m.get("content")), time, m.get("toolName"))
            elif m["role"] == "assistant" and isinstance(m.get("content"), list): blocks(s, m["content"], time, names)
            elif m["role"] == "assistant": openai(s, [m], names, time)
            elif m["role"] in ("tool", "system"): openai(s, [m], names, time)  # the Hub's session format
            elif m["role"] == "bashExecution": s.call("bash", {"command": m.get("command")}, time); s.add("output", plain(m.get("output")), time, "bash")
        elif kind == "response_item":  # Codex
            p = r["payload"]; k = p.get("type")
            if k == "message": s.add({"user": "person", "assistant": "agent"}.get(p["role"], "program"), plain(p.get("content")), time)
            elif k == "reasoning": s.add("reasoning", plain(p.get("summary")) + "\n" + plain(p.get("content")), time)
            elif k in ("function_call", "custom_tool_call", "local_shell_call"):
                names[p.get("call_id")] = p.get("name", k); s.call(p.get("name", k), p.get("arguments") or p.get("input") or p.get("action"), time)
            elif k in ("function_call_output", "custom_tool_call_output"): s.add("output", plain(p.get("output")), time, names.get(p.get("call_id")))
        elif kind in ("user", "assistant") and isinstance(r.get("message"), dict):  # Claude Code
            if r.get("isSidechain"): continue
            s.folder, s.start, s.id = s.folder or r.get("cwd"), s.start or time, r.get("sessionId") or s.id
            content = r["message"].get("content")
            if kind == "assistant": blocks(s, content, time, names); continue
            for part in content if isinstance(content, list) else [content]:
                if isinstance(part, dict) and part.get("type") == "tool_result": s.add("output", plain(part.get("content")), time, names.get(part.get("tool_use_id")))
                else: s.add("program" if r.get("isMeta") or r.get("isCompactSummary") else "person", plain(part), time)
    return s


def blocks(s, content, time, names):
    for part in content if isinstance(content, list) else [{"type": "text", "text": content}]:
        kind = part.get("type")
        if kind == "text": s.add("agent", plain(part.get("text")), time)
        elif kind == "thinking": s.add("reasoning", plain(part.get("thinking")), time)
        elif kind in ("tool_use", "toolCall"): names[part.get("id")] = part.get("name"); s.call(part.get("name"), part.get("input") or part.get("arguments"), time)
