"""Chooses the projects and sessions of the study by the rules in SESSIONS.md.

usage: sessions.py index DATASET..   what each session is, without its words -> $STUDY/index/
       sessions.py choose            apply the rules -> sessions.jsonl, projects.jsonl
       sessions.py extract           the chosen sessions in one form -> $STUDY/logs/
"""
import collections, glob, gzip, io, json, os, random, re, sys, zipfile
from concurrent.futures import ProcessPoolExecutor
from pathlib import Path
import logs

HERE = Path(__file__).parent
STUDY = Path(os.environ.get("STUDY", Path.home() / "dev/vixi-memory-study"))
LAB = Path(os.environ.get("VIXI_MEMORY_LAB", Path.home() / "dev/vixi-memory-lab"))
RAW, SEED = STUDY / "data/raw", 20261227
SESSIONS, MESSAGES, NEWEST, PROJECTS = 5, 200, 60, 60
# Names of places people start agents in, which say nothing about a project.
PLACES = set("~ $home . developer workspaces [project_root] <repo> new_folder $local_path home ~home root desktop downloads ~desktop ~downloads ~documents documents documentos tmp temp private unknown workspace "
             "app code src repo projects project new-folder nova-pasta 未命名文件夹 system32 users user none basedir project-root local-path "
             "github git dev work default ideaprojects vscode scratch cwd main".split())
WORKTREE = re.compile(r"([/\\]\.?(?:claude|codex|t3|git)?[/\\]?\.?worktrees?[/\\].*|--?(?:megaplan-|claude-|codex-)?worktrees?-.*)$", re.I)


def read(dataset, only=None):
    """Every session of a dataset, or only those in {file: ids}. Yields (file, session)."""
    base = RAW / dataset
    for path in sorted(glob.glob(f"{base}/**/*", recursive=True)):
        file = os.path.relpath(path, base)
        if only is not None and file not in only or "/subagents/" in f"/{file}" or os.path.basename(file).startswith("agent-"): continue
        if path.endswith(".parquet"):
            import pyarrow.parquet as pq
            f = pq.ParquetFile(path); have = f.schema_arrow.names
            if "messages" not in have or "session_id" not in have: continue
            for batch in f.iter_batches(16):
                for row in batch.to_pylist():
                    name = row.get("file_path") or ""
                    if "subagents/" in name or os.path.basename(name).startswith("agent-"): continue
                    if only is None or row["session_id"] in only[file]:
                        yield file, logs.dataclaw(row) if "project" in have else logs.hub(row)
        elif path.endswith(".jsonl"):
            with open(path, encoding="utf-8-sig") as f:
                first = f.readline(); f.seek(0)
                try: head = json.loads(first)
                except ValueError: continue
                if not isinstance(head, dict): continue
                if "messages" in head and "session_id" in head:
                    for line in f:
                        if only is not None and not any(i in line[:400] for i in only[file]): continue
                        row = json.loads(line)
                        if only is None or row["session_id"] in only[file]: yield file, logs.dataclaw(row)
                elif "messages" in head and "metadata" in head:
                    for line in f:
                        if only is None or any(i in line[:200] for i in only[file]): yield file, logs.chat(json.loads(line))
                elif "type" in head: yield file, logs.raw(f, os.path.basename(path)[:-6])
        elif path.endswith(".zip"):
            with zipfile.ZipFile(path) as z:
                for part in z.namelist():
                    if part == "session.jsonl":  # the others are sub-agents
                        with z.open(part) as f: yield file, logs.raw(io.TextIOWrapper(f, "utf-8-sig"), os.path.basename(part)[:-6])


def opening(text): return " ".join(text[:400].split())[:80]


# A sub-agent is asked by an agent: its first request stands in a tool call of another session.
ASKED = re.compile(r"(?:^(?:message|prompt|task|instructions?|input|items|text)[\"\\]*: ?|(?:codex exec|claude -p|claude --print|gemini -p)[^\"'\n]*[\"'])(.{40,400})", re.M | re.S)
SUBAGENT = re.compile(r"\s*You are (?:an? )?(?:[\w-]+ ){0,3}sub-?agent", re.I)


