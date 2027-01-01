"""What the program costs to run, from the outside: time, disk, memory and processor.

    python3 cost.py <vixi-memory> <longmemeval_s_cleaned.json> <folder with its three model files> [messages…]

Conversations of LongMemEval-S become session files of Claude Code in a home folder made for this. The program reads them as
it would read real ones, and is asked questions of the same set. Nothing real is read. Needs macOS or Linux, and nothing
but Python. Run it on a quiet computer: the load is printed with the results.
"""
import json, os, pathlib, random, re, sqlite3, statistics, subprocess, sys, tempfile, time, urllib.parse, urllib.request, uuid

QUESTIONS = 60
# Longer than the models stay after a question.
AWAY = 350
program, dataset, models = (str(pathlib.Path(path).resolve()) for path in sys.argv[1:4])
sizes = [int(n) for n in sys.argv[4:]] or [1_000, 10_000, 30_000]


def conversations(data):
    seen = {}
    for question in data:
        for name, turns in zip(question["haystack_session_ids"], question["haystack_sessions"]):
            seen.setdefault(name, [(turn["role"], turn["content"]) for turn in turns if turn["content"].strip()])
    mixed = sorted(seen.items())
    random.Random(1).shuffle(mixed)
    return mixed


def write(home, mixed, count):
    """Session files until they hold `count` messages, spread over 40 projects and a year. Returns messages and bytes of text."""
    messages = text = 0
    for n, (name, turns) in enumerate(mixed):
        if messages >= count:
            break
        session, project = str(uuid.uuid5(uuid.NAMESPACE_URL, name)), f"project-{n % 40}"
        folder = home / f".claude/projects/-work-{project}"
        folder.mkdir(parents=True, exist_ok=True)
        at = 1_750_000_000 + n * 3_600 % 31_000_000
        with open(folder / f"{session}.jsonl", "w") as file:
            for k, (role, words) in enumerate(turns):
                content = words if role == "user" else [{"type": "text", "text": words}]
                line = {"type": role, "message": {"role": role, "content": content}, "uuid": f"{session}-{k}", "cwd": f"/work/{project}",
                        "timestamp": time.strftime("%Y-%m-%dT%H:%M:%S.000Z", time.gmtime(at + k)), "sessionId": session, "isSidechain": False,
                        "entrypoint": "cli", "parentUuid": None} | ({"origin": {"kind": "human"}} if role == "user" else {})
                file.write(json.dumps(line) + "\n")
                messages, text = messages + 1, text + len(words.encode())
    return messages, text


class Program:
    def __init__(self, home):
        self.folder = home / ".vixi/memory"
        (self.folder / "process.json").unlink(missing_ok=True)
        environment = {"HOME": str(home), "PATH": os.environ["PATH"], "TMPDIR": tempfile.gettempdir()}
        self.process = subprocess.Popen([program, "daemon"], env=environment, stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL)
        while not (self.folder / "process.json").exists():
            time.sleep(0.01)
        self.at = json.loads((self.folder / "process.json").read_text())

    def ask(self, path):
        request = urllib.request.Request(f"http://127.0.0.1:{self.at['port']}/api/{path}", headers={"Authorization": f"Bearer {self.at['token']}"})
        with urllib.request.urlopen(request, timeout=600) as answer:
            return json.loads(answer.read())

    def search(self, question):
        begun = time.perf_counter()
        self.ask("search?" + urllib.parse.urlencode({"q": question}))
        return (time.perf_counter() - begun) * 1000

    def until(self, done):
        while not done(state := self.ask("state")):
            time.sleep(0.1)
        return state

    def memory(self):
        """Megabytes of memory now, and at most so far."""
        if sys.platform == "darwin":
            # What Activity Monitor shows. The resident size also counts what was given back and what is only a file.
            shown = subprocess.check_output(["footprint", "--format", "bytes", str(self.process.pid)], text=True)
            return tuple(int(re.search(rf"{name}: (\d+)", shown)[1]) / 1e6 for name in ("phys_footprint", "phys_footprint_peak"))
        shown = pathlib.Path(f"/proc/{self.process.pid}/status").read_text()
        return tuple(int(re.search(rf"{name}:\s+(\d+)", shown)[1]) / 1e3 for name in ("VmRSS", "VmHWM"))

    def worked(self):
        """Seconds of processor time so far."""
        clock = subprocess.check_output(["ps", "-o", "time=", "-p", str(self.process.pid)], text=True).strip()
        return sum(float(part) * 60 ** k for k, part in enumerate(reversed(clock.replace("-", ":").split(":"))))

    def busy(self, seconds):
        """Percent of one processor core over that time."""
        before = self.worked()
        time.sleep(seconds)
        return (self.worked() - before) / seconds * 100

    def stop(self):
        self.process.terminate()
        self.process.wait()


