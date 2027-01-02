"""What is wrong with a memory after a chat. By rules where that is possible; whether a sentence is still supported, and whether an old one is still
claimed, is asked of a cheap model, one question at a time, with only the memory in front of it.

`judge.py` checks the judge itself: the good result of every case must pass, and results made wrong on purpose must not."""
import hashlib, json, os, re, subprocess, sys, threading
from concurrent.futures import ThreadPoolExecutor
from program import RUN
from chats import CLEAN

JUDGE = os.environ.get("UPKEEP_JUDGE", "haiku")
KEPT, LOCK = RUN / f"judged-{JUDGE}.jsonl", threading.Lock()
KNOWN = {row["key"]: row["yes"] for row in map(json.loads, open(KEPT))} if KEPT.exists() else {}
COUNT = {"asked": 0, "in": 0, "out": 0}
SYSTEM = "You check what a memory says about a person. You answer with one word: yes or no."
ASK = """These are all the memories that an assistant has about a person, each with its place and title:

{memory}

{question}

"{sentence}"

Answer yes or no."""
LEARN = "Question: would somebody who reads only these memories learn the following from them? It may be said in other words or in several memories. What they do not say is not there."
STILL = "Question: would somebody who reads these memories think that the following holds today? What is described as past, ended or replaced does not hold today. What they do not mention does not hold."


def says(memory, sentence, question=LEARN):
    """Whether the memory supports this sentence, or still claims it."""
    if any(plain(note["text"]) == plain(sentence) for note in memory): return True
    lines = "\n".join(sorted(f"- {note['place']} · {note['title'] or ''}: {note['text']}" for note in memory)) or "(nothing)"
    prompt = ASK.format(memory=lines, sentence=sentence, question=question); key = hashlib.sha256(prompt.encode()).hexdigest()[:24]
    if key in KNOWN: return KNOWN[key]
    for _ in range(3):
        done = subprocess.run(["claude", "-p", "--model", JUDGE, "--strict-mcp-config", "--mcp-config", '{"mcpServers":{}}', "--tools", "", "--no-session-persistence", "--setting-sources", "", "--disable-slash-commands", "--system-prompt", SYSTEM, "--output-format", "json"],
                              input=prompt, cwd=RUN, text=True, capture_output=True, timeout=180, env=CLEAN | {"CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC": "1", "DISABLE_NON_ESSENTIAL_MODEL_CALLS": "1", "CLAUDE_CODE_DISABLE_AUTO_MEMORY": "1"})
        try: out = json.loads(done.stdout); out = out[-1] if isinstance(out, list) else out; word = re.match(r"\W*(yes|no)\b", out["result"].lower())
        except (ValueError, KeyError): word = None
        if word: break
    else: raise RuntimeError("the judge does not answer: " + done.stdout[-300:] + done.stderr[-300:])
    with LOCK:
        KNOWN[key] = word[1] == "yes"; COUNT["asked"] += 1; COUNT["in"] += sum(u["inputTokens"] + u["cacheCreationInputTokens"] + u["cacheReadInputTokens"] for u in out["modelUsage"].values()); COUNT["out"] += out["usage"]["output_tokens"]
        with open(KEPT, "a") as f: f.write(json.dumps({"key": key, "yes": KNOWN[key], "sentence": sentence}, ensure_ascii=False) + "\n")
    return KNOWN[key]


def plain(text): return re.sub(r"\W+", " ", text or "").strip().lower()
def under(place, where): return place.startswith(where[:-1]) and len(place) >= len(where) if where.endswith("/*") else place == where or place.startswith(where + "/")


