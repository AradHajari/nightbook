"""Shared pieces of the retrieval lab: loading, passages, BM25, dense, fusion, scoring."""
import json, os, re, hashlib, time, collections, functools, unicodedata
import numpy as np, bm25s, Stemmer
H=os.path.join(os.path.expanduser(os.environ.get("VIXI_MEMORY_LAB","~/vixi-memory-lab")),""); L=H+"lab/" # data/ is read, lab/ is written
QF={"funes-memory":"funes-memory/questions","sharegpt-en":"sharegpt/questions-en","sharegpt-zh":"sharegpt/questions-zh","swe-chat-zh":"swe-chat/questions-zh","swe-chat-pt":"swe-chat/questions-pt","thomasmustier":"thomasmustier-pi-sessions/questions"}
CJK="぀-ヿ㐀-䶿一-鿿豈-﫿"; TOK=re.compile(f"[{CJK}]+|[^\\W_{CJK}]+"); RUN=re.compile(f"[{CJK}]+")
PORTER=Stemmer.Stemmer("porter")
@functools.lru_cache(None)
def word(w):
    """A word as SQLite's `porter unicode61` keeps it: no accents, English endings removed. STEM=0 turns this off."""
    if os.environ.get("STEM")=="0": return w
    w="".join(c for c in unicodedata.normalize("NFD",w) if not unicodedata.combining(c))
    return PORTER.stemWord(w) if len(w.encode())>2 else w
def toks(t):
    o=[]
    for x in TOK.findall(t.lower()): o+= ([x[i:i+2] for i in range(len(x)-1)] or [x]) if RUN.fullmatch(x) else [word(x)]
    return o
def questions(s): return [json.loads(l) for l in open(H+"data/recall-eval/"+QF[s]+".jsonl")]
def messages(s): return [json.loads(l) for l in open(L+"sets/"+s+".jsonl")]
def split(t,n=700):
    """Whole lines, packed to about n characters; a longer line is cut at sentence ends."""
    out=[];cur=""
    for line in t.split("\n"):
        for p in ([line] if len(line)<=n else re.findall(r".{1,%d}(?:[.!?。！？]\s*|\s|$)|.{1,%d}"%(n,n),line)):
            if cur and len(cur)+len(p)>n: out.append(cur);cur=""
            cur+=("\n" if cur else "")+p
    if cur.strip(): out.append(cur)
    return [x for x in out if x.strip()]
class BM25:
    def __init__(s,texts): s.v={};c=[[s.v.setdefault(t,len(s.v)) for t in toks(x)] for x in texts]; s.b=bm25s.BM25(k1=1.2,b=.75); s.b.index((c,s.v),show_progress=False)
    def scores(s,q):
        ids=sorted({s.v[t] for t in toks(q) if t in s.v}); return s.b.get_scores_from_ids(ids) if ids else np.zeros(s.b.scores["num_docs"],np.float32)
def device():
    import torch; return "mps" if torch.backends.mps.is_available() else "cpu"
def cached(name,parts,make):
    """The array make() returns, kept in lab/cache under a hash of everything it depends on."""
    k=hashlib.sha1("\0".join([name,*parts]).encode("utf-8","surrogatepass")).hexdigest()[:20]; p=L+"cache/"+k+".npy"
    if os.path.exists(p): return np.load(p)
    os.makedirs(L+"cache",exist_ok=True); x=make(); np.save(p+f".{os.getpid()}.npy",x); os.replace(p+f".{os.getpid()}.npy",p); return x
def embed(model,texts,kind):
    """Cached, normalised embeddings; kind is "q" for questions, "d" for passages. At most 512 tokens are read."""
    def make():
        one=list(dict.fromkeys(texts)); at={t:i for i,t in enumerate(one)}
        if "potion" in model:
            from model2vec import StaticModel; e=StaticModel.from_pretrained(model).encode(one)
        else:
            from sentence_transformers import SentenceTransformer
            m=SentenceTransformer(model,device=device(),model_kwargs={"dtype":"float16"},trust_remote_code=False); m.max_seq_length=min(m.max_seq_length or 512,512)
            e=(m.encode_query if kind=="q" else m.encode_document)(one,batch_size=64,show_progress_bar=False)
        e=np.asarray(e,np.float32); e/=np.linalg.norm(e,axis=1,keepdims=True)+1e-9
        return e[[at[t] for t in texts]].astype(np.float16)
    return cached("embed "+model+kind,texts,make).astype(np.float32)
def rerank(model,pairs):
    """Cached cross-encoder logits for (question, passage) pairs. At most 512 tokens are read."""
    def make():
        import torch; from sentence_transformers import CrossEncoder
        one=list(dict.fromkeys(pairs)); at={t:i for i,t in enumerate(one)}
        m=CrossEncoder(model,device=device(),max_length=512,model_kwargs={"dtype":"float16"},trust_remote_code=False)
        e=m.predict(one,batch_size=64,show_progress_bar=False,activation_fn=torch.nn.Identity())
        return np.asarray(e,np.float32).reshape(-1)[[at[t] for t in pairs]]
    return cached("rerank "+model,[x for p in pairs for x in p],make)
def rrf(ranks,k=60):
    s=collections.defaultdict(float)
    for r in ranks:
        for i,x in enumerate(r,1): s[x]+=1/(k+i)
    return sorted(s,key=lambda x:-s[x])
def score(qs,hits,k=8):
    """hits: per question a ranked list of messages (sid, m). Same rule as the dataset's score.py."""
    f1=f5=f8=0;mrr=0
    for q,h in zip(qs,hits):
        g={(x["session_id"],x["message"]) for x in q["gold"]}; r=next((i for i,x in enumerate(h[:k],1) if x in g),0)
        f1+=r==1;f5+=0<r<=5;f8+=r>0;mrr+=1/r if r else 0
    return f1,f5,f8,round(mrr/len(qs),3)
