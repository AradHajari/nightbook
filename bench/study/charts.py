"""The study's two charts, from runs/results.json: accuracy.svg and size.svg in charts/.

usage: charts.py [RESULTS FOLDER]
"""
import json, sys
from pathlib import Path

HERE = Path(__file__).parent
INK, SOFT, GRID, FONT = "#191919", "#666666", "#e4e4e4", "font-family='-apple-system, Segoe UI, Helvetica, Arial, sans-serif'"
READERS = {"qwen": ("Qwen4 35B-A3B", "#257de0"), "inkling": ("Inkling-2-Mini", "#f47230")}
NAMES = {"conversation": "Conversation", "full": "Everything", "balanced": "Everything, tools at most half", "failures": "Conversation + failures", "headers": "Conversation + headers", "none": "No memory"}


def text(x, y, words, size=13, fill=INK, anchor="start", weight=400): return f"<text x='{x:.1f}' y='{y:.1f}' font-size='{size}' fill='{fill}' text-anchor='{anchor}' font-weight='{weight}'>{words}</text>"


def page(width, height, title, below, parts): return f"<svg xmlns='http://www.w3.org/2000/svg' viewBox='0 0 {width} {height}' {FONT} role='img' aria-label='{title}'><rect width='100%' height='100%' fill='#ffffff'/>" + text(24, 32, title, 16, weight=600) + text(24, 53, below, 13, SOFT) + "".join(parts) + "</svg>\n"


def accuracy(results):
    left, right, top, row = 250, 660, 112, 46
    found = {r: results["readers"][r]["answerable"] for r in READERS if results["readers"].get(r, {}).get("answerable")}
    most = max(a["interval"][1] for f in found.values() for a in f["accuracy"].values()); end = int(-(-most // 10) * 10)
    x = lambda v: left + (right - left) * v / end
    bottom, out = top + row * len(NAMES), []
    for v in range(0, end + 1, 10 if end <= 60 else 20): out += [f"<line x1='{x(v):.1f}' x2='{x(v):.1f}' y1='{top - 8}' y2='{bottom - 8}' stroke='{GRID}'/>", text(x(v), bottom + 12, f"{v}%", 12, SOFT, "middle")]
    for n, reader in enumerate(found):
        name, colour = READERS[reader]
        out += [mark(n, 30 + n * 170, 80, colour), text(42 + n * 170, 84.5, name, 13)]
    for k, (condition, name) in enumerate(NAMES.items()):
        y = top + row * k + 14
        out.append(text(left - 16, y + 4.5, name, 13, anchor="end", weight=600 if condition == "conversation" else 400))
        for n, reader in enumerate(found):
            a, colour = found[reader]["accuracy"][condition], READERS[reader][1]
            at = y + (n - (len(found) - 1) / 2) * 16; low, high = a["interval"]
            out += [f"<line x1='{x(low):.1f}' x2='{x(high):.1f}' y1='{at}' y2='{at}' stroke='{colour}' stroke-width='2' stroke-linecap='round'/>", mark(n, x(a["percent"]), at, colour), text(right + 14, at + 4, f"{a['percent']:.1f}%", 12, SOFT)]
    f = next(iter(found.values()))
    return page(740, bottom + 30, "Questions answered correctly from 1,000 tokens of memory", f"{f['questions']:,} answerable questions, {f['projects']} projects. Lines are 95% intervals, by project.", out)


def mark(n, x, y, colour):
    if n == 0: return f"<circle cx='{x:.1f}' cy='{y}' r='5.5' fill='{colour}' stroke='#ffffff' stroke-width='2'/>"
    return f"<rect x='{x - 4.8:.1f}' y='{y - 4.8}' width='9.6' height='9.6' fill='{colour}' stroke='#ffffff' stroke-width='2'/>"


def size(results):
    left, right, top, row = 250, 620, 84, 38
    rows = {"Conversation": "conversation", "Conversation + headers": "headers", "Conversation + failures": "failures", "Everything": "full"}
    most, out = results["size"]["full"], []
    for k, (name, key) in enumerate(rows.items()):
        bytes_, y = results["size"][key], top + row * k
        wide = max(3, (right - left) * bytes_ / most); r = min(4, wide / 2)
        out += [text(left - 16, y + 14.5, name, 13, anchor="end", weight=600 if key == "conversation" else 400),
                f"<path d='M{left} {y}h{wide - r:.1f}a{r} {r} 0 0 1 {r} {r}v{20 - 2 * r}a{r} {r} 0 0 1 -{r} {r}h-{wide - r:.1f}z' fill='#257de0'/>",
                text(left + wide + 8, y + 14.5, f"{bytes_ / 1e6:,.0f} MB" + ("" if key == "full" else f", {bytes_ / most * 100:.1f}%"), 12, SOFT)]
    out.append(f"<line x1='{left}' x2='{left}' y1='{top - 8}' y2='{top + row * len(rows) - 10}' stroke='#9c9c9c'/>")
    return page(740, top + row * len(rows) + 6, "Size of the memory on disk", f"Database, word index and vectors of {len(results['projects'])} projects, compacted.", out)


if __name__ == "__main__":
    source, folder = (Path(sys.argv[1]), Path(sys.argv[2])) if len(sys.argv) > 2 else (HERE / "runs/results.json", HERE / "charts")
    found = json.loads(source.read_text()); results = found["24:00 UTC"]; everything = found["size of all indexed"]; folder.mkdir(exist_ok=True)
    (folder / "accuracy.svg").write_text(accuracy(results)); (folder / "size.svg").write_text(size(everything))