def measure(count, mixed, questions):
    with tempfile.TemporaryDirectory() as folder:
        home = pathlib.Path(folder)
        messages, text = write(home, mixed, count)
        logs = sum(file.stat().st_size for file in home.rglob("*.jsonl"))
        ours = home / ".vixi/memory"
        (ours / "models").mkdir(parents=True)
        ours.chmod(0o700)
        for file in pathlib.Path(models).iterdir():
            (ours / "models" / file.name).symlink_to(file)
        (ours / "settings.json").write_text(json.dumps({"models": True, "cards": True, "floating": False, "floatingAfter": 0, "autoApprove": False, "window": {}}))
        begun = time.time()
        running = Program(home)
        running.until(lambda state: state["counts"]["messages"] >= messages * 0.99 and not state["indexing"]["reading"])
        by_words = time.time() - begun
        state = running.until(lambda state: state["models"]["state"] == "ready" and state["models"]["waiting"] == 0)
        by_meaning = time.time() - begun
        running.stop()

        # Once more, as after switching the computer on.
        running = Program(home)
        time.sleep(5)
        resting, _ = running.memory()
        soon = running.busy(30)
        # It looks for new messages less often once nobody asked for five minutes.
        time.sleep(300)
        later = running.busy(60)
        first, *others = [running.search(question) for question in questions]
        asked, most = running.memory()
        # The models leave after five minutes. Then all of it once more, to see that nothing is added each time.
        time.sleep(AWAY)
        after, _ = running.memory()
        running.search(questions[0])
        time.sleep(AWAY)
        again, _ = running.memory()
        running.stop()
        # As the program does when nobody asked for half an hour.
        sqlite3.connect(ours / "memory.db").execute("PRAGMA wal_checkpoint(TRUNCATE)")
        size = (ours / "memory.db").stat().st_size
        others.sort()
        return {"messages": state["counts"]["messages"], "logs, MB": logs / 1e6, "text, MB": text / 1e6, "on disk, MB": size / 1e6,
                "found by words after, s": by_words, "by meaning after, s": by_meaning, "first question, ms": first,
                "a question, ms": statistics.median(others), "19 of 20 within, ms": others[len(others) * 95 // 100],
                "memory before a question, MB": resting, "at most, while the models load, MB": most, "after questions, MB": asked,
                "six minutes later, MB": after, "after one more question and six minutes, MB": again,
                "processor just after use, %": soon, "processor at rest, %": later}


if __name__ == "__main__":
    data = json.load(open(dataset))
    mixed, questions = conversations(data), [question["question"] for question in data[:: len(data) // QUESTIONS]][:QUESTIONS]
    print("load before:", *(f"{load:.1f}" for load in os.getloadavg()), flush=True)
    rows = []
    for size in sizes:
        rows.append(measure(size, mixed, questions))
        print(json.dumps(rows[-1]), flush=True)
    print("load after:", *(f"{load:.1f}" for load in os.getloadavg()), "\n")
    for name in rows[0]:
        print(f"| {name} | " + " | ".join(f"{row[name]:,.0f}" if row[name] >= 20 else f"{row[name]:.1f}" for row in rows) + " |")
