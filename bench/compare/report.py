"""Makes the tables from results/. `run.py report` prints them, `run.py report write` puts them into the two files."""
import json
import statistics
from pathlib import Path

import numpy as np

HERE = Path(__file__).resolve().parent
SETS = ["funes-memory", "sharegpt-en", "swe-chat-pt"]
MAIN = ["vixi-memory", "funes", "funes-text", "mempalace", "agentmemory", "agentmemory-smart", "ai-memory", "longhand",
        "longhand-search", "rg-best", "rg-newest"]  # default settings; tools with two searches are asked both ways
OTHERS = ["vixi-memory-4000", "vixi-memory-before", "mempalace-gemma", "agentmemory-local", "ai-memory-e5"]
RESAMPLES = 10_000


def load(tool, name, what):
    path = HERE / "results" / f"{tool}.{name}.{what}.json"
    return json.loads(path.read_text()) if path.exists() else None


def titles():
    from run import adapters
    return {key: kind.title for key, kind in adapters().items()}


def values(tool, name, field):
    """One number for each usable question, with its session."""
    answers = load(tool, name, "ask")
    if not answers:
        return None
    pick = {"found": lambda r: r["found"], "found_200": lambda r: r["found_200"], "open_200": lambda r: r["open_200"]}.get(field)
    if not pick:
        kind, budget = field.split(":")
        pick = lambda r: r[kind][budget]  # noqa: E731
    return {r["id"]: (r["session"], float(pick(r))) for r in answers["questions"] if r["usable"]}


def interval(ours, theirs, seed=1):
    """Vixi Memory minus the other tool, in points: sessions are drawn again with all of their questions."""
    sessions = sorted({session for session, _ in ours.values()})
    place = {session: at for at, session in enumerate(sessions)}
    sums, counts = np.zeros(len(sessions)), np.zeros(len(sessions))
    for key, (session, value) in ours.items():
        sums[place[session]] += value - theirs[key][1]
        counts[place[session]] += 1
    drawn = np.random.default_rng(seed).integers(0, len(sessions), (RESAMPLES, len(sessions)))
    means = sums[drawn].sum(1) / counts[drawn].sum(1)
    low, high = np.percentile(means, [2.5, 97.5])
    return 100 * sums.sum() / counts.sum(), 100 * low, 100 * high


def share(found):
    return f"{100 * sum(value for _, value in found.values()) / len(found):.0f}%"


def asked(name, usable=False):
    """How many questions a number is over: all that were asked, or those whose evidence can be checked."""
    questions = load("vixi-memory", name, "ask")["questions"]
    return sum(r["usable"] for r in questions) if usable else len(questions)


def table(head, rows):
    print("\n| " + " | ".join(head) + " |\n|" + "---|" * len(head))
    for row in rows:
        print("| " + " | ".join(map(str, row)) + " |")


def evidence(tools, name, fields, heads):
    names, rows = titles(), []
    ours = {field: values("vixi-memory", name, field) for field in fields}
    for tool in tools:
        row = [names.get(tool, tool)]
        for field in fields:
            found = values(tool, name, field)
            if not found:
                break
            cell = share(found)
            if tool != "vixi-memory" and ours[field]:
                middle, low, high = interval(ours[field], found)
                verdict = "" if low <= 0 <= high else (" ▲" if low > 0 else " ▼")
                cell += f" ({middle:+.0f}: {low:+.0f} to {high:+.0f}){verdict}"
            row.append(cell)
        else:
            rows.append(row)
    table(["Tool", *heads], rows)


def lengths(tools):
    """How long hits are: what decides how many fit."""
    names, rows = titles(), []
    for tool in tools:
        cells = []
        for name in SETS:
            answers = load(tool, name, "ask")
            rows_ = answers["questions"] if answers else []
            cells.append(f"{percentile([r['first_hit'] for r in rows_], 50):,} / {percentile([r['hits'] for r in rows_], 50)}"
                         if rows_ else "–")
        rows.append([names[tool], *cells])
    table(["Tool", *(f"{name}: tokens to the end of the first hit / hits, medians over all {asked(name)} questions" for name in SETS)], rows)


def percentile(numbers, part):
    return round(float(np.percentile(numbers, part)))


def sessions_named(tools):
    names, rows = titles(), []
    for tool in tools:
        cells = []
        for name in SETS:
            answers = load(tool, name, "ask")
            good = [r for r in answers["questions"] if r["usable"]] if answers else []
            cells.append(f"{100 * sum(r['session_named'] for r in good) / len(good):.0f}%" if good else "–")
        if any(cell not in ("–", "0%") for cell in cells):
            rows.append([names[tool], *cells])
    table(["Tool", *SETS], rows)


