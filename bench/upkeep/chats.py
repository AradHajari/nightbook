"""Puts one message to one AI through its own app, in an empty folder, with our test server and no other. Gives the answer, the tokens and the tools."""
import json, os, re, select, subprocess, sys, time
from pathlib import Path
from program import REAL, REFUSED, RUN

HERE = Path(__file__).resolve().parent
SERVER = "vixi-memory"
# name: (app, the model as the app calls it, effort)
MODELS = {"haiku": ("claude", "haiku", None), "sonnet": ("claude", "sonnet", "low"), "helium": ("agy", "gemini-helium-low", None), "luna": ("codex", "gpt-6-luna", "low"), "sol": ("codex", "gpt-6.2-sol", "low")}
OFF = ("apps plugins remote_plugin multi_agent image_generation browser_use browser_use_external browser_use_full_cdp_access computer_use hooks in_app_browser in_app_chat in_app_local_automation goals "
       "tool_suggest view_image workspace_dependencies mentions_v2 skill_mcp_dependency_install model_catalog_in_context shell_snapshot memories").split()
CLEAN = {k: v for k, v in os.environ.items() if not k.startswith(("CLAUDE", "CODEX", "ANTHROPIC", "GEMINI", "AGY", "T3", "VIXI", "NIGHTBOOK", "MCP"))}
LIMIT = re.compile(r"usage limit|quota reached|rate.?limit|hit your limit|too many requests|RESOURCE_EXHAUSTED|overloaded", re.I)
SECONDS = 300


def server(memory):
    return {"command": sys.executable, "args": [str(HERE / "serve.py"), str(memory.program), str(memory.folder / "env.json"), str(memory.log)]}


def boxed(command): return ["/usr/bin/sandbox-exec", "-p", "(version 1)(allow default)" + REFUSED, *command]


def claude(memory, model, effort, says):
    config = memory.folder / "mcp.json"; config.write_text(json.dumps({"mcpServers": {SERVER: server(memory)}}))
    done = subprocess.run(boxed(["claude", "-p", "--model", model, *(["--effort", effort] if effort else []), "--strict-mcp-config", "--mcp-config", str(config), "--tools", "Read", "--allowedTools", f"Read,mcp__{SERVER}",
                                 "--no-session-persistence", "--setting-sources", "", "--disable-slash-commands", "--output-format", "stream-json", "--verbose", "--max-turns", "40"]), input=says, cwd=memory.chat, text=True, capture_output=True, timeout=SECONDS,
                          env=CLEAN | {"DISABLE_NON_ESSENTIAL_MODEL_CALLS": "1", "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1"})
    lines = [json.loads(line) for line in done.stdout.splitlines() if line.startswith("{")]
    last = next((line for line in lines if line["type"] == "result"), None)
    if not last or last.get("is_error"): raise RuntimeError(str(last and last.get("result")) + done.stdout[-300:] + done.stderr[-300:])
    start = next(line for line in lines if line.get("subtype") == "init")
    used = list(last["modelUsage"].values())
    return {"answer": last["result"], "model": "+".join(last["modelUsage"]), "servers": [one["name"] for one in start["mcp_servers"]], "tools": start["tools"],
            "in": sum(u["inputTokens"] + u["cacheCreationInputTokens"] for u in used), "cached": sum(u["cacheReadInputTokens"] for u in used), "out": sum(u["outputTokens"] for u in used), "usd": last.get("total_cost_usd")}


def codex(memory, model, effort, says):
    home = memory.folder / "codex"; home.mkdir(); (home / "auth.json").symlink_to(os.environ.get("UPKEEP_CODEX_LOGIN", REAL / ".codex/auth.json"))
    ours = {**server(memory), "default_tools_approval_mode": "approve"}
    toml = [f"model_reasoning_effort = {json.dumps(effort)}", 'web_search = "disabled"', 'approval_policy = "never"', "include_apps_instructions = false", 'default_permissions = "upkeep"', "[permissions.upkeep.filesystem]", '":minimal" = "read"', '"/opt/homebrew" = "read"', f'{json.dumps(str(memory.chat))} = "read"',
            f"[mcp_servers.{SERVER}]", *(f"{k} = {json.dumps(v)}" for k, v in ours.items())]
    (home / "config.toml").write_text("\n".join(toml) + "\n")
    done = subprocess.run(["codex", "exec", "--ignore-rules", "--ephemeral", "--skip-git-repo-check", "-m", model, "--json", *(x for name in OFF for x in ("--disable", name)), "-"], input=says, cwd=memory.chat, text=True, capture_output=True, timeout=SECONDS,
                          env=CLEAN | {"CODEX_HOME": str(home)})
    said, used, tools = None, None, []
    for line in done.stdout.splitlines():
        if not line.startswith("{"): continue
        line = json.loads(line); item = line.get("item", {})
        if line["type"] == "item.completed" and item["type"] == "agent_message": said = item["text"]
        elif line["type"] == "item.completed": tools.append(" ".join(filter(None, [item["type"], item.get("server"), item.get("tool"), item.get("command")])))
        if line["type"] == "turn.completed": used = line["usage"]
    if not said or not used: raise RuntimeError(done.stdout[-500:] + done.stderr[-500:])
    return {"answer": said, "model": model, "used": tools, "in": used["input_tokens"] - used["cached_input_tokens"], "cached": used["cached_input_tokens"], "out": used["output_tokens"]}


