"""This version beside an older one: three computers in temporary folders share made-up memories through one folder.

    python3 versions.py <path of vixi-memory> <path of nightbook 0.2.1>

All begin with the old version, and one after the other gets the new one, as it happens to people. Memories are merged, split
and undone on the new one. The old one must show the same, and what it passes on must arrive whole. Needs nothing but Python.
"""
import json, os, pathlib, shutil, signal, subprocess, sys, tempfile, time, urllib.error, urllib.request

NEW, OLD = (str(pathlib.Path(path).resolve()) for path in sys.argv[1:3])
ROOT = pathlib.Path(tempfile.mkdtemp(prefix="versions-"))
SHARED = ROOT / "shared"


def until(what, look, seconds=90):
    end = time.time() + seconds
    while time.time() < end:
        if (seen := look()):
            return seen
        time.sleep(0.2)
    raise SystemExit(f"Not within {seconds} s: {what}")


class Computer:
    def __init__(self, name, program):
        self.name, self.program, self.home = name, program, ROOT / name / "memory"
        self.home.mkdir(parents=True)
        (self.home / "settings.json").write_text('{"models": false, "floating": false}')
        self.start()

    def env(self):
        # An empty home of its own: no real memory, no real agent, no window.
        return {"PATH": "/usr/bin:/bin", "HOME": str(self.home.parent), "TMPDIR": str(self.home.parent),
                "VIXI_MEMORY_HOME": str(self.home), "NIGHTBOOK_HOME": str(self.home),
                "VIXI_MEMORY_NO_BROWSER": "1", "NIGHTBOOK_NO_BROWSER": "1"}

    def start(self):
        (self.home / "process.json").unlink(missing_ok=True)
        log = open(self.home.parent / "log.txt", "ab")
        self.process = subprocess.Popen([self.program, "daemon"], env=self.env(), stdout=log, stderr=log)
        until(f"{self.name} runs", (self.home / "process.json").exists)

    def stop(self):
        self.process.send_signal(signal.SIGTERM)
        self.process.wait(20)

    def update(self):
        self.stop()
        self.program = NEW
        self.start()

    def ask(self, method, path, body=None):
        at = json.loads((self.home / "process.json").read_text())
        data = None if body is None else json.dumps(body).encode()
        request = urllib.request.Request(f"http://127.0.0.1:{at['port']}/api/{path}", data, method=method)
        request.add_header("Authorization", f"Bearer {at['token']}")
        request.add_header("Content-Type", "application/json")
        try:
            with urllib.request.urlopen(request, timeout=60) as answer:
                text = answer.read()
                return json.loads(text) if text else None
        except urllib.error.HTTPError as error:
            raise SystemExit(f"{self.name} {method} {path}: {error.code} {error.read().decode()}")

    def save(self, text, **more):
        return self.ask("POST", "notes", {"text": text, "place": ["Projects", "Harbor"], "title": text, **more})["id"]

    def rearrange(self, **wish):
        """An agent proposes it, and the person says yes."""
        calls = [("initialize", {"protocolVersion": "2025-06-18", "clientInfo": {"name": "test"}, "capabilities": {}})]
        calls += [("tools/call", {"name": "read", "arguments": {"id": "Projects/Harbor"}}),
                  ("tools/call", {"name": "rearrange", "arguments": wish})]
        agent = subprocess.Popen([self.program, "mcp"], env=self.env(), stdin=subprocess.PIPE, stdout=subprocess.PIPE, text=True)
        for n, (method, params) in enumerate(calls):
            agent.stdin.write(json.dumps({"jsonrpc": "2.0", "id": n, "method": method, "params": params}) + "\n")
            agent.stdin.flush()
            said = agent.stdout.readline()
        agent.stdin.close()
        agent.wait(20)
        plan = next((plan for plan in self.ask("GET", "plans")["plans"] if plan["state"] == "waiting"), None)
        if not plan:
            raise SystemExit(said)
        groups = [group["n"] for group in plan["groups"]]
        return self.ask("POST", f"plans/{plan['id']}", {"do": "apply", "groups": groups, "mark": plan["mark"]})["id"]

    def undo(self, plan):
        mark = self.ask("GET", f"plans/{plan}")["mark"]
        self.ask("POST", f"plans/{plan}", {"do": "undo", "mark": mark})

    def map(self):
        """Every sentence that stands, whether it is approved, and with how many it disagrees."""
        notes = self.ask("GET", "map")["notes"]
        return sorted((note["text"], note["confirmed"], len(note["conflictsWith"])) for note in notes)


