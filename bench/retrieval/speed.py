"""What the models cost on a CPU with ONNX, four threads, as in the app. Real passages of funes-memory."""
import onnxruntime as ort
from huggingface_hub import hf_hub_download
from tokenizers import Tokenizer
from store import *

def session(model):
    o = ort.SessionOptions(); o.intra_op_num_threads = 4
    tok = Tokenizer.from_file(hf_hub_download(model, "tokenizer.json")); tok.enable_truncation(512); tok.enable_padding()
    return ort.InferenceSession(hf_hub_download(model, "onnx/model.onnx"), o, providers=["CPUExecutionProvider"]), tok

def logits(model, pairs, batch=8):
    s, tok = session(model); names = {i.name for i in s.get_inputs()}; out = []
    for i in range(0, len(pairs), batch):
        e = tok.encode_batch(pairs[i:i + batch])
        x = {"input_ids": np.array([a.ids for a in e]), "attention_mask": np.array([a.attention_mask for a in e]), "token_type_ids": np.array([a.type_ids for a in e])}
        out += s.run(None, {k: v for k, v in x.items() if k in names})[0].reshape(-1).tolist()
    return np.array(out)

def seconds(model, texts, batch=8):
    """Best of three runs over the texts, longest first so that a batch holds similar lengths."""
    s, tok = session(model); names = {i.name for i in s.get_inputs()}; best = 1e9
    texts = sorted(texts, key=lambda t: -len(t if isinstance(t, str) else t[1]))
    for _ in range(3):
        t = time.perf_counter()
        for i in range(0, len(texts), batch):
            e = tok.encode_batch(texts[i:i + batch])
            x = {"input_ids": np.array([a.ids for a in e]), "attention_mask": np.array([a.attention_mask for a in e]), "token_type_ids": np.array([a.type_ids for a in e])}
            s.run(None, {k: v for k, v in x.items() if k in names})
        best = min(best, time.perf_counter() - t)
    return best

if __name__ == "__main__":
    print("load average", os.getloadavg())
    rnd = np.random.default_rng(0); qs = questions("funes-memory")
    for size in (400, 700, 1200):
        texts = [p for _, p, _ in cut(prose("funes-memory"), size)]; some = [texts[i] for i in rnd.choice(len(texts), 128, False)]
        for m in (A8M, A25M): print(f"{m}: {128 / seconds(m, some):.0f} passages/s at {size} characters", flush=True)
    st, Q = load("funes-memory"); text = [t for *_, t in cut(st.msgs, SIZE, True)]
    for n in (16, 24, 32, 50):
        ms = [1000 * seconds(HS, [(qs[j]["question"], text[i]) for i in st.rank(qs[j]["question"], Q[j])[:n]]) for j in range(0, 240, 24)]
        print(f"{HS}: {np.median(ms):.0f} ms to rerank {n} passages (median of 10 questions)", flush=True)
    pairs = [(q["question"], text[i]) for q, v in zip(qs[:40], Q) for i in st.rank(q["question"], v)[:8]]
    a, b = logits(HS, pairs), rerank(HS, pairs)
    print(f"{HS}: ONNX against PyTorch on {len(pairs)} pairs: mean difference {np.mean(a - b):+.3f}, largest {np.abs(a - b).max():.3f}, correlation {np.corrcoef(a, b)[0, 1]:.4f}")
