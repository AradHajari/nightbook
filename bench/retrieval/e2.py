"""Dense models, fusion with BM25 and small rerankers over prose passages. usage: e2.py embed MODEL SET.. | eval"""
import sys,json,time,collections; from lab import *
SETS=["funes-memory","sharegpt-en","sharegpt-zh","swe-chat-zh","swe-chat-pt","thomasmustier"]
def load(s):
    qs=questions(s);ms=[m for m in messages(s) if m["r"] in("user","assistant") and m["say"].strip()]
    P=[(m["s"],m["m"],p) for m in ms for p in split(m["say"])]; return qs,ms,P
def vec(model,s,qs,P): return embed(model,[p[2] for p in P],"d"),embed(model,[q["question"] for q in qs],"q")
if sys.argv[1]=="embed":
    for s in sys.argv[3:]:
        qs,ms,P=load(s);t=time.time();vec(sys.argv[2],s,qs,P);print(sys.argv[2],s,len(P),round(time.time()-t,1),"s",flush=True)
else:
    models=sys.argv[2].split(",")
    for s in SETS:
        qs,ms,P=load(s); W=BM25([m["say"] for m in ms]);B=BM25([p[2] for p in P]); key=[(p[0],p[1]) for p in P]; mk=[(m["s"],m["m"]) for m in ms]
        def dd(order,keys,n=100):
            o=[];seen=set()
            for i in order:
                if keys[i] not in seen: seen.add(keys[i]);o.append(keys[i])
                if len(o)==n:break
            return o
        bw=[dd(np.argsort(-W.scores(q["question"]),kind="stable")[:400],mk) for q in qs]; bp=[dd(np.argsort(-B.scores(q["question"]),kind="stable")[:400],key) for q in qs]
        print(f"== {s} n={len(qs)}  bm25 whole {score(qs,bw)}  passage {score(qs,bp)}  both {score(qs,[rrf(x) for x in zip(bw,bp)])}",flush=True)
        for m in models:
            d,qv=vec(m,s,qs,P); S=qv@d.T; dn=[dd(np.argsort(-S[j],kind="stable")[:400],key) for j in range(len(qs))]
            f2=[rrf(x) for x in zip(bw,dn)];f3=[rrf(x) for x in zip(bw,bp,dn)]
            c=lambda h,k:sum(any((g["session_id"],g["message"]) in x[:k] for g in q["gold"]) for q,x in zip(qs,h))
            print(f"   {m.split('/')[1][:34]:34} dense {score(qs,dn)}  +whole {score(qs,f2)}  +both {score(qs,f3)}  in first 30: {c(f2,30)}/{c(f3,30)}  50: {c(f3,50)}",flush=True)
