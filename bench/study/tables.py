"""The tables of section 5 of docs/PAPER.md, as Markdown, from runs/results.json and runs/references.json.

usage: tables.py
"""
import json
from ask import HERE

NAMES = {"conversation": "conversation", "full": "everything", "balanced": "everything, tool text at most half", "failures": "conversation + failures", "headers": "conversation + headers", "none": "no memory"}
sign = lambda x: f"{x:+.1f}".replace("-", "−")
span = lambda i, show=sign: f"[{show(i[0])}, {show(i[1])}]"
plain = lambda x: f"{x:.1f}"


def table(*lines):
    print("| " + " | ".join(lines[0]) + " |\n|" + "---|" * len(lines[0]))
    for line in lines[1:]: print("| " + " | ".join(str(c) for c in line) + " |")
    print()


def main():
    found = json.loads((HERE / "runs/results.json").read_text())
    for when in ("24:00 UTC", "22:00 UTC"): print(f"## Complete at {when}\n"); show(found[when])
    size, projects = found["size of all indexed"]["size"], found["size of all indexed"]["projects"]; full = size["full"]
    print(f"Size, all {len(projects)} indexed projects\n")
    table(["Index", "text, MB", "database, MB", "share of everything", "encrypted on a route, MB", "share"], *[[NAMES[c], f"{size[c + ' text'] / 1e6:.1f}", f"{size[c] / 1e6:.1f}", f"{size[c] / full * 100:.1f}%", f"{size[c + ' sealed'] / 1e6:.1f}", f"{size[c + ' sealed'] / size['full sealed'] * 100:.1f}%"] for c in NAMES if c in size])


def show(out):
    q, i = (out["readers"][r]["answerable"] for r in ("qwen", "inkling"))
    print(f"{len(out['projects'])} projects, {q['questions']} answerable questions; second reader {i and i['projects']} projects, {i and i['questions']} questions; verdict: {out['verdict']}\n")
    print("Accuracy, main set\n")
    table(["Indexed", "first reader", "conversation minus this", "only one of the two right", "second reader", "conversation minus this", "mean tokens"],
          *[[name, f"{q['accuracy'][c]['percent']:.1f}% {span(q['accuracy'][c]['interval'], plain)}",
             *([f"{sign(d['points'])} {span(d['interval'])}", f"{d['only conversation right']} : {d['only the other right']}"] if (d := q["conversation minus"].get(c)) else ["", ""]),
             f"{i['accuracy'][c]['percent']:.1f}%" if i else "", f"{sign(d['points'])} {span(d['interval'])}" if i and (d := i["conversation minus"].get(c)) else "",
             round(out["mean tokens"][c]["counted by the program"])] for c, name in NAMES.items()])
    print("By where the answer is, first reader (second reader)\n")
    groups = [*((label, *(out["readers"][r]["by label"].get(label) for r in ("qwen", "inkling"))) for label in out["readers"]["qwen"]["by label"]),
              *((name, *(out["readers"][r][name] for r in ("qwen", "inkling"))) for name in ("not answerable", "stress set"))]
    table(["", "questions", *NAMES.values()],
          *[[name, a["questions"], *(f"{a['accuracy'][c]['percent']:.1f}%" + (f" ({b['accuracy'][c]['percent']:.1f}%)" if b else "") for c in NAMES)] for name, a, b in groups if a])
    print(f"Size of these projects: the conversation takes {out['size ratio'] * 100:.1f}% of everything\n")


if __name__ == "__main__": main()
