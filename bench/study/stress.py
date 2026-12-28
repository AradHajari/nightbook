"""Candidates for the stress set: questions whose answer the writer saw in the output of a tool.

usage: stress.py              5 a project -> stress.jsonl

They get references, checks and labels like all others. The stress set is made of those whose support turns out to be
in tool text only, up to 150 (references.py finish).
"""
import json, random
from ask import HERE, STUDY, ask, claude, each, prompt, rows, write

SEED, PIECES = 20261227, 12


def pieces(project):
    """Outputs of 300 characters or more, from as many sessions as there are, at random."""
    pick, sessions = random.Random(f"{SEED} {project}"), []
    for path in sorted((STUDY / "logs/records" / project).glob("*.jsonl")):
        long = [m for m in rows(path) if m["kind"] == "output" and len(m["text"]) >= 300]
        pick.shuffle(long); sessions.append(long[:PIECES])
    pick.shuffle(sessions)
    return [s[i] for i in range(PIECES) for s in sessions if i < len(s)][:PIECES]


def write_for(project):
    found = pieces(project["id"])
    text = "\n\n".join(f"### Piece {n}\n{m['text'][:2000]}" for n, m in enumerate(found, 1))
    mine = [q["question"] for q in rows(HERE / "questions.jsonl") if q["id"].startswith(project["id"])][:3]
    check = lambda a: None if isinstance(a, list) and len(a) == 5 and all(1 <= q["piece"] <= len(found) for q in a) else "not 5 questions"
    asked = ask("stress", project["id"], claude, prompt("stress", name=project["name"], examples=json.dumps(mine, ensure_ascii=False), pieces=text), check=check) or []
    return [{"id": f"{project['id']}t{n:02d}", "question": q["question"], "seen": found[q["piece"] - 1]["place"]} for n, q in enumerate(asked, 1)]


if __name__ == "__main__": write(HERE / "stress.jsonl", [q for found in each(write_for, rows(HERE / "projects.jsonl")) for q in found])
