"""Question 7: without the models, how much of a question must a message have before we call it relevant?

As the program does it: SQLite's word index over whole messages, the first 24 of a question, and for each the share of the
question's words it has, a rare word counting more. Asked: the set's own questions, the same with their sessions left out
("removed"), and questions of another set in the same language ("foreign").
"""
import sqlite3
from concurrent.futures import ProcessPoolExecutor
from store import *
from q5_gate import FOREIGN, SETS, NAME, own
from q6_longmemeval import asked, sessions

EMPTY = set("""a about an and any are as at be been but by can could did do does for from had has have how i if in into is it its me my
no not of on or our should so than that the their them then there these they this to use us was we were what when where which who
why will with would you your""".split())
BARS = (0, .05, .075, .1, .125, .15, .2, .25, .3, .35, .4, .5, .6)
TINY = "3 sessions"

def terms(text):
    """The different words of a question; Chinese and Japanese as pairs of characters. As src/text.rs."""
    out = []
    for x in TOK.findall(text.lower()): out += ([x[i:i + 2] for i in range(len(x) - 1)] or [x]) if RUN.fullmatch(x) else [x]
    return list(dict.fromkeys(out))

def index(texts):
    db = sqlite3.connect(":memory:")
    db.execute("CREATE VIRTUAL TABLE words USING fts5(text, tokenize='porter unicode61 remove_diacritics 2')")
    pairs = lambda run: " " + " ".join([run[0][i:i + 2] for i in range(len(run[0]) - 1)] or [run[0]]) + " "
    db.executemany("INSERT INTO words(rowid,text) VALUES(?,?)", ((i, RUN.sub(pairs, t)) for i, t in enumerate(texts)))
    return db

# How much a word counts: a constant plus its rarity ln(1 + N / (n + 1)), for the n of N messages that have it, to a power;
# whether the list of empty words is left out; and how much of its weight a pair of Chinese or Japanese characters adds to what is asked for.
WAYS = {"rarity, without empty English words": (0, 1, True, 1), "rarity": (0, 1, False, 1), "rarity squared": (0, 2, False, .4),
        "rarity plus a half, squared": (.5, 2, False, .4), "rarity plus one, squared": (1, 2, False, .4), "rarity plus two, squared": (2, 2, False, .4),
        "rarity plus one, squared, without empty English words": (1, 2, True, .4)}
CHOSEN = "rarity plus one, squared"

def ask(db, total, question, having):
    """The first messages by their words, and for every way of counting the share of the question each has."""
    words = terms(question)
    for w in words:
        if w not in having: having[w] = {i for i, in db.execute("SELECT rowid FROM words WHERE words MATCH ?", [f'"{w}"'])}
    top = [i for i, in db.execute("SELECT rowid FROM words WHERE words MATCH ? ORDER BY rank LIMIT 100", [" OR ".join(f'"{w}"' for w in words)])]
    has = np.array([[i in having[w] for i in top] for w in words], float).reshape(len(words), len(top)); share = []
    for plus, power, empty, pair in WAYS.values():
        weight = np.array([0 if empty and w in EMPTY else (plus + np.log(1 + total / (len(having[w]) + 1))) ** power for w in words])
        share.append(weight @ has / max(weight @ [pair if RUN.match(w) else 1 for w in words], 1e-9))
    return top, np.array(share)

def rows(kind, q, msgs, db, name, having):
    top, share = ask(db, len(msgs), q["question"], having); out = []
    g = gold(q) if kind != "foreign" else set(); hidden = {s for s, _ in g}
    keys = [(msgs[i]["s"], msgs[i]["m"]) for i in top]
    for kind in ("answerable", "removed") if kind == "own" else (kind,):
        keep = [j for j, k in enumerate(keys) if kind != "removed" or k[0] not in hidden]
        out.append({"set": name, "kind": kind, "question": q["question"],
                    "gold": [keys[j] in g for j in keep], "share": share[:, keep]})
    return out