def agy(memory, model, effort, says):
    """`agy -p` always loads the person's own servers, `agy acp` takes a folder of its own, as T3 Code does it."""
    home = memory.folder / "gemini"; (home / "app").mkdir(parents=True); (home / "config").mkdir()
    (home / "app/antigravity-oauth-token").symlink_to(os.environ["UPKEEP_AGY_LOGIN"]); (home / "config/mcp_config.json").write_text('{"mcpServers": {}}')
    env = CLEAN | {"AGY_CLI_FORCE_FILE_TOKEN_STORAGE": "1", "AGY_ACP_FORCE_FILE_STORAGE": "1", "AGY_CLI_DISABLE_AUTO_UPDATE": "true"}
    child = subprocess.Popen(boxed(["agy", "acp", "--gemini-dir", str(home), "--app-data-dir", "app", "--disable-telemetry", "--include-default-customizations=false", "--log-file", str(memory.folder / "agy.log")]),
                             cwd=memory.chat, env=env, stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=open(memory.folder / "agy.err", "w"))
    end, rest, count, heard, said, tools, asked = time.time() + SECONDS, b"", 0, open(memory.folder / "acp.jsonl", "w"), [], {}, []
    def send(message): child.stdin.write(json.dumps({"jsonrpc": "2.0", **message}).encode() + b"\n"); child.stdin.flush()
    def ask(method, params):
        nonlocal rest, count
        count += 1; mine = count; send({"id": mine, "method": method, "params": params})
        while True:
            while b"\n" in rest:
                line, rest = rest.split(b"\n", 1)
                try: line = json.loads(line)
                except ValueError: continue
                heard.write(json.dumps(line, ensure_ascii=False) + "\n"); heard.flush()
                if line.get("method") == "session/update":
                    new = line["params"]["update"]; kind = new.get("sessionUpdate")
                    if kind == "agent_message_chunk": said.append(new["content"].get("text", ""))
                    if kind in ("tool_call", "tool_call_update"): tools[new["toolCallId"]] = tools.get(new["toolCallId"]) or new.get("title")
                elif line.get("method") == "session/request_permission":
                    # Only our server and reading in the chat's folder.
                    call = line["params"]["toolCall"]; text = json.dumps(call); asked.append(call.get("title"))
                    fine = SERVER in text or call.get("kind") == "read" and str(memory.chat) in text
                    option = next((one for one in line["params"]["options"] if one["kind"] == ("allow_once" if fine else "reject_once")), None)
                    send({"id": line["id"], "result": {"outcome": {"outcome": "selected", "optionId": option["optionId"]} if option else {"outcome": "cancelled"}}})
                elif "method" in line and "id" in line: send({"id": line["id"], "error": {"code": -32601, "message": "no"}})
                elif line.get("id") == mine:
                    if "error" in line: raise RuntimeError(f"{method}: {line['error']}")
                    return line["result"]
            ready, _, _ = select.select([child.stdout], [], [], max(0, end - time.time()))
            chunk = os.read(child.stdout.fileno(), 1 << 20) if ready else b""
            if not chunk: raise RuntimeError(f"{method}: no answer, exit {child.poll()} " + (memory.folder / "agy.err").read_text()[-300:])
            rest += chunk
    try:
        ask("initialize", {"protocolVersion": 1, "clientInfo": {"name": "upkeep", "version": "1"}, "clientCapabilities": {"fs": {"readTextFile": False, "writeTextFile": False}, "terminal": False}})
        ask("authenticate", {"methodId": "oauth-personal"})
        ours = server(memory)
        session = ask("session/new", {"cwd": str(memory.chat), "mcpServers": [{"name": SERVER, **ours, "env": []}], "_meta": {"antigravity": {"eagerMcpServers": [SERVER]}}})
        ask("session/set_model", {"sessionId": session["sessionId"], "modelId": model})
        said.clear(); end_of = ask("session/prompt", {"sessionId": session["sessionId"], "prompt": [{"type": "text", "text": says}]})
    finally: child.terminate(); child.wait(20)
    return {"answer": "".join(said), "model": model, "used": [name for name in tools.values() if name], "asked": asked, "in": end_of["usage"]["inputTokens"], "cached": end_of["usage"]["cachedReadTokens"], "out": end_of["usage"]["outputTokens"]}


def chat(memory, name, says):
    app, model, effort = MODELS[name]
    start = time.time(); got = {"claude": claude, "codex": codex, "agy": agy}[app](memory, model, effort, says)
    return {**got, "seconds": round(time.time() - start, 1)}
