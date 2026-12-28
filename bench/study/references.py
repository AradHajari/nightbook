"""Reference answers from the whole log, with the places that support them; their checks, decisions and labels.

usage: references.py run       for each project: GPT searches its log for all its questions at once, Claude checks every
                               answer and searches for what was not found, Gemini decides where the two disagree.
                               Waits where a login has no room, ends after two hours, and goes on when started again
       references.py finish    references.jsonl, dropped.jsonl, stress-references.jsonl and runs/references.json

A quote that is not in the log word for word does not count. No quote is written to the repository: a place is
{"place": message, "kind", "at": [from, to], "sha"}, and $STUDY/quotes.jsonl keeps the words.
"""
import collections, functools, hashlib, json, random, re, sys, time
from ask import Full, HERE, STUDY, ask, each, gemini, gpt, prompt, rows, sonnet, write

GROUP = {"person": "conversation", "agent": "conversation", "reasoning": "reasoning", "call": "tool text", "output": "tool text", "program": "tool text"}
STRESS = 150
# GPT's provider refused this project's request three times ("possible cybersecurity risk"). It was not worded differently to get around that.
# Addresses of computers on the internet are kept out of the repository. No question asks for one.
ADDRESS = re.compile(r"\b(?!(?:127|10|0)\.|192\.168\.)(?:\d{1,3}\.){3}\d{1,3}\b")
REFUSED = {"p58"}


@functools.lru_cache(maxsize=200)
def session(id): return {m["place"]: m for m in rows(STUDY / "logs/records" / id[:3] / f"{id}.jsonl")}


def find(place):
    """Where a quote stands, or None. White space may differ; a place that is a little off is put right."""
    quote, id = str(place.get("quote", "")), str(place.get("place", "")).strip("[]").split(" ")[0]
    if len(quote.strip()) < 2 or not re.fullmatch(r"p\d\ds\d\d:\d+", id) or not (STUDY / "logs/records" / id[:3] / f"{id[:6]}.jsonl").exists(): return None
    messages, at = session(id[:6]), int(id[7:])
    for text in dict.fromkeys((quote, quote.replace("\\n", "\n").replace('\\"', '"'))):
        pattern = re.compile(r"\s+".join(map(re.escape, text.split())))
        near = sorted(messages.values(), key=lambda m: abs(int(m["place"][7:]) - at)) if len(text) >= 20 else [messages[id]] if id in messages else []
        for m in near:
            if hit := pattern.search(m["text"]):
                return {"place": m["place"], "kind": m["kind"], "at": list(hit.span()), "sha": hashlib.sha256(hit[0].encode()).hexdigest()[:16], "quote": hit[0]}
    return None


def support(answer):
    """The alternatives whose every quote is in the log."""
    out = []
    for places in answer.get("support") or []:
        found = [find(p) for p in (places if isinstance(places, list) else [places]) if isinstance(p, dict)]
        if found and all(found) and found not in out: out.append(found)
    return out


def label(alternatives):
    alone = {GROUP[a[0]["kind"]] for a in alternatives if len({GROUP[p["kind"]] for p in a}) == 1}
    return "none" if not alternatives else "several together" if not alone else f"{alone.pop()} only" if len(alone) == 1 else "more than one"


def asked():
    """Every question that is answered, by project."""
    out = collections.defaultdict(list)
    for q in rows(HERE / "questions.jsonl") + rows(HERE / "stress.jsonl"):
        if "same_as" not in q: out[q["id"][:3]].append(q)
    return out


def complete(ids): return lambda a: None if isinstance(a, list) and all(isinstance(x, dict) for x in a) and {x.get("id") for x in a} >= ids else "ids are missing"


def folder(project): return STUDY / "logs/text" / project


def answers(project, questions):
    """The reference writer's answers, asked once more where no quote could be found in the log."""
    def once(step, some):
        listed = "\n".join(f"{q['id']}: {q['question']}" for q in some)
        found = ask(step, project, gpt, prompt("references", questions=listed), folder(project), check=complete({q["id"] for q in some})) or []
        return {a["id"]: a | {"support": support(a)} for a in found}
    first = once("references", questions)
    lost = [q for q in questions if q["id"] in first and first[q["id"]]["answerable"] and not first[q["id"]]["support"]]
    return first | (once("references-again", lost) if lost else {})


def shown(answer):
    """An answer as another model sees it."""
    if not answer["answerable"]: return "not answerable"
    return {"answer": answer["answer"], "support": [[{"place": p["place"], "quote": p["quote"]} for p in a] for a in answer["support"]]}