def add(owner, new):
    code = owner.ask("POST", "sharing/invite")["code"]
    new.ask("POST", "sharing/join", {"code": code, "value": str(SHARED)})
    stage = lambda computer, *stages: lambda: computer.ask("GET", "sharing/pairing")["stage"] in stages
    for computer in (owner, new):
        until("the numbers", stage(computer, "compare"))
    for computer in (owner, new):
        computer.ask("POST", "sharing/answer", {"same": True})
    for computer in (owner, new):
        until("the computer is added", stage(computer, "done", "none"))


def same(what, wanted, *computers):
    wanted = sorted((text, True, 0) for text in wanted)

    def look():
        for computer in computers:
            computer.ask("POST", "sharing/now")
        return all(computer.map() == wanted for computer in computers)

    end = time.time() + 90
    while not look():
        if time.time() > end:
            for computer in computers:
                print(computer.name, json.dumps(computer.map(), indent=1, ensure_ascii=False))
            raise SystemExit(f"Not the same: {what}. Wanted {wanted}")
        time.sleep(0.5)
    print("ok", what)


def files():
    return {path for path in SHARED.rglob("*") if path.is_file()}


computers = []
try:
    SHARED.mkdir()
    new, old = Computer("new", OLD), Computer("old", OLD)
    computers += [new, old]
    start = ["Uses pnpm.", "Uses Node 24.", "Deploys on Mondays and tests with Vitest.", "Ships on Friday."]
    pnpm, node, both, _ = map(new.save, start)
    new.ask("POST", "sharing/routes", {"kind": "folder", "value": str(SHARED)})
    add(new, old)
    same("what was there before", start, new, old)
    new.update()
    same("the new version opens it", start, new, old)

    merge = new.rearrange(changes=[{"from": [pnpm, node], "to": [{"text": "Uses pnpm with Node 24."}]}])
    parts = ["Deploys on Mondays.", "Tests with Vitest."]
    new.rearrange(changes=[{"from": [both], "to": [{"text": part} for part in parts]}])
    same("merged and split", ["Uses pnpm with Node 24.", *parts, "Ships on Friday."], new, old)

    new.undo(merge)
    after = ["Uses pnpm.", "Uses Node 24.", *parts, "Ships on Friday."]
    same("the merge is undone", after, new, old)
    for on in (False, True):
        old.ask("POST", "marks", {"marks": [{"id": pnpm, "field": "confirmed", "on": on}]})
    same("the old one approves one of them again", after, new, old)

    third = Computer("third", NEW)
    computers.append(third)
    add(new, third)
    same("a third one gets all of it", after, third, new, old)

    vitest = next(note["id"] for note in old.ask("GET", "map")["notes"] if note["text"] == parts[1])
    old.ask("PUT", f"notes/{vitest}", {"text": "Tests with Jest."})
    after = ["Uses pnpm.", "Uses Node 24.", parts[0], "Tests with Jest.", "Ships on Friday."]
    same("the old one corrects a part of the split", after, third, new, old)

    # What the new one wrote gets lost, and the old one fills the gap with what it understands. The third one reads that first.
    third.stop()
    before = files()
    again = new.rearrange(changes=[{"from": [pnpm, node], "to": [{"text": "Uses pnpm with Node 24."}]}])
    after = ["Uses pnpm with Node 24.", parts[0], "Tests with Jest.", "Ships on Friday."]
    same("merged once more", after, new, old)
    new.stop()
    lost = files() - before
    for path in lost:
        path.unlink()
    until("the old one fills the gap", lambda: old.ask("POST", "sharing/now") or files() - before - lost)
    third.start()
    same("the third one reads it from the old one", after, third, old)
    new.start()
    same("and then from the new one", after, third, new, old)
    third.ask("POST", "sharing/now")
    new.undo(again)
    after = ["Uses pnpm.", "Uses Node 24.", *after[1:]]
    same("the merge is undone for all", after, third, new, old)

    # The old one only hides what was merged, and does not know that it stands again.
    new.rearrange(changes=[{"from": [pnpm, node], "to": [{"text": "Uses pnpm with Node 24."}]}])
    same("merged for the last time", ["Uses pnpm with Node 24.", *after[2:]], third, new, old)
    made = next(note["id"] for note in old.ask("GET", "map")["notes"] if note["text"] == "Uses pnpm with Node 24.")
    old.ask("POST", "erase", {"id": made, "notes": False})
    old.ask("POST", "sharing/now")
    same("the old one erases what was merged, so both are there again", after, third, new)

    old.update()
    same("the old one gets the new version too", after, third, new, old)
finally:
    for computer in computers:
        computer.process.kill()
    shutil.rmtree(ROOT, ignore_errors=True)
