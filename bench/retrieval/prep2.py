"""The two sets whose sessions live in other datasets, read the way the benchmark's own baseline reads them."""
import json, sys, os, collections
from concurrent.futures import ThreadPoolExecutor
import pyarrow.parquet as pq
from lab import H, L
from huggingface_hub import hf_hub_download
D=H+"data/recall-eval/"; O=L+"sets/"
def s(p): return p if isinstance(p,str) else json.dumps(p,ensure_ascii=False)
def main(name,lst):
    files=collections.defaultdict(set)
    for l in open(D+lst): e=json.loads(l); files[e["repo"],e["revision"],e["path"]].add(e["session_id"])
    def get(k): r,v,p=k; return k,(D+p if r=="huggingface/recall-eval" and v is None else hf_hub_download(r,p,revision=v,repo_type="dataset"))
    with ThreadPoolExecutor(12) as ex: loc=list(ex.map(get,files))
    n=0;ns=0
    with open(O+name+".jsonl","w") as f:
        for k,p in loc:
            t=pq.read_table(p,columns=["session_id","messages"],filters=[("session_id","in",sorted(files[k]))])
            for sid,ms in zip(t.column(0).to_pylist(),t.column(1).to_pylist()):
                ns+=1
                for i,m in enumerate(ms):
                    m=json.loads(m); fn=[(c.get("function") or {}) for c in m.get("tool_calls") or []]
                    f.write(json.dumps({"s":sid,"m":i,"r":m["role"],"say":s(m["content"]) if m.get("content") else "","think":m.get("reasoning_content") or "","calls":"\n".join(s(x) for c in fn for x in(c.get("name"),c.get("arguments")) if x)},ensure_ascii=False)+"\n"); n+=1
    print(name,ns,"sessions",n,"messages")
main(*sys.argv[1:])
