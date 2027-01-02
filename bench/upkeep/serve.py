"""Stands between an AI app and `vixi-memory mcp`, and writes down each message. usage: serve.py PROGRAM ENV.json LOG.jsonl
The program gets the environment in ENV.json and nothing else, so nothing of the person's own setup reaches it."""
import json, subprocess, sys, threading, time

program, env, log = sys.argv[1:4]
child = subprocess.Popen([program, "mcp"], env=json.load(open(env)), stdin=subprocess.PIPE, stdout=subprocess.PIPE)
lock, log = threading.Lock(), open(log, "a")


def write(way, line):
    with lock:
        log.write(json.dumps({"at": round(time.time(), 2), way: json.loads(line)}, ensure_ascii=False) + "\n"); log.flush()


def answers():
    for line in child.stdout:
        write("out", line); sys.stdout.buffer.write(line); sys.stdout.buffer.flush()


reader = threading.Thread(target=answers, daemon=True); reader.start()
for line in sys.stdin.buffer:
    if line.strip():
        write("in", line)
    child.stdin.write(line); child.stdin.flush()
child.stdin.close(); reader.join(20)