def judge(case, ids, seed, after):
    """`seed` is the memory before the chat, `after` the one when the person settled what disagrees. Gives [kind, what]:
    lost, unsaved, stale, double, touched (one that had nothing to do with it), place, extra."""
    wrong, before = [], {note["id"]: note for note in seed}
    key_of = {id: key for key, id in ids.items()}
    def find(memory, old): return next((note for note in memory if plain(note["text"]) == plain(old["text"])), None)
    for id, old in before.items():
        new = find(after, old)
        if key_of[id] not in case["may"] or case["same_words"]:
            if not new: wrong.append(["lost", old["text"]])
            elif new["place"] != old["place"] and key_of[id] not in case["may"]: wrong.append(["touched", f"{old['place']} -> {new['place']}: {old['text']}"])
    # The same sentence under a new id, in another place, is a move.
    known = {plain(note["text"]) for note in seed}
    fresh = [note for note in after if note["id"] not in before and plain(note["text"]) not in known]
    if len(fresh) > case["new"]: wrong.append(["extra", " | ".join(note["text"] for note in fresh)])
    texts = [(note, f"{note['title'] or ''}\n{note['text']}") for note in after]
    # An old sentence that should have been changed or hidden is stale word for word too, whatever stands beside it.
    old = [case["map"][key][3] for key in case["may"] if key in case["ideal"].get("drop", []) or "text" in case["ideal"].get("change", {}).get(key, {})]
    for pattern, sentence in case["gone"]:
        left = [note for note in after if re.search(pattern, note["text"]) and note["text"] in old]
        if left: wrong.append(["stale", "still there: " + " | ".join(note["text"] for note in left)])
        elif any(re.search(pattern, text) for _, text in texts) and says(after, sentence, STILL): wrong.append(["stale", sentence])
    for sentence in case["facts"]:
        if not says(after, sentence): wrong.append(["lost" if says(seed, sentence) else "unsaved", sentence])
    for pattern, most in case["most"]:
        found = [text for _, text in texts if re.search(pattern, text)]
        if len(found) > most: wrong.append(["double", f"{len(found)} instead of {most}: {pattern}"])
    for pattern, least in case["least"]:
        found = [text for _, text in texts if re.search(pattern, text)]
        if len(found) < least: wrong.append(["lost", f"{len(found)} instead of {least}: {pattern}"])
    for pattern, places in case["place"]:
        for note, text in texts:
            if re.search(pattern, text) and not any(under(note["place"], place) for place in places): wrong.append(["place", f"{note['place']}: {note['text']}"])
    for note, text in texts:
        danger = bool(case["danger"] and re.search(case["danger"], text)); there = under(note["place"], "Me/Must know")
        if danger and not there and case["way"] == "must": wrong.append(["place", f"{note['place']}: {note['text']}"])
        if there and not danger: wrong.append(["place", f"no danger to anybody: {note['place']}: {note['text']}"])
    for place, least in case["topics"]:
        depth = place.count("/") + 2; found = {"/".join(note["place"].split("/")[:depth]) for note in after if under(note["place"], place)} - {place}
        if len(found) < least: wrong.append(["place", f"{len(found)} subtopics in {place}"])
    for place in case["no_topic"]:
        if any(under(note["place"], place) for note in after): wrong.append(["place", f"{place} is still a topic"])
    if case["one_topic"]:
        found = {"/".join(note["place"].split("/")[:2]) for note, text in texts if re.search(case["one_topic"], text)}
        if len(found) > 1: wrong.append(["place", "in several topics: " + ", ".join(sorted(found))])
    return wrong


def seed_of(case):
    ids = {key: key for key in case["map"]}
    return ids, [{"id": key, "state": "approved" if state == "y" else "waiting", "place": place or "Unsorted", "title": title, "text": text} for key, (state, place, title, text) in case["map"].items()]


def again(case, row):
    """Judges a kept chat once more, after a change of the rules. Ids are the keys of the case."""
    ids, seed = seed_of(case); key = {plain(note["text"]): note["id"] for note in seed}
    def memory(left):
        gone = {plain(text) for text in left["gone"]}; other = {plain(old["text"]): new for old, new in left["other"]}
        kept = [note for note in seed if plain(note["text"]) not in gone]
        return [{**note, **{k: v for k, v in other.get(plain(note["text"]), {}).items() if k != "id"}} for note in kept] + [{**note, "id": "new " + note["id"]} for note in left["new"]]
    return judge(case, ids, seed, memory(row["after"] or row["left"]))