def run(name):
    out = []
    if name in (NAME, TINY):  # small memories: 100 questions, each with its own 50 sessions, or 3 of them
        by, msgs = sessions(), prose(NAME); other = [q for n in FOREIGN[NAME] for q in questions(n)[:100]]
        for at, q in enumerate(asked()[::5] + asked(False)):
            some = q["haystack"] if name == NAME else (q["sessions"] + q["haystack"])[:3]
            mine = [msgs[i] for s in dict.fromkeys(some) for i in by[s]]; having = {}; db = index([m["say"] for m in mine])
            out += rows("own" if q["gold"] else "no answer", q, mine, db, name, having) + [r for f in other[at::130] for r in rows("foreign", f, mine, db, name, having)]
        return out
    msgs = prose(name); having = {}; db = index([m["say"] for m in msgs])
    for q in own(name): out += rows("own", q, msgs, db, name, having)
    for f in FOREIGN[name]:
        for q in questions(f)[:100]: out += rows("foreign", q, msgs, db, name, having)
    return out

def at_bar(rs, way, bar):
    """Answers in the first 8 and in all of what is left of the first 24; and how many questions of each kind get anything at all."""
    kept = [[g for g, s in list(zip(r["gold"], r["share"][way]))[:24] if s > 0 and s >= bar] for r in rs]
    of = lambda kind: [k for r, k in zip(rs, kept) if r["kind"] == kind]
    mean = lambda x: float(np.mean(x)) if len(x) else np.nan
    mine = of("answerable")
    return [mean([any(k[:8]) for k in mine]), mean([any(k) for k in mine]), *(mean([bool(k) for k in of(kind)]) for kind in ("removed", "foreign"))]

if __name__ == "__main__":
    names = [*SETS, TINY]
    with ProcessPoolExecutor(5) as ex: res = dict(zip(names, ex.map(run, names)))
    print({n: {k: sum(r["kind"] == k for r in rs) for k in ("answerable", "removed", "foreign", "no answer")} for n, rs in res.items()})
    print("\nanswer in the first 8/in all that is left/removed questions let through/foreign questions let through")
    for way, label in enumerate(WAYS):
        print(f"\n### {label}\n\n| bar | " + " | ".join(res) + " | mean |\n|" + "---|" * (len(res) + 2))
        for bar in BARS:
            v = np.array([at_bar(rs, way, bar) for rs in res.values()])
            print(f"| {bar} | " + " | ".join("/".join("-" if np.isnan(x) else f"{x:.2f}" for x in c) for c in [*v, np.nanmean(v, 0)]) + " |")

    print(f"\n### the order of the first 8, with {CHOSEN}, bar 0.2: hit@8/MRR\n\n| order | " + " | ".join(res) + " |\n|" + "---|" * (len(res) + 1))
    way = list(WAYS).index(CHOSEN)
    for label, by_share in (("BM25", False), ("share of the question", True)):
        cell = []
        for rs in res.values():
            ranks = []
            for r in (r for r in rs if r["kind"] == "answerable"):
                left = [(s, g) for g, s in list(zip(r["gold"], r["share"][way]))[:24] if s >= .2]
                if by_share: left.sort(key=lambda x: -x[0])
                ranks.append(next((1 / i for i, (_, g) in enumerate(left[:8], 1) if g), 0))
            cell.append(f"{np.mean([x > 0 for x in ranks]):.2f}/{np.mean(ranks):.3f}")
        print(f"| {label} | " + " | ".join(cell) + " |")

    print("\n### two bars, with the same rule: nothing below 0.2, and a weak match when the best is below 0.4\n\nshare of questions that get nothing/a weak match/a plain answer\n\n| questions | " + " | ".join(res) + " |\n|" + "---|" * (len(res) + 1))
    for kind in ("answer found", "removed", "foreign", "no answer"):
        cell = []
        for rs in res.values():
            best = [max(r["share"][way][:24], default=0) for r in rs if (r["kind"] == "answerable" and any(r["gold"][:24]) if kind == "answer found" else r["kind"] == kind)]
            cell.append("/".join(f"{np.mean([a <= b < c for b in best]):.2f}" for a, c in ((-1, .2), (.2, .4), (.4, 99))) if best else "-")
        print(f"| {kind} | " + " | ".join(cell) + " |")