def index(dataset):
    out = STUDY / "index" / (dataset.replace("/", "__") + ".jsonl"); out.parent.mkdir(exist_ok=True)
    count = 0
    with open(out, "w") as f:
        for file, s in read(dataset):
            kinds = collections.Counter(m["kind"] for m in s.messages)
            said = [m["text"] for m in s.messages if m["kind"] == "person"]
            asked = {opening(t.replace("\\n", "\n")) for m in s.messages if m["kind"] == "call" for t in ASKED.findall(m["text"])}
            times = [m["time"] for m in s.messages if m.get("time")]
            f.write(json.dumps({"dataset": dataset, "file": file, "session": s.id, "folder": s.folder, "start": str(s.start or (times or [""])[0] or ""),
                                "kinds": kinds, "messages": sum(n for k, n in kinds.items() if k != "program"),
                                "bytes": sum(len(m["text"].encode()) for m in s.messages), "first": said[0][:300] if said else "", "length": len(said[0]) if said else 0,
                                "opening": opening(said[0]) if said else "", "sub": s.sub or bool(said and SUBAGENT.match(said[0])), "asked": sorted(asked)},
                               ensure_ascii=False) + "\n")
            count += 1
    return dataset, count


def folder_name(folder, homes):
    """The folder's own name and its parents, or None for a place that is not a project."""
    if not folder: return None
    path = [p for p in re.split(r"[/\\]+", WORKTREE.sub("", folder.strip())) if p]
    if re.fullmatch(r"([a-z]:|)(users|home)?", "".join(path[:-1]).lower()) and len(path) > 1 and path[-2].lower() in ("users", "home"): return None
    if len(path) == 1: path = [re.sub(r"^.*-repos-", "", path[0])]
    while path and (path[-1].lower().replace(" ", "-") in PLACES or path[-1] in homes): return None
    name = path[-1] if path else None
    return None if not name or re.fullmatch(r"[0-9a-f]{8,}|[a-z]:", name, re.I) else tuple(path)


def key(name): return re.sub(r"[ _]", "-", name.lower())


def recall_eval():
    """Names of its projects and ids of its sessions."""
    import pyarrow.parquet as pq
    base, names, ids = LAB / "data/recall-eval", {"funes", "pi-web", "pi", "pi-mono"}, set()
    for file in glob.glob(f"{base}/*/sessions*.jsonl"):
        for row in map(json.loads, open(file)):
            ids.add(row["session_id"])
            if row["repo"].startswith("thomasmustier/"): names.add(row["repo"].split("/")[1].removesuffix("-sessions"))
    for m in pq.read_table(base / "swe-chat/traces.parquet", columns=["metadata"]).column(0).to_pylist(): names.add(json.loads(m)["repo_id"].split("/")[1])
    return {key(n) for n in names}, ids


