"""One memory of its own for each chat: an empty home, its background process, and the person's side of the local API."""
import json, os, shutil, signal, subprocess, time, urllib.request
from pathlib import Path

REAL = Path.home()
RUN = Path(os.environ["UPKEEP_RUN"]).resolve()
assert not RUN.is_relative_to(REAL), "the runs must lie outside of the home folder, which the program may not read"
# Nobody's own memory: not to be read, written or started by a test chat.
PRIVATE = [REAL / name for name in (".nightbook", ".vixi-memory", ".vixi")]
NEVER = ["/usr/bin/open", "/usr/bin/osascript", REAL / ".local/bin/nightbook", REAL / ".local/bin/vixi-memory"]
REFUSED = "".join(f'(deny process-exec (literal "{path}"))' for path in NEVER) + "".join(f'(deny file-read* file-write* (subpath "{path}"))' for path in PRIVATE)


class Memory:
    def __init__(self, program, folder):
        self.program, self.folder = Path(program).resolve(), Path(folder)
        self.home, self.user, self.chat = self.folder / "memory", self.folder / "user", self.folder / "chat"
        self.log, self.process = self.folder / "calls.jsonl", None
        assert not any(self.home.resolve().is_relative_to(path) or path.is_relative_to(self.home.resolve()) for path in PRIVATE), "this is the person's own memory"
        self.env = {"HOME": str(self.user), "VIXI_MEMORY_HOME": str(self.home), "NIGHTBOOK_HOME": str(self.home), "VIXI_MEMORY_NO_BROWSER": "1", "NIGHTBOOK_NO_BROWSER": "1",
                    "PATH": "/usr/bin:/bin", "LANG": "en_US.UTF-8", "TMPDIR": str(self.folder / "tmp")}

    def make(self, seed=None):
        shutil.rmtree(self.folder, ignore_errors=True)
        for path in (self.user, self.chat, self.folder / "tmp"): path.mkdir(parents=True)
        if seed: subprocess.run(["cp", "-Rc", str(seed), str(self.home)], check=True)
        else:
            self.home.mkdir()
            (self.home / "settings.json").write_text(json.dumps({"models": True, "cards": False, "floating": False, "autoApprove": False}))
            subprocess.run(["cp", "-Rc", str(RUN / "models"), str(self.home / "models")], check=True)
        (self.folder / "env.json").write_text(json.dumps(self.env))

    def start(self):
        rules = f'(version 1)(allow default)(deny file-read* file-write* (subpath "{REAL}")){REFUSED}(deny network-outbound (remote ip))(allow network-outbound (remote ip "localhost:*"))'
        (self.home / "process.json").unlink(missing_ok=True)
        self.process = subprocess.Popen(["/usr/bin/sandbox-exec", "-p", rules, str(self.program), "daemon"], env=self.env, cwd=self.home, stdin=subprocess.DEVNULL,
                                        stdout=open(self.folder / "daemon.txt", "a"), stderr=subprocess.STDOUT, start_new_session=True)
        for _ in range(1800):
            try: self.at = json.loads((self.home / "process.json").read_text()); self.ask("GET", "state"); return self
            except (OSError, ValueError, KeyError): time.sleep(0.05)
            if self.process.poll() is not None: break
        raise RuntimeError("no start: " + (self.folder / "daemon.txt").read_text()[-500:])

    def stop(self):
        try: self.ask("POST", "stop")
        except OSError: pass
        try: self.process.wait(10)
        except subprocess.TimeoutExpired: os.killpg(self.process.pid, signal.SIGKILL); self.process.wait()

    def ask(self, method, path, body=None):
        """As the person's window does."""
        request = urllib.request.Request(f"http://127.0.0.1:{self.at['port']}/api/{path}", method=method, data=None if body is None else json.dumps(body).encode(),
                                         headers={"Authorization": f"Bearer {self.at['token']}", "Content-Type": "application/json"})
        try:
            with urllib.request.urlopen(request, timeout=60) as answer: return json.loads(answer.read() or b"{}")
        except urllib.error.HTTPError as error: raise RuntimeError(f"{method} {path}: {error.code} {error.read().decode()[:300]}")

    def fill(self, memories):
        """Writes the map of a case, oldest first. Gives the id of each key."""
        ids, made = {}, int(time.time() * 1000) - 60 * 86400_000
        for n, (key, (state, place, title, text)) in enumerate(memories.items()):
            body = {"text": text, "agent": "claude", "made": made + n * 3600_000, **({"place": place.split("/")} if place else {}), **({"title": title} if title else {})}
            note = self.ask("POST", "notes", body); ids[key] = note["id"]
            if state == "y": self.ask("POST", "marks", {"marks": [{"id": note["id"], "field": "confirmed", "on": True, "changed": note.get("changed")}]})
        return ids

    def see(self):
        """Every memory that stands."""
        out = []
        for note in self.ask("GET", "map")["notes"]:
            out.append({"id": note["id"], "text": note["text"], "title": note.get("title"), "place": "/".join(note["place"]), "about": note.get("about") or [], "agent": note.get("agent"),
                        "state": "approved" if note.get("confirmed") else "waiting", "against": [one if isinstance(one, str) else one["id"] for one in note.get("conflictsWith") or note.get("conflicts_with") or note.get("conflicts") or []], "made": note["made"]})
        return sorted(out, key=lambda note: (note["made"], note["id"]))

    def choose(self):
        """The person decides for the newer side of each disagreement."""
        chosen = 0
        for note in reversed(self.see()):
            if note["against"] and note["state"] == "waiting":
                self.ask("POST", "marks", {"marks": [{"id": note["id"], "field": "confirmed", "on": True}]}); chosen += 1
        return chosen
