"""The study's questions, asked blind.

usage: questions.py show      what the question writer sees of each project -> $STUDY/shown/
       questions.py write     20 questions a project -> questions.jsonl, all of them
       questions.py same      mark those that look for the same answer as an earlier one
"""
import collections, json, re, sys
from ask import HERE, STUDY, ask, claude, each, gpt, prompt, rows, write

PATCH = re.compile(r"\*\*\* (?:Add|Update|Delete) File: ([^\n\\\"']+)")
EDITS = {"edit", "write", "replace", "write_file", "multiedit", "notebookedit", "str_replace_editor", "create", "edit_file"}
PATH = re.compile(r"^(?:file_path|filePath|path|notebook_path): ([^\n]+)", re.M)


def show(project):
    """The project's name, the dates, the first request of each session and the names of the files changed."""
    out = [f"Name: {project['name']}", f"Dates: {project['first']} to {project['last']}"]
    start = {s["id"]: s["start"][:10] for s in rows(HERE / "sessions.jsonl")}
    for n, path in enumerate(sorted((STUDY / "logs/records" / project["id"]).glob("*.jsonl")), 1):
        messages, files = rows(path), collections.Counter()
        first = next(m for m in messages if m["kind"] == "person")
        for m in messages:
            if m["kind"] != "call": continue
            found = PATCH.findall(m["text"]) + (PATH.findall(m["text"])[:1] if m.get("name", "").lower() in EDITS else [])
            files.update("/".join(re.split(r"[/\\]+", f.strip())[-3:]) for f in found)
        text = first["text"] if len(first["text"]) <= 1500 else first["text"][:1500] + " [...]"
        names = [f for f, _ in files.most_common(30)]
        more = f" and {len(files) - 30} more" if len(files) > 30 else ""
        out.append(f"\n## {n}. {start[path.stem]}\nFirst request: {text}\nFiles changed: {', '.join(names) + more if names else 'none'}")
    return "\n".join(out)


def main(step):
    projects = rows(HERE / "projects.jsonl")
    if step == "show":
        (STUDY / "shown").mkdir(exist_ok=True)
        for p in projects: (STUDY / "shown" / f"{p['id']}.txt").write_text(show(p))
    if step == "write":
        check = lambda a: None if isinstance(a, list) and len(a) == 20 and all(isinstance(q, str) for q in a) else "not 20 questions"
        found = each(lambda p: (p["id"], ask("questions", p["id"], claude, prompt("questions", project=(STUDY / "shown" / f"{p['id']}.txt").read_text()), check=check)), projects)
        write(HERE / "questions.jsonl", [{"id": f"{id}q{n:02d}", "question": q} for id, asked in found for n, q in enumerate(asked or [], 1)])
    if step == "same":
        questions = rows(HERE / "questions.jsonl"); known = {q["id"] for q in questions}
        batches = [[q for q in questions if q["id"][:3] in {p["id"] for p in projects[i:i + 6]}] for i in range(0, len(projects), 6)]
        check = lambda a: None if isinstance(a, list) and all(len({i[:3] for i in g}) == 1 and set(g) <= known for g in a) else "unknown ids"
        found = each(lambda b: ask("same", b[0]["id"][:3], gpt, prompt("same", questions="\n".join(f"{q['id']}: {q['question']}" for q in b)), check=check), batches)
        first = {id: min(group) for batch in found for group in batch for id in group if id != min(group)}
        write(HERE / "questions.jsonl", [q | ({"same_as": first[q["id"]]} if q["id"] in first else {}) for q in questions])
        print(len(questions), "questions,", len(first), "look for the same answer as an earlier one")


if __name__ == "__main__": main(sys.argv[1])
