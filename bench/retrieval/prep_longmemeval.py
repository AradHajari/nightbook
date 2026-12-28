"""LongMemEval-S as one file of sessions and one of questions. Session ids are hashed: the originals say which hold answers."""
from lab import *

def hashed(sid): return hashlib.sha1(("nightbook " + sid).encode()).hexdigest()[:12]

if __name__ == "__main__":
    seen, evidence, qs = {}, set(), []
    for q in json.load(open(H + "data/longmemeval/longmemeval_s_cleaned.json")):
        for sid, turns in zip(q["haystack_session_ids"], q["haystack_sessions"]):
            text = [(t["role"], t["content"]) for t in turns]
            if seen.setdefault(hashed(sid), text) != text: print("session differs between questions:", hashed(sid))
        turns = [(hashed(sid), i) for sid, s in zip(q["haystack_session_ids"], q["haystack_sessions"]) for i, t in enumerate(s) if t.get("has_answer")]
        qs.append({"id": q["question_id"], "kind": q["question_type"], "question": q["question"], "answer": str(q["answer"]),
                   "haystack": [hashed(s) for s in q["haystack_session_ids"]], "sessions": [hashed(s) for s in q["answer_session_ids"]],
                   "gold": [{"session_id": s, "message": i} for s, i in turns]})
    with open(L + "sets/longmemeval.jsonl", "w") as f:
        for sid in sorted(seen):
            for i, (role, text) in enumerate(seen[sid]):
                f.write(json.dumps({"s": sid, "m": i, "r": role, "say": text, "think": "", "calls": ""}, ensure_ascii=False) + "\n")
    with open(L + "sets/longmemeval-questions.jsonl", "w") as f:
        for q in qs: f.write(json.dumps(q, ensure_ascii=False) + "\n")
    print(len(seen), "sessions", sum(map(len, seen.values())), "messages", len(qs), "questions,", sum(not q["gold"] for q in qs), "without marked evidence")