def checks(project, questions):
    first = answers(project, questions)
    items = [{"id": q["id"], "question": q["question"], "reference": shown(first[q["id"]])} for q in questions if q["id"] in first]
    if not items: return {}
    found = ask("checks", project, sonnet, prompt("checks", items=json.dumps(items, ensure_ascii=False, indent=1)), folder(project), check=complete({i["id"] for i in items})) or []
    out = {}
    for c in found:
        if c["id"] not in first: continue
        mine, weak = first[c["id"]], set(c.get("weak") or [])
        if c["agree"]:
            mine["support"] = [a for n, a in enumerate(mine["support"], 1) if n not in weak]
            out[c["id"]] = {"first": mine, "agree": bool(mine["support"]) or not mine["answerable"], "why": "no support is left"}
        else: out[c["id"]] = {"first": mine, "agree": False, "why": c.get("why"), "second": {"answerable": bool(c.get("answerable")), "answer": c.get("answer") or "", "support": support(c)}}
    return out


def decisions(project, questions):
    found, items, sides = checks(project, questions), [], {}
    for q in questions:
        c = found.get(q["id"])
        if not c or c["agree"]: continue
        two = [c["first"], c.get("second") or {"answerable": False, "answer": "", "support": []}]
        if random.Random(f"20261227 {q['id']}").random() < .5: two.reverse()
        sides[q["id"]] = dict(zip("AB", two))
        items.append({"id": q["id"], "question": q["question"], "A": shown(two[0]), "B": shown(two[1])})
    said = ask("decisions", project, gemini, prompt("decide", items=json.dumps(items, ensure_ascii=False, indent=1)), folder(project), check=complete(set(sides))) or [] if items else []
    return found, sides, {d["id"]: d for d in said}


def finish(project, questions):
    found, sides, said = decisions(project, questions)
    for q in questions:
        c, d = found.get(q["id"]), said.get(q["id"], {})
        if not c: yield q, None, "refused by the reference writer's provider" if project in REFUSED else "no check", []; continue
        both = [a for side in (c["first"], c.get("second") or {}) for a in side.get("support", [])]
        if c["agree"]: yield q, c["first"], "agreed", both; continue
        final = sides[q["id"]].get(d.get("right"))
        if not final: yield q, None, "unclear" if d else "no decision", both
        elif final["answerable"] and not final["support"]: yield q, None, "no exact place", both
        else: yield q, final, "decided for the " + ("first" if final is c["first"] else "second"), both


def main(step):
    projects = asked()
    if step == "run":
        def work(p):
            try: decisions(p, projects[p]); return True
            except Full: return False  # what is done is kept, and the rest goes on when there is room again
        # In random order, so that the projects done are a fair sample if the limits do not allow all.
        order, end = random.Random(20261227).sample(sorted(projects), len(projects)), time.time() + 6600
        while order and time.time() < end:
            order = [p for p, done in zip(order, each(work, order, 3)) if not done]
            print(time.strftime("%H:%M"), len(projects) - len(order), "projects through all three steps", flush=True)
            if order: time.sleep(300)
        return
    bare = lambda alternatives: [[{k: v for k, v in p.items() if k != "quote"} for p in a] for a in alternatives]
    kept, dropped, quotes = [], [], []
    for p in projects:
        for q, final, how, both in finish(p, projects[p]):
            if not final: dropped.append({"id": q["id"], "why": how, "label": label(both)}); continue
            kept.append({"id": q["id"], "answerable": final["answerable"], "answer": ADDRESS.sub("(an address, left out)", final["answer"]) if final["answerable"] else "", "label": label(final["support"]) if final["answerable"] else "not answerable",
                         "by": how, "support": bare(final["support"]) if final["answerable"] else []})
            quotes += [{"id": q["id"], **p} for a in final["support"] for p in a]
    main_set, others = [r for r in kept if r["id"][3] == "q"], [r for r in kept if r["id"][3] == "t"]
    stress = [r for r in others if r["label"] == "tool text only"]
    stress = sorted(random.Random(20261227).sample(stress, min(STRESS, len(stress))), key=lambda r: r["id"])
    write(HERE / "references.jsonl", main_set); write(HERE / "stress-references.jsonl", stress); write(HERE / "dropped.jsonl", dropped); write(STUDY / "quotes.jsonl", quotes)
    count = lambda items, key: dict(collections.Counter(r[key] for r in items).most_common())
    out = {"main": {"asked": len(rows(HERE / "questions.jsonl")), "same as another": sum("same_as" in q for q in rows(HERE / "questions.jsonl")), "answerable": sum(r["answerable"] for r in main_set),
                    "not answerable": sum(not r["answerable"] for r in main_set), "dropped": count([d for d in dropped if d["id"][3] == "q"], "why"), "labels": count(main_set, "label"), "decided": count(main_set, "by"),
                    "labels of the dropped": count([d for d in dropped if d["id"][3] == "q"], "label")},
           "stress": {"asked": len(rows(HERE / "stress.jsonl")), "labels": count(others, "label"), "dropped": count([d for d in dropped if d["id"][3] == "t"], "why"), "taken": len(stress)}}
    (HERE / "runs/references.json").write_text(json.dumps(out, indent=1) + "\n"); print(json.dumps(out, indent=1))


if __name__ == "__main__": main(sys.argv[1])
