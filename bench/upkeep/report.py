"""Tables from results/. usage: report.py VERSION [VERSION…]   Writes Markdown to standard output."""
import json, sys
from collections import Counter, defaultdict
from pathlib import Path

WAYS = ["add", "correct", "move", "merge", "forget", "rearrange", "must", "nothing"]
KINDS = {"unsaved": "new facts not saved", "lost": "facts lost", "stale": "stale left", "double": "doubles left", "touched": "others moved", "place": "wrong place", "extra": "needless memories"}
CHANGE = {"remember", "forget", "rearrange"}


def rows(version): return [{**json.loads(line), "by": path.stem.split("-", 1)[1]} for path in sorted((Path(__file__).parent / "results").glob(f"{version}-*.jsonl")) for line in open(path)]
def part(some): return f"{sum(row['good'] for row in some)}/{len(some)}" if some else "–"
def table(head, lines): print("| " + " | ".join(head) + " |\n|" + "---|" * len(head)); [print("| " + " | ".join(map(str, line)) + " |") for line in lines]; print()


for version in sys.argv[1:]:
    all_ = rows(version); models = sorted({row["by"] for row in all_})
    print(f"## {version}: {part(all_)} good\n\nGood results, for each way and model:\n")
    table(["", *models, "all"], [[way, *(part([row for row in all_ if row["way"] == way and row["by"] == model]) for model in models), part([row for row in all_ if row["way"] == way])] for way in WAYS] + [["**all**", *(part([row for row in all_ if row["by"] == model]) for model in models), part(all_)]])
    print("What was wrong, counted in sentences or memories, and the number of chats it was in:\n")
    def count(kind, some): found = [sum(one == kind for one, _ in row["wrong"]) for row in some]; return f"{sum(found)} in {sum(map(bool, found))}" if sum(found) else "0"
    table(["", *models, "all"], [[name, *(count(kind, [row for row in all_ if row["by"] == model]) for model in models), count(kind, all_)] for kind, name in KINDS.items()])
    def silent(some): return sum(not row["good"] and not any(call["tool"] in CHANGE and not call["error"] for call in row["calls"]) for row in some)
    mean = lambda values: round(sum(values) / max(1, len(values)))
    table(["", *models], [["bad because nothing was changed at all", *(silent([row for row in all_ if row["by"] == model]) for model in models)],
        ["calls a chat", *(round(sum(len(row["calls"]) for row in all_ if row["by"] == model) / max(1, sum(row["by"] == model for row in all_)), 1) for model in models)],
        ["refused calls", *(sum(call["error"] for row in all_ if row["by"] == model for call in row["calls"]) for model in models)],
        *([name, *(mean([row[key] for row in all_ if row["by"] == model]) for model in models)] for key, name in (("in", "tokens in, new"), ("cached", "tokens in, cached"), ("out", "tokens out"), ("seconds", "seconds")))])
    print("Calls a chat and the tools used, for each way:\n")
    lines = []
    for way in WAYS:
        some = [row for row in all_ if row["way"] == way]; used = Counter()
        for row in some:
            kinds = {("remember: replace" if (call["with"] or {}).get("replaces") else "remember: move" if (call["with"] or {}).get("id") else "remember: new") if call["tool"] == "remember" else call["tool"] for call in row["calls"] if not call["error"] and call["tool"] in CHANGE}
            used.update(kinds or {"no change"})
        lines.append([way, round(sum(len(row["calls"]) for row in some) / max(1, len(some)), 1), ", ".join(f"{name} {many}" for name, many in used.most_common())])
    table(["", "calls", "in how many chats"], lines)