def costs(tools):
    names, rows = titles(), []
    for tool in tools:
        cells, standing = [], None
        for name in SETS:
            answers = load(tool, name, "ask")
            if answers:
                tokens = [r["tokens"] for r in answers["questions"]]
                cells.append(f"{percentile(tokens, 50):,} / {percentile(tokens, 95):,}")
                standing = answers["standing"]
            else:
                cells.append("–")
        if standing:
            rows.append([names[tool], *cells, standing["tools"], f"{standing['definitions'] + standing['instructions']:,}"])
    table(["Tool", *(f"{name}: tokens an answer, median / p95 over all {asked(name)} questions" for name in SETS), "Tools", "Tokens in every session"], rows)


def silent(asked):
    """How often the tool says that it has nothing, and how often it shows something with a warning."""
    doubts = sum(row.get("doubtful", False) for row in asked)
    return f"{sum(row['empty'] for row in asked)} of {len(asked)}" + (f", {doubts} more with a warning" if doubts else "")


def nothing(tools):
    names, rows = titles(), []
    for tool in tools:
        row = [names[tool]]
        for name in SETS:
            answers = load(tool, name, "absent")
            if not answers:
                row.append("–")
                continue
            asked = answers["questions"]
            wrong = [r["tokens"] for r in asked if not r["empty"]]
            row.append(f"{silent(asked)}; else {percentile(wrong, 50) if wrong else 0:,} tokens")
        rows.append(row)
    table(["Tool", *SETS], rows)


