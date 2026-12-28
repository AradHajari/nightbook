"""Question 8: is there a cheaper way to the second model's scores?

Every setting reads the same 24 passages of the same questions, in turn, so that other work on the computer slows all of
them alike. usage: q8_speed.py make | q8_speed.py time ROUNDS [setting…] | q8_speed.py read ROUNDS | q8_speed.py rank [setting…]"""
import sys
from concurrent.futures import ThreadPoolExecutor
import onnxruntime as ort
from huggingface_hub import hf_hub_download
from tokenizers import Tokenizer
from program import *

FILES = {"as published": hf_hub_download(HS, "onnx/model.onnx"), **{n: L + f"onnx/{n}.onnx" for n in ("int8", "int8 by channel", "8 bits, blocks", "4 bits, blocks", "fp16")}}
BASE = {"file": "as published", "threads": 4, "group": 8, "most": 512}
WAYS = {"as shipped": {}, **{f"groups of {n}": {"group": n} for n in (1, 2, 4, 12, 24)}, **{f"{n} threads": {"threads": n} for n in (2, 3, 6, 8)},
        **{f"at most {n} tokens": {"most": n} for n in (384, 256, 192)}, "sleep": {"spin": "0"},
        **{n: {"file": n} for n in FILES if n != "as published"},
        "one at a time, sleep": {"group": 1, "spin": "0"}, "groups of 2, sleep": {"group": 2, "spin": "0"}, "groups of 4, sleep": {"group": 4, "spin": "0"},
        "one at a time, sleep, 6 threads": {"group": 1, "spin": "0", "threads": 6}, "one for each of 4 threads": {"group": 1, "threads": 1, "at once": 4},
        "one at a time, sleep, int8": {"group": 1, "spin": "0", "file": "int8"}, "one at a time, sleep, int8 by channel": {"group": 1, "spin": "0", "file": "int8 by channel"}}

