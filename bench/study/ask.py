"""Puts one prompt to one of the study's models through its command line, and logs the tokens in runs/calls.jsonl.

A call sees its prompt and, if a folder is given, may read the files in it. A failed call is repeated twice. Every
answer is kept in $STUDY/answers/, so that a run can go on where it stopped.
"""
import json, os, re, subprocess, threading, time
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path

HERE = Path(__file__).parent
STUDY = Path(os.environ.get("STUDY", Path.home() / "dev/vixi-memory-study"))
OPUS, SONNET, GPT, GEMINI = "claude-opus-5-6", "claude-sonnet-5-6", "gpt-6.2-sol", "gemini-helium-high"
OFF = ("apps plugins remote_plugin multi_agent image_generation browser_use browser_use_external browser_use_full_cdp_access computer_use hooks "
       "in_app_browser in_app_chat in_app_local_automation goals tool_suggest view_image workspace_dependencies mentions_v2 "
       "skill_mcp_dependency_install model_catalog_in_context shell_snapshot memories").split()
# Which of the owner's logins Codex uses. ask.py runs on a computer with more than one.
CODEX = {"CODEX_HOME": os.environ.get("STUDY_CODEX_HOME", str(Path.home() / ".codex"))}
CLOSED, GATE = {}, threading.Lock()
LIMIT = re.compile(r"usage limit|quota reached|rate.?limit|hit your limit|too many requests|RESOURCE_EXHAUSTED", re.I)
EMPTY, LOCK = STUDY / "empty", threading.Lock()
# Searches share the computer with other work: two threads each.
RG = STUDY / "ripgreprc"
SEARCH = {"RIPGREP_CONFIG_PATH": str(RG)}


def claude(prompt, folder, effort, model=OPUS):
    # Claude Code uses a small model for chores of its own; here that is the same model.
    quiet = {"ANTHROPIC_DEFAULT_HAIKU_MODEL": model, "ANTHROPIC_SMALL_FAST_MODEL": model, "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1"}
    run = subprocess.run(["claude", "-p", "--safe-mode", "--restricted", "--strict-mcp-config", "--no-session-persistence", "--model", model, "--effort", effort or "high",
                          "--tools", "Read,Grep,Glob" if folder else "", "--system-prompt", "You do the task you are given, carefully, and answer in the form it asks for.",
                          "--output-format", "json"], input=prompt, cwd=folder or EMPTY, env=os.environ | quiet | SEARCH, capture_output=True, text=True, timeout=3600)
    out = json.loads(run.stdout); out = out[-1] if isinstance(out, list) else out
    assert not out.get("is_error"), str(out.get("result"))[:300]
    assert set(out["modelUsage"]) == {model}, out["modelUsage"]
    u = out["modelUsage"][model]
    return out["result"], {"in": u["inputTokens"] + u["cacheCreationInputTokens"], "cached": u["cacheReadInputTokens"], "out": u["outputTokens"]}


def sonnet(prompt, folder, effort): return claude(prompt, folder, effort, SONNET)


class Full(Exception): """A login's limit is used as far as this study may use it."""


def left_gpt():
    run = subprocess.Popen(["codex", "app-server"], stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL, env=os.environ | CODEX, text=True)
    stop = threading.Timer(60, run.kill); stop.start()
    try:
        for r in ({"id": 1, "method": "initialize", "params": {"clientInfo": {"name": "study", "version": "1"}}}, {"method": "initialized"}, {"id": 2, "method": "account/rateLimits/read"}):
            run.stdin.write(json.dumps(r) + "\n")
        run.stdin.flush()
        for line in run.stdout:
            r = json.loads(line)
            if r.get("id") == 2: now = r["result"]["rateLimits"]; return {"5h" if w["windowDurationMins"] < 1440 else "week": w["usedPercent"] for w in (now.get("primary"), now.get("secondary")) if w}
    finally: stop.cancel(); run.kill(); run.wait()


def left_claude():
    """Claude Code names a window only once it has begun."""
    said = json.loads(subprocess.run(["claude", "-p", "/usage", "--output-format", "json", "--no-session-persistence"], stdin=subprocess.DEVNULL, cwd=EMPTY, capture_output=True, text=True, timeout=90).stdout)["result"]
    return {name: int(m[1]) for name, words in (("5h", r"Current session[^:]*"), ("week", r"Current week \(all models\)")) if (m := re.search(words + r": (\d+)% used", said))}


def left_gemini():
    said = json.loads(subprocess.run(["agy", "--sandbox", "--output-format", "json", "-p", "/usage"], stdin=subprocess.DEVNULL, cwd=EMPTY, capture_output=True, text=True, timeout=90).stdout)
    found = {b["id"]: round(100 - 100 * b.get("remaining_fraction", 0)) for g in said["command"]["data"]["groups"] for b in g["buckets"]}
    return {"5h": found["gemini-5h"], "week": found["gemini-weekly"]}


def quota(model):
    """The percent used of each window of a model's login. Asking costs nothing."""
    used = {claude: left_claude, sonnet: left_claude, gpt: left_gpt, gemini: left_gemini}[model]()
    if not used: raise ValueError("the limits cannot be read")
    return used


