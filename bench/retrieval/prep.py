"""Turn the benchmarks into compact per-set files: one message a line, split into passages of whole lines."""
import json, os, re, collections
from concurrent.futures import ProcessPoolExecutor
import pyarrow.parquet as pq
from lab import H, L
D=H+"data/"; O=L+"sets/"; os.makedirs(O,exist_ok=True)
SETS={"funes-memory":("funes-memory/traces.parquet","funes-memory/sessions.jsonl"),"sharegpt-en":("sharegpt/traces-en.parquet","sharegpt/sessions-en.jsonl"),"sharegpt-zh":("sharegpt/traces-zh.parquet","sharegpt/sessions-zh.jsonl"),"swe-chat-pt":("swe-chat/traces.parquet","swe-chat/sessions-pt.jsonl")}
def s(p): return p if isinstance(p,str) else json.dumps(p,ensure_ascii=False)
def one(name):
    t,l=SETS[name]; want={json.loads(x)["session_id"] for x in open(D+"recall-eval/"+l)}
    n=collections.Counter(); c=collections.Counter()
    tab=pq.read_table(D+"recall-eval/"+t,columns=["session_id","messages"],filters=[("session_id","in",sorted(want))])
    with open(O+name+".jsonl","w") as f:
        for sid,ms in zip(tab.column(0).to_pylist(),tab.column(1).to_pylist()):
            for i,m in enumerate(ms):
                m=json.loads(m); say=s(m["content"]) if m.get("content") else ""; think=m.get("reasoning_content") or ""
                calls="\n".join(s(x) for k in m.get("tool_calls") or [] for x in [(k.get("function") or {}).get("name"),(k.get("function") or {}).get("arguments")] if x)
                f.write(json.dumps({"s":sid,"m":i,"r":m["role"],"say":say,"think":think,"calls":calls},ensure_ascii=False)+"\n")
                n[m["role"]]+=1; c[m["role"]]+=len(say); c["think"]+=len(think); c["calls"]+=len(calls)
    return name,tab.num_rows,dict(n),{k:round(v/1e6,2) for k,v in c.items()}
if __name__=="__main__":
    with ProcessPoolExecutor(5) as ex:
        for r in ex.map(one,SETS): print(*r)
