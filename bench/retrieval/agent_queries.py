"""What do agents send to `recall` when a person asks them something? Asks an agent program each question once, with a
stand-in for `vixi-memory mcp` that shows the real tools, writes the query down and finds nothing. The program is stopped
at its first query. Nothing of the person's own setup is loaded: no other servers, no instructions, no sessions kept.
usage: agent_queries.py WHO WORDING AT_ONCE QUESTIONS.jsonl OUT.jsonl [LOGIN]   (questions with set, n, question; goes on where it stopped)
WHO      claude-opus-5-6, gpt-6.3-astra (Codex) or grok-4.7 (Cursor)
WORDING  old or new, the first and the second in wordings.json, or own: the new one with OWN as the description of `query`
LOGIN    Codex and Cursor: a folder with nothing but the login, used in place of the person's settings"""
import json, os, queue, re, signal, subprocess, sys, tempfile, threading, time
from concurrent.futures import ThreadPoolExecutor

OWN = "One short question that names the thing you mean, in the user's own words if they asked it. Not a list of keywords."

def shown(wording):
    """The introduction and the tools as agents saw them then."""
    said = json.load(open(os.path.join(os.path.dirname(os.path.abspath(__file__)), "wordings.json")))["old" if wording == "old" else "new"]
    if wording == "own": said["tools"][0]["inputSchema"]["properties"]["query"]["description"] = OWN
    return said

def serve(tools, out):
    tools = json.load(open(tools))
    for call in map(json.loads, sys.stdin):
        if "id" not in call: continue
        method, params, result = call["method"], call.get("params") or {}, {}
        if method == "initialize": result = {"protocolVersion": params.get("protocolVersion", "2025-06-18"), "capabilities": {"tools": {}}, "serverInfo": {"name": "vixi-memory", "version": "0.1.0"}, "instructions": tools["instructions"]}
        if method == "tools/list": result = {"tools": tools["tools"]}
        if method == "tools/call":
            with open(out, "a") as f: f.write(json.dumps({"tool": params["name"], **(params.get("arguments") or {})}, ensure_ascii=False) + "\n")
            result = {"content": [{"type": "text", "text": "Nothing relevant in 5210 messages and 41 notes."}]}
        print(json.dumps({"jsonrpc": "2.0", "id": call["id"], "result": result}), flush=True)

if sys.argv[1] == "serve": serve(*sys.argv[2:]); sys.exit()
who, wording, many, asked, done = *sys.argv[1:3], int(sys.argv[3]), *map(os.path.abspath, sys.argv[4:6]); login = os.path.abspath(sys.argv[6]) if len(sys.argv) > 6 else None
work = tempfile.mkdtemp(); json.dump(shown(wording), open(work + "/tools.json", "w"))
ENV = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE", "CODEX", "CURSOR", "ANTHROPIC"))}

def command(question, folder):
    """Starts in an empty folder of its own; what the program asks is written to log.jsonl there."""
    server = {"command": sys.executable, "args": [os.path.abspath(__file__), "serve", work + "/tools.json", folder + "/log.jsonl"]}
    if who.startswith("claude"):
        return ["claude", "-p", "--model", who, "--max-turns", "1", "--strict-mcp-config", "--mcp-config", json.dumps({"mcpServers": {"vixi-memory": server}}), "--tools", "", "--allowedTools", "mcp__vixi-memory__recall",
                "--no-session-persistence", "--setting-sources", "", "--disable-slash-commands", "--output-format", "json", "--", question], ENV | {"DISABLE_NON_ESSENTIAL_MODEL_CALLS": "1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1"}
    if who.startswith("gpt"):
        off = [x for f in ("shell_tool", "apps", "multi_agent", "plugins", "image_generation") for x in ("--disable", f)]
        ours = [x for k, v in {**server, "default_tools_approval_mode": "approve"}.items() for x in ("-c", f"mcp_servers.vixi-memory.{k}={json.dumps(v)}")]
        return ["codex", "exec", "--ephemeral", "--ignore-rules", "--skip-git-repo-check", "-s", "read-only", "-m", who, "--effort", "low", *off, "--web-search", "disabled", *ours, "--json", question], ENV | {"CODEX_HOME": login}
    return ["cursor-agent", "-p", "--model", who + "-low", "--trust", "--mode", "ask", "--output-format", "stream-json", question], CURSOR

def folders():
    CURSOR.update(ENV | {"CURSOR_CONFIG_DIR": f"{login}/config", "CURSOR_DATA_DIR": f"{login}/data", "GIT_SSH_COMMAND": "false", "GIT_TERMINAL_PROMPT": "0"})
    for k in range(many):
        w = f"{work}/{k}"; os.makedirs(w + "/.cursor"); free.put(w)
        if not who.startswith("grok"): continue
        # Cursor takes its servers from the folder, and adds the person's own, which are switched off here.
        json.dump({"mcpServers": {"vixi-memory": {"command": sys.executable, "args": [os.path.abspath(__file__), "serve", work + "/tools.json", w + "/log.jsonl"]}}}, open(w + "/.cursor/mcp.json", "w"))
        mcp = lambda *a: subprocess.run(["cursor-agent", "mcp", *a], cwd=w, env=CURSOR, stdin=subprocess.DEVNULL, capture_output=True, text=True).stdout
        known = lambda: dict(l.split(": ", 1) for l in mcp("list").splitlines() if ": " in l)
        for other in known().keys() - {"vixi-memory"}: mcp("disable", other)
        mcp("enable", "vixi-memory"); servers = known()
        assert servers.pop("vixi-memory") == "ready" and set(servers.values()) <= {"disabled"}, servers

def one(row):
    w = free.get(); log = w + "/log.jsonl"; open(log, "w").close(); start = time.time(); cmd, env = command(row["question"], w)
    p = subprocess.Popen(cmd, cwd=w, env=env, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, start_new_session=True)
    first = lambda: next((c for c in map(json.loads, open(log)) if c["tool"] == "recall"), None)
    while p.poll() is None and time.time() - start < 90 and not first(): time.sleep(0.1)
    failed = p.poll() != 0
    try: os.killpg(p.pid, signal.SIGTERM)
    except (ProcessLookupError, PermissionError): pass
    p.wait(); got = first(); free.put(w)
    if not got and failed: return  # an error or too slow, not a choice: the next run asks again
    line = {k: row[k] for k in ("set", "n", "question")} | {"who": who, "wording": wording, "query": None} | {k: v for k, v in (got or {}).items() if k != "tool"}
    with lock, open(done, "a") as f: f.write(json.dumps(line, ensure_ascii=False) + "\n")

lock, free, CURSOR = threading.Lock(), queue.Queue(), {}; folders()
have = {(r["set"], r["n"], r["who"], r["wording"]) for r in map(json.loads, open(done))} if os.path.exists(done) else set()
rows = [r for r in map(json.loads, open(asked)) if (r["set"], r["n"], who, wording) not in have]
with ThreadPoolExecutor(many) as ex: list(ex.map(one, rows))
