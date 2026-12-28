"""FTS5 as the program uses it: plain words against English stemming, whole messages, hits in the first 8."""
import sqlite3, sys; from lab import *; from concurrent.futures import ProcessPoolExecutor
STOP=set("a an and are as at be been but by can could did do does for from had has have how i if in into is it its me my no not of on or our should so than that the their them then there these they this to us use was we were what when where which who why will with would you your".split())
def pairs(t): return " ".join(toks(t))
def run(s):
    qs=questions(s); ms=[m for m in messages(s) if m["r"] in("user","assistant") and m["say"].strip()]; out=[]
    for tok in ("unicode61 remove_diacritics 2","porter unicode61 remove_diacritics 2"):
        db=sqlite3.connect(":memory:"); db.execute(f"create virtual table w using fts5(t,content='',tokenize='{tok}')"); db.executemany("insert into w(rowid,t) values(?,?)",((i,pairs(m["say"])) for i,m in enumerate(ms)))
        for stop in (0,1):
            H=[]
            for q in qs:
                t=[x for x in dict.fromkeys(toks(q["question"])) if not(stop and x in STOP)]
                H.append([(ms[i]["s"],ms[i]["m"]) for i,in db.execute("select rowid from w where w match ? order by rank limit 100",(" OR ".join(f'"{x}"' for x in t),))])
            out.append(f"{s:14} {tok[:7]:8} stop words {'out' if stop else 'in '} {score(qs,H)}  in 100: {score(qs,H,100)[2]}")
    return "\n".join(out)
if __name__=="__main__":
    with ProcessPoolExecutor(3) as ex:
        for r in ex.map(run,["funes-memory","sharegpt-en","sharegpt-zh","swe-chat-pt","swe-chat-zh"]): print(r,flush=True)
