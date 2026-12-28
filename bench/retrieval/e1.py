import sys,collections; from lab import *
from concurrent.futures import ProcessPoolExecutor
def run(s):
    qs=questions(s);ms=messages(s); role={(m["s"],m["m"]):m for m in ms}; out=[f"{s}: {len(qs)} questions, {len(ms)} messages"]
    gold=collections.Counter(); prose=0
    for q in qs:
        g=[role[(x["session_id"],x["message"])] for x in q["gold"]]; gold[g[0]["r"]]+=1; prose+=any(m["r"] in("user","assistant") and m["say"].strip() for m in g)
    out.append(f"  first gold by role {dict(gold)}; has a gold message with prose {prose}/{len(qs)}")
    for name,rows in {"all text, whole messages":[(m["s"],m["m"],"\n".join(x for x in(m["think"],m["say"],m["calls"]) if x)) for m in ms],
        "prose, whole messages":[(m["s"],m["m"],m["say"]) for m in ms if m["r"] in("user","assistant") and m["say"].strip()],
        "prose, passages":[(m["s"],m["m"],p) for m in ms if m["r"] in("user","assistant") for p in split(m["say"])]}.items():
        rows=[r for r in rows if r[2]]; b=BM25([r[2] for r in rows]); hits=[];ch=[]
        for q in qs:
            sc=b.scores(q["question"]); h=[];c=0
            for i in np.argsort(-sc,kind="stable")[:200]:
                k=rows[i][:2]
                if k not in h:
                    h.append(k); c+=len(rows[i][2])
                    if len(h)==8: break
            hits.append(h);ch.append(c)
        f=score(qs,hits); out.append(f"  BM25 {name:26} units {len(rows):6} chars {sum(len(r[2]) for r in rows)/1e6:6.2f}M  hit@1/5/8 {f[:3]} MRR {f[3]}  reply p50 {int(np.median(ch))}")
    return "\n".join(out)
if __name__=="__main__":
    with ProcessPoolExecutor(5) as ex:
        for r in ex.map(run,["swe-chat-zh","swe-chat-pt","thomasmustier"]): print(r,flush=True)