def choose():
    sources = {r["dataset"]: r for r in json.load(open(HERE / "sources.json")) if r["used"]}
    from sources import HOMES
    drop, rows, asked = collections.Counter(), {}, collections.defaultdict(set)
    known_names, known_ids = recall_eval()
    for name, source in sources.items():
        for r in map(json.loads, open(STUDY / "index" / (name.replace("/", "__") + ".jsonl"))):
            r["publisher"], r["path"] = source.get("publisher") or name.split("/")[0], None
            for text in r.pop("asked"): asked[r["publisher"], text].add(r["session"])
            if not r["kinds"].get("person"): drop["sessions: nothing a person typed"] += 1; continue
            if not r["kinds"].get("output"): drop["sessions: no tool output"] += 1; continue
            if r["session"] in known_ids: drop["sessions: in recall-eval"] += 1; continue
            r["path"] = (source["project"],) if "project" in source else folder_name(r["folder"], HOMES.get(r["publisher"], []))
            if not r["path"]: drop["sessions: in a place that is not a project"] += 1; continue
            old = rows.get(r["session"])
            if old: drop["sessions: another copy"] += 1
            if not old or r["messages"] > old["messages"]: rows[r["session"]] = r
    for id, r in list(rows.items()):
        if r["sub"] or len(r["opening"]) >= 40 and asked[r["publisher"], r["opening"]] - {id}: drop["sessions: a sub-agent's"] += 1; del rows[id]
    # A folder inside another folder where the person also worked belongs to that one.
    people = collections.defaultdict(set)
    for r in rows.values(): people[r["publisher"]].add(tuple(r["path"]))
    projects = collections.defaultdict(list)
    for r in rows.values():
        path, mine = tuple(r["path"]), people[r["publisher"]]
        outer = min((p for p in mine if len(p) > 1 and path[:len(p)] == p), key=len, default=path)
        name = outer[-1]
        if len(outer) == 1:  # Claude Code writes a path as one name with dashes: keep what follows a known folder.
            names = {key(p[-1]) for p in mine}
            for cut in [m.start() for m in re.finditer("-", name)]:
                if (key(name[:cut]) in names or name[:cut].lower() in PLACES) and (key(name[cut + 1:]) in names or name[:cut].lower() in PLACES): name = name[cut + 1:]; break
        projects[r["publisher"], key(name)].append({**r, "name": name})
    chosen = []
    for (publisher, name), found in sorted(projects.items()):
        if name in known_names: drop["projects: in recall-eval"] += 1; drop["sessions: of those projects"] += len(found); continue
        starts = collections.Counter(r["first"][:60] for r in found if r["length"] > 200)
        own = [r for r in found if r["length"] <= 200 or starts[r["first"][:60]] < 5]
        drop["sessions: started by a program"] += len(found) - len(own)
        own = sorted(own, key=lambda r: (r["start"], r["session"]), reverse=True)[:NEWEST]
        if len(own) < SESSIONS or sum(r["messages"] for r in own) < MESSAGES: drop["projects: too small"] += 1; continue
        chosen.append((publisher, name, own))
    print(len(chosen), "projects qualify")
    qualify = [{"publisher": p, "name": o[0]["name"], "sessions": len(o)} for p, _, o in chosen]
    if len(chosen) > PROJECTS: chosen = sorted(random.Random(SEED).sample(chosen, PROJECTS), key=lambda c: c[:2])
    with open(HERE / "projects.jsonl", "w") as f, open(HERE / "sessions.jsonl", "w") as g:
        for n, (publisher, _, own) in enumerate(chosen, 1):
            id = f"p{n:02d}"
            f.write(json.dumps({"id": id, "name": collections.Counter(r["name"] for r in own).most_common(1)[0][0], "publisher": publisher, "sessions": len(own), "messages": sum(r["messages"] for r in own),
                                "bytes": sum(r["bytes"] for r in own), "first": min(r["start"] for r in own)[:10], "last": max(r["start"] for r in own)[:10],
                                "licence": sorted({str(sources[r["dataset"]]["licence"]) for r in own})}, ensure_ascii=False) + "\n")
            for m, r in enumerate(reversed(own), 1):
                g.write(json.dumps({"id": f"{id}s{m:02d}", "dataset": r["dataset"], "revision": sources[r["dataset"]]["revision"], "file": r["file"], "session": r["session"],
                                    "start": r["start"][:19], "messages": r["messages"]}, ensure_ascii=False) + "\n")
    (HERE / "runs/sessions.json").write_text(json.dumps({"dropped": drop, "qualify": qualify}, indent=1, ensure_ascii=False) + "\n")
    print(dict(drop))


def extract(dataset):
    """Writes each chosen session twice: as records, and as text to search, where a header gives each message's place."""
    wanted = {(r["file"], r["session"]): r for r in map(json.loads, open(HERE / "sessions.jsonl")) if r["dataset"] == dataset}
    only = collections.defaultdict(set)
    for file, id in wanted: only[file].add(id)
    done = set()
    for file, s in read(dataset, only):
        row = wanted.get((file, s.id))
        if not row or row["id"] in done or sum(m["kind"] != "program" for m in s.messages) != row["messages"]: continue
        done.add(row["id"]); project = row["id"].split("s")[0]
        for kind in ("records", "text"): (STUDY / "logs" / kind / project).mkdir(parents=True, exist_ok=True)
        with open(STUDY / f"logs/records/{project}/{row['id']}.jsonl", "w") as f, open(STUDY / f"logs/text/{project}/{row['id']}.txt", "w") as g:
            g.write(f"Session {row['id']}, started {row['start'][:10]}\n\n")
            for n, m in enumerate(s.messages, 1):
                m = {"place": f"{row['id']}:{n}", **m, "time": str(m.get("time") or "")[:19]}
                f.write(json.dumps(m, ensure_ascii=False) + "\n")
                g.write(f"[[{m['place']} {m['kind']}{' ' + m['name'] if m.get('name') else ''} {m['time']}]]\n{m['text']}\n\n")
    return dataset, len(done), sorted(r["id"] for r in wanted.values() if r["id"] not in done)


if __name__ == "__main__":
    if sys.argv[1] == "index":
        with ProcessPoolExecutor(7) as pool:
            for done in pool.map(index, sys.argv[2:]): print(*done, flush=True)
    elif sys.argv[1] == "choose": choose()
    elif sys.argv[1] == "extract":
        with ProcessPoolExecutor(7) as pool:
            for done in pool.map(extract, sorted({json.loads(l)["dataset"] for l in open(HERE / "sessions.jsonl")})): print(*done, flush=True)