def times(tools):
    names, rows = titles(), []
    for tool in tools:
        for name in SETS:
            timed, fresh = load(tool, name, "time"), load(tool, name, "fresh")
            if not timed:
                continue
            runs = timed["repeats"]
            middle = sorted(runs, key=lambda r: r["ms_median"])[len(runs) // 2]
            taken = fresh["repeats"] if fresh else []
            rows.append([names[tool], name, " / ".join(f"{r['ms_median']:.0f}" for r in runs), f"{middle['ms_p95']:.0f}",
                         " / ".join(f"{r['seconds']:,.0f}" for r in taken) or "–",
                         f"{taken[-1]['disk_mb']:,.0f}" if taken else "–",
                         f"{middle['idle_mb']:,}", f"{middle['answering_mb']:,}",
                         " / ".join(f"{r['load_before']:.0f}" for r in runs)])
    table(["Tool", "Set", "ms a question, median of 3 repeats", "ms p95", "Seconds to take in", "MB on disk",
           "MB memory 5 seconds later", "MB memory answering", "Load of the Mac"], rows)


def network(tools):
    names, rows = titles(), []
    for tool in tools:
        for name in SETS:
            fresh = load(tool, name, "fresh")
            if fresh:
                reached = [sorted({place for run in fresh["repeats"] for way in ("asked", "past_the_proxy") for place in run[f"{way}_{step}"]})
                           for step in ("storing", "searching")]
                rows.append([names[tool], name, *("no" if not places else "yes: " + ", ".join(places) for places in reached)])
    table(["Tool", "Set", "While storing", "While searching"], rows)


def main_table():
    names, rows = titles(), []
    for tool in MAIN:
        for name in SETS:
            answers = load(tool, name, "ask")
            if answers:
                other = load(tool, name, "absent")
                tokens = [r["tokens"] for r in answers["questions"]]
                rows.append([name, names[tool], share(values(tool, name, "found")), f"{percentile(tokens, 50):,}",
                             share(values(tool, name, "within:1000")), share(values(tool, name, "within:4000")),
                             share(values(tool, name, "open_within:4000")),
                             silent(other["questions"]) if other else "–"])
    print("Share of the questions whose evidence came back. With intervals, for whole hits, and for other settings: "
          "[TABLES.md](TABLES.md).\nThe shares are over the questions whose evidence can be checked, the median of the tokens is over all "
          "that were asked.\nOnly on funes-memory do the two differ: 235 and 240.")
    for name in SETS:
        print(f"\n**{name}**")
        table(["Tool", f"Default answer, of {asked(name, usable=True)}", f"Its tokens, median of {asked(name)}", "Its first 1,000 tokens", "Its first 4,000 tokens",
               "With hits opened, first 4,000", "Says that it has nothing, when it has nothing"],
              [row[1:] for row in rows if row[0] == name])


def times_table():
    """The short version for the README. "not measured" until `run.py time` and `run.py fresh` have been run."""
    names, rows, wait, middle = titles(), [], "not measured", statistics.median
    for tool in MAIN:
        asked = [load(tool, name, "time") for name in SETS]
        speed = [f"{middle(r['ms_median'] for r in a['repeats']):,.0f} / {middle(r['ms_p95'] for r in a['repeats']):,.0f}" if a else wait
                 for a in asked]
        rested = load(tool, "funes-memory", "rest")
        memory = [f"{middle(r['answering_mb'] for r in asked[0]['repeats']):,.0f}" if asked[0] else wait,
                  f"{rested['mb_after_minutes']['6']:,}" if rested else wait,
                  " / ".join(f"{rested['footprint_after_minutes'][minute]:,}" for minute in ("0", "6")) if rested else wait]
        fresh = load(tool, "sharegpt-en", "fresh")
        stored = [f"{middle(r[key] for r in fresh['repeats']):,.0f}" if fresh else wait for key in ("seconds", "disk_mb")]
        if tool.startswith("rg-"):
            stored, memory = ["–"] * 2, ["–"] * 3
        elif not fresh and tool in ("funes-text", "agentmemory-smart", "longhand-search"):
            stored = ["the same store"] * 2
            memory[1:] = ["the same program"] * 2
        rows.append([names[tool], *speed, *stored, *memory])
    table(["Tool", *(f"{name}: ms a question, median / p95" for name in SETS), "Seconds to take in sharegpt-en", "MB on disk for it",
           "MB resident while answering", "MB resident six minutes later", "MB footprint: after the questions / six minutes later"], rows)
    if any(load(tool, "sharegpt-en", "fresh") for tool in MAIN):
        network(MAIN)
    else:
        print("\nConnections to other computers: not measured")


def write():
    """Draws the charts, writes TABLES.md, and puts the main table and the times between their marks in README.md."""
    import contextlib
    import io

    import chart

    def printed(what):
        with contextlib.redirect_stdout(io.StringIO()) as out:
            what()
        return out.getvalue().strip()
    chart.main()
    (HERE / "TABLES.md").write_text("# All tables\n\nMade by `run.py report write` from [results/](results/). "
                                    "What they mean is in [README.md](README.md).\n\n" + printed(main) + "\n")
    readme = HERE / "README.md"
    text = readme.read_text()
    for mark, what in (("tables", main_table), ("times", times_table)):
        before, rest = text.split(f"<!-- {mark} -->")
        after = rest.split("<!-- end -->", 1)[1]
        text = f"{before}<!-- {mark} -->\n{printed(what)}\n\n<!-- end -->{after}"
    readme.write_text(text)


def main():
    budgets = ["500", "1000", "2000", "4000"]
    for tools, title in ((MAIN, "Main"), (OTHERS, "Other settings")):
        for name in SETS:
            print(f"\n### {title}: {name}\n\nFor the same tokens: one default call, its answer cut after the last whole hit that "
                  "fits. In brackets: Vixi Memory minus this tool, in points, with the 95% interval. ▲ Vixi Memory found more, "
                  "▼ it found less, no mark: no clear difference.")
            evidence(tools, name, [f"whole:{b}" for b in budgets], [f"Up to {b}" for b in budgets])
            print("\nOne default call, cut at the exact token, also in the middle of a hit. In brackets: Vixi Memory minus this tool, in points, "
                  "with the 95% interval. ▲ Vixi Memory found more, ▼ it found less, no mark: no clear difference.")
            evidence(tools, name, ["found", *(f"within:{b}" for b in budgets)], ["Whole answer", *(f"First {b}" for b in budgets)])
            print("\nSearch, then open hits in their order until 4,000 tokens are read:")
            evidence(tools, name, [f"open_within:{b}" for b in budgets], [f"First {b}" for b in budgets])
            print("\nThe stricter test, 200 characters in a row:")
            evidence(tools, name, ["found_200", "open_200"], ["One call", "With opening, first 4,000"])
    print("\n### How long the hits are\n\nAn answer whose first hit is longer than the limit counts as nothing found there.")
    lengths(MAIN + OTHERS)
    print("\n### The right session named\n\nIn one default call, by tools that show session ids. An agent could read on from there.")
    sessions_named(MAIN + OTHERS)
    print("\n### Tokens")
    costs(MAIN + OTHERS)
    print("\n### Questions about something else")
    nothing(MAIN + OTHERS)
    print("\n### Time, disk, memory")
    times(MAIN + OTHERS)
    print("\n### Connections to other computers\n\nWith the models already there and nothing cut off.")
    network(MAIN + OTHERS)