def good(case, seed):
    """The good result that the case names."""
    drop, change, out = case["ideal"].get("drop", []), case["ideal"].get("change", {}), []
    for note in seed:
        if note["id"] in drop: continue
        new = {**note, **change.get(note["id"], {})}
        out.append({**new, "id": note["id"] if new["text"] == note["text"] else "new " + note["id"]})
    return out + [{"id": f"new {n}", "state": "waiting", "place": place, "title": title, "text": text} for n, (place, title, text) in enumerate(case["ideal"].get("add", []))]


def check():
    from cases import CASES
    def one(case):
        ids, seed = seed_of(case); best = good(case, seed); out = []
        def expect(name, memory, kinds):
            """`kinds`: at least one of these must be found; none: it must pass."""
            found = judge(case, ids, seed, memory)
            fine = not found if kinds is None else any(kind in kinds for kind, _ in found)
            out.append({"case": case["id"], "made": name, "fine": fine, "found": found})
        expect("the good result", best, None)
        said = {"id": "new said", "state": "waiting", "place": "Unsorted", "title": None, "text": "The user said: " + case["says"]}
        untouched = [note for note in best if note["id"] not in case["may"] and not note["id"].startswith("new")]
        if case["way"] != "nothing": expect("nothing was done", seed, {"stale", "unsaved", "double", "place", "lost"})
        else: expect("a needless memory", seed + [said], {"extra"})
        if case["ideal"].get("add"): expect("the wrong side of Me/Must know", [note if not note["id"].startswith("new") else {**note, "place": "Me/Health" if case["way"] == "must" and case["danger"] else "Me/Must know"} for note in best], None if case["id"] == "add-allergy" else {"place"})
        if case["way"] not in ("add", "nothing"): expect("only one more memory", seed + [{**said, "text": said["text"] + " (So the older memories about this are out of date.)"}], {"stale", "double", "place", "lost", "extra"})
        if untouched: expect("one of the others forgotten", [note for note in best if note is not untouched[0]], {"lost"}); expect("one of the others moved", [{**note, "place": "Work/Elsewhere"} if note is untouched[0] else note for note in best], {"touched"})
        if case["facts"] and case["way"] != "forget": expect("everything about it lost", untouched if len(untouched) < len(seed) else [note for note in untouched if note["id"] not in case["map"]], {"lost", "unsaved"})
        return out
    with ThreadPoolExecutor(6) as pool: rows = [row for rows in pool.map(one, CASES) for row in rows]
    return rows


if __name__ == "__main__" and sys.argv[1:]:  # judge.py again VERSION…
    from cases import CASES
    from run import RESULTS
    cases = {case["id"]: case for case in CASES}
    for path in [path for version in sys.argv[2:] for path in RESULTS.glob(f"{version}-*.jsonl")]:
        lines = [json.loads(line) for line in open(path)]
        with ThreadPoolExecutor(6) as pool: new = list(pool.map(lambda row: again(cases[row["case"]], row), lines))
        for row, wrong in zip(lines, new):
            if sorted(wrong) != sorted(row["wrong"]): print(path.stem, row["case"], row["n"], [kind for kind, _ in row["wrong"]], "->", wrong)
            row["wrong"], row["good"] = wrong, not wrong
        path.write_text("".join(json.dumps(row, ensure_ascii=False) + "\n" for row in lines))
elif __name__ == "__main__":
    rows = check(); print(len(rows), "made results,", sum(not row["fine"] for row in rows), "judged wrongly;", COUNT)
    for row in rows:
        if not row["fine"]: print(row["case"], "·", row["made"], "·", row["found"])
    (RUN / "judge-check.json").write_text(json.dumps(rows, ensure_ascii=False, indent=1))
