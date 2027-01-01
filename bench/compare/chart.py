"""One line chart for each set: evidence found against the tokens an agent reads. `run.py report write` draws them."""
import matplotlib

matplotlib.use("Agg")
import matplotlib.pyplot as plt  # noqa: E402
import numpy as np  # noqa: E402
from matplotlib.lines import Line2D  # noqa: E402

from report import HERE, SETS, load, values  # noqa: E402

BUDGETS = [500, 1000, 2000, 4000]
# One colour for each tool; a second way to ask the same tool is dashed.
LINES = [("vixi-memory", "Vixi Memory", "#257de0", "-"), ("vixi-memory-4000", "Vixi Memory, asked for 4,000", "#257de0", "--"),
         ("funes", "Funes", "#f47230", "-"), ("funes-text", "Funes, text only", "#f47230", "--"),
         ("mempalace", "MemPalace", "#00b894", "-"),
         ("agentmemory", "agentmemory", "#f2a600", "-"), ("agentmemory-smart", "agentmemory, smart", "#f2a600", "--"),
         ("ai-memory", "ai-memory", "#ee7fac", "-"),
         ("longhand-search", "Longhand, search", "#6a4ce2", "-"), ("longhand", "Longhand", "#6a4ce2", "--"),
         ("rg-best", "ripgrep, most words", "#666666", "-"), ("rg-newest", "ripgrep, newest", "#666666", "--")]
INK, QUIET, GRID = "#191919", "#666666", "#e4e4e4"


def share(tool, name, field):
    found = [value for _, value in values(tool, name, field).values()]
    return 100 * sum(found) / len(found)


def apart(heights, least):
    """Moves labels up and down until each has its room, in their order."""
    order = sorted(range(len(heights)), key=lambda at: heights[at])
    placed = [heights[at] for at in order]
    for _ in range(500):
        for at in range(len(placed) - 1):
            short = least - (placed[at + 1] - placed[at])
            if short > 0:
                placed[at] -= short / 2
                placed[at + 1] += short / 2
        lift = max(0, -placed[0])
        placed = [height + lift for height in placed]
    out = [0.0] * len(heights)
    for at, height in zip(order, placed):
        out[at] = height
    return out


def draw(name):
    figure, plot = plt.subplots(figsize=(10, 6), dpi=160)
    figure.patch.set_facecolor("#ffffff")
    ends = []
    for tool, title, colour, dash in LINES:
        answers = load(tool, name, "ask")
        if not answers:
            continue
        heights = [share(tool, name, f"whole:{budget}") for budget in BUDGETS]
        usual, whole = float(np.median([row["tokens"] for row in answers["questions"]])), share(tool, name, "found")
        style = dict(color=colour, linestyle=dash, linewidth=2, solid_capstyle="round", zorder=3)
        plot.plot(BUDGETS, heights, **style)
        plot.plot([usual], [whole], "o", color=colour, markersize=9, markeredgecolor="#ffffff", markeredgewidth=2, zorder=5)
        ends.append((title, heights[-1], colour, dash))
    top = max(6200, plot.get_xlim()[1])
    for (title, height, colour, dash), at in zip(ends, apart([end[1] for end in ends], 4.6)):
        plot.plot([4000, top * 1.02], [height, at], color="#bdbdbd", linewidth=0.8, zorder=1, clip_on=False)
        plot.plot([top * 1.025, top * 1.06], [at, at], color=colour, linestyle=dash, linewidth=2, clip_on=False)
        plot.text(top * 1.07, at, f"{title}  {height:.0f}%", va="center", fontsize=10, color=INK, clip_on=False)
    plot.set_xlim(0, top)
    plot.set_ylim(-1, 101)
    plot.set_xticks([500, 1000, 2000, 4000, 6000], ["500", "1,000", "2,000", "4,000", "6,000"])
    plot.set_yticks(range(0, 101, 20), [f"{at}%" for at in range(0, 101, 20)])
    plot.grid(axis="y", color=GRID, linewidth=1)
    plot.set_axisbelow(True)
    for side in plot.spines.values():
        side.set_visible(False)
    plot.tick_params(length=0, colors=QUIET, labelsize=10)
    plot.set_xlabel("Tokens of the answer that are read, cut at whole hits", color=QUIET, fontsize=10)
    used = len(values("vixi-memory", name, "found"))
    figure.text(0.06, 0.955, f"Evidence found for the same tokens: {name}", fontsize=14, color=INK, weight="bold")
    figure.text(0.06, 0.915, f"Share of {used} questions. One call to each tool's search. Labels: share at 4,000 tokens.",
                fontsize=10, color=QUIET)
    plot.legend([Line2D([], [], marker="o", color="none", markerfacecolor=QUIET, markeredgecolor="#ffffff", markersize=9)],
                ["The whole default answer, at its median length"], loc="upper left", bbox_to_anchor=(-0.01, 1.07),
                frameon=False, fontsize=10, labelcolor=QUIET, handletextpad=0.2)
    figure.subplots_adjust(left=0.06, right=0.68, top=0.84, bottom=0.1)
    (HERE / "charts").mkdir(exist_ok=True)
    figure.savefig(HERE / "charts" / f"{name}.png", facecolor="#ffffff")
    plt.close(figure)


def main():
    for name in SETS:
        draw(name)
