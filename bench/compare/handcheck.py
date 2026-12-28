"""Shows cases for checking the test for evidence by eye: `handcheck.py TOOL [SEED] [open]` prints 30, ten of each set, half
of them misses where there are enough; `open` looks at the answer with the opened hits, up to 4,000 tokens. For a hit: the words that matched, as they stand in the gold message. For a miss: the
longest stretch that the answer and a gold message do share. Prints session text, so nothing here is saved."""
import json
import random
import re
import sys

import transcripts
from harness import DATA, ROOT, first_tokens, plain
from run import OPEN, SETS, evidence


def shared(gold, text):
    """The longest stretch of gold's letters that stands in text."""
    best, at, length = "", 0, 1
    while at + length <= len(gold):
        if gold[at:at + length] in text:
            best, length = gold[at:at + length], length + 1
        else:
            at += 1
    return best


def original(message, letters):
    """The stretch of the message that these letters come from."""
    places = [at for at, c in enumerate(message) if c.isalnum()]
    flat = plain(message)
    at = flat.find(letters)
    if at < 0 or at + len(letters) > len(places):
        return letters
    return re.sub(r"\s+", " ", message[places[at]:places[at + len(letters) - 1] + 1])


def main(tool, seed=1, what=""):
    pick = random.Random(int(seed))
    for name in SETS:
        path = ROOT / "raw" / f"{tool}.{name}.jsonl"
        if not path.exists():
            continue
        lines = list(map(json.loads, open(path)))
        answers = {line["id"]: line["text"] for line in lines}
        if what == "open":
            answers = {line["id"]: first_tokens("\n".join([line["text"], *line["opened"]]), OPEN) for line in lines}
        questions = {q["id"]: q for q in transcripts.questions(DATA, name)}
        messages = {(s, n): transcripts.text_of(m.get("content"))
                    for s, found, _, _ in transcripts.sessions(DATA, name) for n, m in enumerate(found)}
        test = evidence(name)
        usable = [key for key in answers if test.usable(key)]
        hits = [key for key in usable if test.found(key, answers[key])]
        misses = [key for key in usable if key not in set(hits)]
        some = pick.sample(misses, min(5, len(misses)))
        some += pick.sample(hits, min(10 - len(some), len(hits)))
        for key in some:
            text = plain(answers[key])
            golds = [messages[g["session_id"], g["message"]] for g in questions[key]["gold"]]
            best = max(((shared(plain(gold), text), gold) for gold in golds), key=lambda pair: len(pair[0]))
            print(f"{'HIT ' if key in hits else 'MISS'} {name[:5]} {key} ({len(best[0])} of {len(plain(best[1]))}) "
                  f"Q: {questions[key]['question'][:130]}\n     = {original(best[1], best[0])[:170]}")


if __name__ == "__main__":
    main(*sys.argv[1:])
