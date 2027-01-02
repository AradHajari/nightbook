"""The readers' answers: $STUDY/read/<reader>.jsonl, one line a question and condition.

usage: reader.py qwen | inkling PROJECT..   (one reader at a time: each takes 25 to 40 GB)

Same words in, same answer out: a prompt that two conditions share is read once. Runs go on where they stopped, and
wait while ~/nbc/timing.running says that another job needs the machine quiet.
"""
import hashlib, importlib, json, os, re, sys, time
from pathlib import Path

HERE = Path(__file__).parent
STUDY = Path(os.environ.get("STUDY", Path.home() / "dev/vixi-memory-study"))
QWEN = "mlx-community--Qwen4-35B-A3B-4bit-text/snapshots/a273992c21ffb7ce7fdfd67c360a6497d5bb364f"
INKLING = "lmstudio-community--Inkling-2-Mini-MLX-4bit/snapshots/af9152e595415dd13dce300f88fcadbc845fb659"
SPECIAL = re.compile(r"<\|[^|>]*\|>")
MOST, GROUP = 200, {"qwen": 64, "inkling": 32}


def rows(path): return [json.loads(line) for line in open(path)] if Path(path).exists() else []


def asked(projects):
    """Every prompt: (question id, condition, tokens of memory, prompt)."""
    form = (HERE / "prompts/reader.md").read_text()
    stress = {r["id"] for r in rows(HERE / "stress-references.jsonl")}  # those that were taken, once that is known
    for project in projects:
        question = {q["id"]: q["question"] for name in ("questions", "stress") for q in rows(HERE / f"{name}.jsonl") if q["id"].startswith(project) and "same_as" not in q and (q["id"][3] == "q" or q["id"] in stress)}
        fill = lambda id, memory: form.replace("{{question}}", question[id]).replace("{{memory}}", memory)
        for r in rows(STUDY / "packed" / f"{project}.jsonl"):
            if r["id"] in question: yield r["id"], r["condition"], r["tokens"], fill(r["id"], r["text"])
        for id in question: yield id, "none", 0, fill(id, "There is no memory.")


def words(tokenizer, prompt, **template):
    return tokenizer.apply_chat_template([{"role": "user", "content": prompt}], add_generation_prompt=True, **template)


def place(path): return str(Path.home() / ".cache/huggingface/hub" / f"models--{path}")


# Without a sampler both libraries take the likeliest token: temperature 0.
def qwen():
    from mlx_lm import batch_generate, load
    model, tokenizer = load(place(QWEN))
    def read(prompts):
        ids = [words(tokenizer, p, enable_thinking=False) for p in prompts]
        return [(text, len(i)) for text, i in zip(batch_generate(model, tokenizer, ids, max_tokens=MOST).texts, ids)]
    return read


def inkling():
    from mlx_vlm import batch_generate, load
    model, processor = load(place(INKLING))
    # The library would put the prompt into the chat form itself, but with its own amount of thinking. At the lowest amount
    # the model still thinks a little, so its turn is begun for it, with the answer.
    importlib.import_module("mlx_vlm.generate.ar").apply_chat_template = lambda processor, config, prompt, **_: prompt
    def read(prompts):
        full = [words(processor.tokenizer, p, reasoning_effort="none", tokenize=False) + "<|message_model|><|content_text|>" for p in prompts]
        texts = batch_generate(model, processor, prompts=full, max_tokens=MOST).texts
        return [(SPECIAL.sub("", t.split("<|content_text|>")[-1]), len(processor.tokenizer.encode(p, add_special_tokens=False))) for t, p in zip(texts, full)]
    return read


def main(name, projects):
    import mlx.core as mx
    mx.set_cache_limit(4 << 30)  # memory that is free again goes back to the computer
    out = STUDY / "read" / f"{name}.jsonl"; out.parent.mkdir(exist_ok=True)
    done = {(r["id"], r["condition"]) for r in rows(out)}
    known = {r["prompt"]: r for r in rows(out)}
    todo = [(*p, hashlib.sha256(p[3].encode()).hexdigest()[:16]) for p in asked(projects) if (p[0], p[1]) not in done]
    if not todo: return
    new = sorted({h: p for *_, p, h in todo if h not in known}.items(), key=lambda x: len(x[1]))
    read, start, quiet = {"qwen": qwen, "inkling": inkling}[name](), time.time(), Path.home() / "nbc/timing.running"
    with open(out, "a") as f:
        waiting = {}
        for id, condition, tokens, _, h in todo: waiting.setdefault(h, []).append((id, condition, tokens))
        def put(h, text, billed):
            for id, condition, tokens in waiting.pop(h): f.write(json.dumps({"id": id, "condition": condition, "tokens": tokens, "billed": billed, "prompt": h, "answer": text.strip()}, ensure_ascii=False) + "\n")
            f.flush()
        for h in [h for h in waiting if h in known]: put(h, known[h]["answer"], known[h]["billed"])
        for i in range(0, len(new), GROUP[name]):
            while quiet.exists(): time.sleep(20)
            part = new[i:i + GROUP[name]]
            for attempt in range(3):  # a failed call is repeated twice, then counts as wrong
                try: said = read([p for _, p in part]); break
                except Exception as e: print("failed:", type(e).__name__, str(e)[:200], flush=True); said = [("", 0)] * len(part)
            for (h, _), (text, billed) in zip(part, said): put(h, text, billed)
            print(time.strftime("%H:%M:%S"), name, i + len(part), "of", len(new), f"{(i + len(part)) / (time.time() - start):.1f} a second", flush=True)


if __name__ == "__main__": main(sys.argv[1], sys.argv[2:])