def make():
    """The variants the authors do not publish."""
    import onnx
    from onnxruntime.quantization import quantize_dynamic, QuantType
    from onnxruntime.quantization.matmul_nbits_quantizer import MatMulNBitsQuantizer, DefaultWeightOnlyQuantConfig
    from onnxruntime.transformers.float16 import convert_float_to_float16, DEFAULT_OP_BLOCK_LIST
    os.makedirs(L + "onnx", exist_ok=True); source = FILES["as published"]
    for name, per in (("int8", False), ("int8 by channel", True)):
        quantize_dynamic(source, FILES[name], op_types_to_quantize=["MatMul"], weight_type=QuantType.QInt8, per_channel=per)
    for bits, name in ((8, "8 bits, blocks"), (4, "4 bits, blocks")):
        q = MatMulNBitsQuantizer(onnx.load(source), algo_config=DefaultWeightOnlyQuantConfig(block_size=32, is_symmetric=True, accuracy_level=4, bits=bits))
        q.process(); q.model.save_model_to_file(FILES[name])
    onnx.save(convert_float_to_float16(onnx.load(source), keep_io_types=True, op_block_list=[*DEFAULT_OP_BLOCK_LIST, "DequantizeLinear"]), FILES["fp16"])
    for n, f in FILES.items(): print(n, os.path.getsize(f) // 1_000_000, "MB")

def session(way):
    way = BASE | way; o = ort.SessionOptions(); o.intra_op_num_threads = way["threads"]
    o.add_session_config_entry("session.intra_op.allow_spinning", way.get("spin", "1"))
    tok = Tokenizer.from_file(hf_hub_download(HS, "tokenizer.json")); tok.enable_truncation(way["most"]); tok.no_padding()
    s = ort.InferenceSession(FILES[way["file"]], o, providers=["CPUExecutionProvider"])
    pool = ThreadPoolExecutor(way["at once"]) if "at once" in way else None
    def read(question, texts):
        """Similar lengths together, as src/model.rs does."""
        out = np.zeros(len(texts)); pad = lambda r, most, x: r + [x] * (most - len(r)); order = sorted(range(len(texts)), key=lambda i: len(texts[i]))
        def one(g):
            rows = [e.ids for e in tok.encode_batch([(question, texts[i]) for i in g])]; most = max(map(len, rows))
            out[g] = s.run(None, {"input_ids": np.array([pad(r, most, 0) for r in rows]), "attention_mask": np.array([pad([1] * len(r), most, 0) for r in rows])})[0].reshape(-1)
        groups = [order[i:i + way["group"]] for i in range(0, len(order), way["group"])]
        list(pool.map(one, groups[::-1])) if pool else [one(g) for g in groups]
        return out
    return read

def asked():
    """Set, question, its 24 passages as the second model reads them, and which of them hold the answer."""
    file = L + "asked.json"
    if not os.path.exists(file):
        with ProcessPoolExecutor(3) as ex: stores = list(ex.map(ready, SETS)); out = []
        for name, (st, qs, _, each) in zip(SETS, stores):
            text = [t for *_, t in cut(st.msgs, SIZE, True)]
            out += [(name, q["question"], [text[i] for i in o], [st.key[st.of[i]] in gold(q) for i in o]) for q, o in zip(qs, each)]
        json.dump(out, open(file, "w"))
    return json.load(open(file))

def times(rounds, labels):
    some = asked()[::34][:20]; ways = {}
    for label in labels: ways[label] = session(WAYS[label]); ways[label](*some[0][1:3])
    took = {w: np.full((len(some), rounds), np.inf) for w in ways}; load = [os.getloadavg()[0]]
    for r in range(rounds):
        for j, (_, q, texts, _) in enumerate(some):
            for w in np.random.default_rng([r, j]).permutation(list(ways)):
                t = time.perf_counter(); ways[w](q, texts); took[w][j, r] = 1000 * (time.perf_counter() - t)
        load.append(os.getloadavg()[0])
    print(f"{len(some)} questions, 24 passages each, {rounds} rounds, load average {min(load):.0f} to {max(load):.0f}\n")
    print("| setting | ms, median of the best round of each question | ms, median of all | against as shipped |\n|---|---|---|---|")
    base = took["as shipped"]
    for w, t in took.items(): print(f"| {w} | {np.median(t.min(1)):.0f} | {np.median(t):.0f} | {np.exp(np.mean(np.log(t.min(1) / base.min(1)))):.2f} |")

def reading(rounds):
    """The first model over 192 passages, sorted by length as the program does: passages a second."""
    texts = sorted([t for _, _, ts, _ in asked()[::7] for t in ts[:2]][:192], key=len); file = hf_hub_download(A8M, "onnx/model.onnx")
    tok = Tokenizer.from_file(hf_hub_download(A8M, "tokenizer.json")); tok.enable_truncation(512); tok.no_padding(); ways, took = {}, {}
    for spin in ("1", "0"):
        o = ort.SessionOptions(); o.intra_op_num_threads = 4; o.add_session_config_entry("session.intra_op.allow_spinning", spin)
        s = ort.InferenceSession(file, o, providers=["CPUExecutionProvider"])
        for n in (1, 2, 4, 8, 16): ways[f"groups of {n}{', sleep' if spin == '0' else ''}"] = (s, n)
    def run(s, n):
        for i in range(0, len(texts), n):
            rows = [e.ids for e in tok.encode_batch(texts[i:i + n])]; most = max(map(len, rows))
            s.run(None, {"input_ids": np.array([r + [0] * (most - len(r)) for r in rows]), "attention_mask": np.array([[1] * len(r) + [0] * (most - len(r)) for r in rows])})
    for k in range(rounds):
        for w in np.random.default_rng(k).permutation(list(ways)):
            t = time.perf_counter(); run(*ways[w]); took.setdefault(str(w), []).append(len(texts) / (time.perf_counter() - t))
    print(f"load average {os.getloadavg()[0]:.0f}\n\n| the first model | passages a second, best | median |\n|---|---|---|")
    for w in ways: print(f"| {w} | {max(took[w]):.0f} | {np.median(took[w]):.0f} |")

def rank(part):
    label, k = part; read = session(WAYS[label] | {"threads": 2})
    return label, k, [read(q, t).tolist() for _, q, t, _ in asked()[k::3]]

if __name__ == "__main__":
    if sys.argv[1] == "make": make()
    if sys.argv[1] == "time": times(int(sys.argv[2]), ["as shipped", *sys.argv[3:]] if len(sys.argv) > 3 else list(WAYS))
    if sys.argv[1] == "read": reading(int(sys.argv[2]))
    if sys.argv[1] == "rank":
        rows = asked(); labels = ["as shipped", *sys.argv[2:]]; got = {w: [None] * len(rows) for w in labels}
        with ProcessPoolExecutor(4) as ex:
            for w, k, x in ex.map(rank, [(w, k) for w in labels for k in range(3)]): got[w][k::3] = x
        base = np.concatenate(got["as shipped"]); res = {n: {w: [] for w in labels} for n in SETS}
        for w in labels:
            x = np.concatenate(got[w]); print(f"{w}: scores differ by {np.abs(x - base).mean():.3f} on average, {np.abs(x - base).max():.2f} at most, correlation {np.corrcoef(x, base)[0, 1]:.4f}; "
                f"on the other side of -2: {np.mean((x >= -2) != (base >= -2)):.3f}, of 1: {np.mean((x >= 1) != (base >= 1)):.3f}; same first passage: {np.mean([np.argmax(a) == np.argmax(b) for a, b in zip(got[w], got['as shipped'])]):.3f}")
            for (n, _, _, g), s in zip(rows, got[w]):
                s = np.array(s); hit = [g[i] for i in np.argsort(-s, kind="stable") if s[i] >= -2]; res[n][w].append(judge(hit, {True}, [any(hit[:3])] + [0] * 4) | {"hit@3": float(any(hit[:3]))})
        report(res, "as shipped", ("hit@1", "hit@3", "hit@8", "MRR"))