def room(model):
    """The logins are shared with their owner and with other work: start nothing above 70 percent of any window (GPT: 60), and look
    again after ten minutes. Limits that cannot be read count as full."""
    with GATE:
        if time.time() < CLOSED.get(model, 0): raise Full("closed")
        try: used = quota(model)
        except Exception as e: used = {"unread": 100}; print("limits unread:", model.__name__, type(e).__name__, flush=True)
        if max(used.values()) >= (60 if model is gpt else 70): CLOSED[model] = time.time() + 600; print(time.strftime("%H:%M"), model.__name__, "waits,", used, flush=True); raise Full(str(used))
        return used


def gpt(prompt, folder, effort):
    run = subprocess.run(["codex", "exec", "--ignore-user-config", "--ignore-rules", "--ephemeral", "--skip-git-repo-check", "-m", GPT, "--json",
                          *(x for name in OFF for x in ("--disable", name)), *(x for c in (f'model_reasoning_effort="{effort or "medium"}"', 'web_search="disabled"', 'approval_policy="never"',
                          "project_doc_max_bytes=0", "include_apps_instructions=false", 'default_permissions="study"', f"permissions.study.filesystem={ {':minimal': 'read', '/opt/homebrew': 'read', str(RG): 'read', str(folder or EMPTY): 'read'} }".replace("': '", "'='")) for x in ("-c", c)), "-"], input=prompt, cwd=folder or EMPTY, env=os.environ | SEARCH | CODEX, capture_output=True, text=True, timeout=3600)
    said, used = None, None
    for line in run.stdout.splitlines():
        try: r = json.loads(line)
        except ValueError: continue
        if r.get("type") == "item.completed" and r["item"].get("type") == "agent_message": said = r["item"]["text"]
        if r.get("type") == "turn.completed": used = r["usage"]
    assert said and used, (run.stdout[-300:] + run.stderr[-300:])
    return said, {"in": used["input_tokens"] - used["cached_input_tokens"], "cached": used["cached_input_tokens"], "out": used["output_tokens"]}


def gemini(prompt, folder, effort):
    run = subprocess.run(["agy", "--sandbox", "--disable-slash-commands", "--model", GEMINI, "--output-format", "json", "-p", prompt], cwd=folder or EMPTY, env=os.environ | SEARCH, capture_output=True, text=True, timeout=3600)
    out = json.loads(run.stdout); u = out["usage"]
    assert out["status"] == "SUCCESS", run.stdout[:300]
    return out["response"], {"in": u["input_tokens"] - (u["cache_read_tokens"] if u["cache_read_tokens"] <= u["input_tokens"] else 0), "cached": u["cache_read_tokens"], "out": u["output_tokens"]}


def ask(step, id, model, prompt, folder=None, effort=None, check=None):
    """The model's answer as JSON. `check` returns what is wrong with an answer, or nothing."""
    kept = STUDY / "answers" / step / f"{id}.json"
    if kept.exists(): return json.loads(kept.read_text())
    kept.parent.mkdir(parents=True, exist_ok=True); EMPTY.mkdir(exist_ok=True); RG.write_text("--threads=2\n")
    for attempt in range(3):
        limits = room(model)
        start, used, wrong, answer = time.time(), {}, None, None
        try:
            text, used = model(prompt, folder, effort)
            answer = parse(text); wrong = check and check(answer)
        except Exception as e:
            wrong = f"{type(e).__name__}: {e}"[:300]
            if LIMIT.search(wrong): CLOSED[model] = time.time() + 600; print("refused:", step, id, model.__name__, flush=True); raise Full(wrong)  # not an answer, so not one of the three attempts
        with LOCK, open(HERE / "runs/calls.jsonl", "a") as f:
            f.write(json.dumps({"at": time.strftime("%Y-%m-%dT%H:%M:%S"), "step": step, "id": id, "model": {claude: OPUS, sonnet: SONNET, gpt: GPT, gemini: GEMINI}[model], "attempt": attempt + 1, "limits": limits, "seconds": round(time.time() - start), **used,
                                "failed": wrong and re.sub(r"/Users/\w+", "~", str(wrong)).replace("\n", " ")[:200]}, ensure_ascii=False) + "\n")
        if not wrong: kept.write_text(json.dumps(answer, ensure_ascii=False, indent=1)); return answer
    print("failed three times:", step, id, wrong, flush=True)


def parse(text):
    """The first JSON value in a text."""
    text = re.sub(r"^```(?:json)?\s*|```\s*$", "", text.strip(), flags=re.M)
    start = min(i for i in (text.find("["), text.find("{")) if i >= 0)
    return json.JSONDecoder(strict=False).raw_decode(text[start:])[0]


def each(work, items, at_once=4):
    with ThreadPoolExecutor(at_once) as pool: return list(pool.map(work, items))


def prompt(name, /, **values):
    text = (HERE / "prompts" / f"{name}.md").read_text()
    for key, value in values.items(): text = text.replace("{{" + key + "}}", value)
    return text


def rows(path): return [json.loads(line) for line in open(path)]


def write(path, items): Path(path).write_text("".join(json.dumps(i, ensure_ascii=False) + "\n" for i in items))
