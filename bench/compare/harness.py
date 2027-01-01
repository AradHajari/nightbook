"""What every adapter shares: an isolated place to run, an MCP client, token counts and the test for evidence."""
import ctypes
import json
import os
import re
import select
import signal
import subprocess
import time
import unicodedata
from functools import lru_cache
from pathlib import Path

import psutil
import tiktoken

ROOT = Path(os.environ.get("COMPARE_ROOT", Path.home() / "nbc")).resolve()
DATA = Path(os.environ.get("COMPARE_DATA", ROOT / "data/recall-eval"))
TOOLS = Path(os.environ.get("COMPARE_TOOLS", ROOT / "tools"))
REAL = Path.home()
# Every tool is told not to send usage data, in each way that is in common use, besides its own switch.
QUIET = {"DO_NOT_TRACK": "1", "HF_HUB_DISABLE_TELEMETRY": "1", "ANONYMIZED_TELEMETRY": "False", "NO_UPDATE_NOTIFIER": "1",
         "NIGHTBOOK_NO_BROWSER": "1", "VIXI_MEMORY_NO_BROWSER": "1"}
_tokens = tiktoken.get_encoding("o200k_base")


def tokens(text):
    return len(_tokens.encode(text, disallowed_special=()))


def first_tokens(text, budget):
    return _tokens.decode(_tokens.encode(text, disallowed_special=())[:budget], errors="ignore")


# ---- isolation ----

class Place:
    """A home folder of its own for one tool and one set."""

    def __init__(self, tool, name):
        # Some tools print the project's folder with every hit, so its path is kept as short as a usual one.
        self.home = ROOT / "h" / f"{tool}-{''.join(part[0] for part in name.split('-'))}"
        self.project = self.home / "app"
        self.log = self.home / "compare.log"
        self.open = False  # let every program reach the network, whatever its adapter says
        self.extra = {}  # more env variables for everything that runs here
        self.writable = []  # folders outside the home that the tool needs to write to, such as a cache in its own package

    def make(self):
        self.project.mkdir(parents=True, exist_ok=True)
        (self.home / "tmp").mkdir(exist_ok=True)

    def env(self, extra=()):
        node = subprocess.run(["which", "node"], capture_output=True, text=True).stdout.strip()
        path = [str(Path(node).parent) if node else "", "/opt/homebrew/bin", "/usr/bin", "/bin", "/usr/sbin", "/sbin"]
        return {"HOME": str(self.home), "TMPDIR": str(self.home / "tmp"), "PATH": ":".join(filter(None, path)),
                "LANG": "en_US.UTF-8", "USER": "bench", **QUIET, **self.extra, **dict(extra)}

    def sandbox(self, online):
        """macOS keeps the tool out of this person's files. Offline, only this computer can be reached."""
        rules = ["(version 1)", "(allow default)",
                 f'(deny file-write* (subpath "{REAL}"))', f'(allow file-write* (subpath "{self.home}"))',
                 f'(deny file-read-data (subpath "{REAL}"))']
        for folder in [ROOT, TOOLS.resolve(), REAL / ".nvm", REAL / ".local/share/uv"]:
            rules.append(f'(allow file-read-data (subpath "{folder}"))')
        rules.append(f'(allow file-read-data (literal "{REAL}"))')
        rules += [f'(allow file-write* (subpath "{Path(folder).resolve()}"))' for folder in self.writable]
        rules.append('(deny process-exec (literal "/usr/bin/open") (literal "/usr/bin/osascript"))')  # no app of this person is started
        if not online and not self.open:
            rules += ["(deny network-outbound (remote ip))", '(allow network-outbound (remote ip "localhost:*"))']
        return ["/usr/bin/sandbox-exec", "-p", "\n".join(rules)]

    def run(self, command, env=(), online=False, timeout=7200, **options):
        with open(self.log, "a") as log:
            log.write(f"$ {' '.join(map(str, command))}\n")
        done = subprocess.run(self.sandbox(online) + [str(part) for part in command], env=self.env(env), cwd=self.project,
                              capture_output=True, text=True, timeout=timeout, stdin=subprocess.DEVNULL, **options)
        with open(self.log, "a") as log:
            log.write(done.stdout[-20000:] + done.stderr[-20000:] + f"\n[exit {done.returncode}]\n")
        if done.returncode:
            raise RuntimeError(f"{command[0]} failed: {(done.stderr or done.stdout)[-1500:]}")
        return done.stdout

    def start(self, command, env=(), online=False):
        log = open(self.log, "a")
        return subprocess.Popen(self.sandbox(online) + [str(part) for part in command], env=self.env(env),
                                cwd=self.project, stdin=subprocess.DEVNULL, stdout=log, stderr=log, start_new_session=True)

    def processes(self):
        """Everything that runs with this home, also what detached itself."""
        found = []
        for process in psutil.process_iter():
            try:
                if process.environ().get("HOME") == str(self.home):
                    found.append(process)
            except (psutil.Error, OSError, SystemError):  # psutil raises the last one when a process ends just then
                pass
        return found

    def stop(self):
        for sign in (signal.SIGTERM, signal.SIGKILL):
            left = self.processes()
            for process in left:
                try:
                    process.send_signal(sign)
                except psutil.Error:
                    pass
            psutil.wait_procs(left, timeout=8)

    def footprint(self):
        """What macOS counts for all of the tool's processes, in MB: the number that Activity Monitor calls Memory. Unlike
        resident memory it leaves out what a program has freed and macOS can take at any time, and has what the graphics
        processor uses."""
        total, system = 0, ctypes.CDLL("/usr/lib/libproc.dylib")
        for process in self.processes():
            usage = (ctypes.c_uint64 * 64)()  # rusage_info_v0: 16 bytes of UUID, then ten numbers, the eighth is ri_phys_footprint
            if system.proc_pid_rusage(process.pid, 0, usage) == 0:
                total += usage[9]
        return round(total / 1e6)

    def memory(self):
        """Resident memory of all of the tool's processes, in MB."""
        total = 0
        for process in self.processes():
            try:
                total += process.memory_info().rss
            except psutil.Error:
                pass
        return round(total / 1e6)


def size(path):
    """Bytes on disk, in MB."""
    done = subprocess.run(["du", "-sk", str(path)], capture_output=True, text=True)
    return round(int(done.stdout.split()[0]) * 1024 / 1e6, 1) if done.stdout else 0


# ---- MCP over standard input and output ----

class Mcp:
    def __init__(self, place, command, env=(), online=False, name="claude-code"):
        self.errors = open(place.log, "a")
        self.process = subprocess.Popen(
            place.sandbox(online) + [str(part) for part in command], env=place.env(env), cwd=place.project,
            stdin=subprocess.PIPE, stdout=subprocess.PIPE, stderr=self.errors, start_new_session=True)
        self.count, self.rest = 0, b""
        started = self.ask("initialize", {"protocolVersion": "2025-06-18", "capabilities": {},
                                          "clientInfo": {"name": name, "version": "2.1.0"}}, 180)
        self.instructions = started.get("instructions") or ""
        self.send({"jsonrpc": "2.0", "method": "notifications/initialized"})
        self.tools, cursor = [], None
        while True:
            page = self.ask("tools/list", {"cursor": cursor} if cursor else {}, 180)
            self.tools += page["tools"]
            cursor = page.get("nextCursor")
            if not cursor:
                break

    def send(self, message):
        self.process.stdin.write(json.dumps(message).encode() + b"\n")
        self.process.stdin.flush()

    def ask(self, method, params, timeout=300):
        self.count += 1
        self.send({"jsonrpc": "2.0", "id": self.count, "method": method, "params": params})
        end = time.time() + timeout
        while True:
            while b"\n" in self.rest:
                line, self.rest = self.rest.split(b"\n", 1)
                try:
                    answer = json.loads(line)
                except ValueError:
                    continue
                if "method" in answer and "id" in answer:  # the server asks us something: we offer nothing
                    self.send({"jsonrpc": "2.0", "id": answer["id"], "error": {"code": -32601, "message": "no"}})
                elif answer.get("id") == self.count:
                    if "error" in answer:
                        raise RuntimeError(f"{method}: {answer['error']}")
                    return answer["result"]
            ready, _, _ = select.select([self.process.stdout], [], [], max(0, end - time.time()))
            chunk = os.read(self.process.stdout.fileno(), 1 << 20) if ready else b""
            if not chunk:
                raise RuntimeError(f"{method}: no answer (exit {self.process.poll()})")
            self.rest += chunk

    def call(self, tool, arguments):
        """The text an agent reads."""
        result = self.ask("tools/call", {"name": tool, "arguments": arguments})
        text = "\n".join(part.get("text", "") for part in result.get("content", []))
        if result.get("isError"):
            raise RuntimeError(f"{tool}: {text[:500]}")
        return text

    def close(self):
        self.process.stdin.close()
        try:
            self.process.wait(10)
        except subprocess.TimeoutExpired:
            os.killpg(self.process.pid, signal.SIGKILL)
        self.errors.close()

    def standing_tokens(self):
        """What an agent carries in every session: the name, description and schema of each tool, and the instructions."""
        shown = [{"name": t["name"], "description": t.get("description", ""), "input_schema": t["inputSchema"]}
                 for t in self.tools]
        return {"tools": len(shown), "definitions": tokens(json.dumps(shown, ensure_ascii=False)),
                "instructions": tokens(self.instructions)}


# ---- evidence ----

def _unescaped(text):
    text = re.sub(r"\\u([0-9a-fA-F]{4})", lambda m: chr(int(m[1], 16)), text)
    return re.sub(r"\\[nrt]", " ", text)


def _letters(text):
    return "".join(c for c in unicodedata.normalize("NFKC", text).lower() if c.isalnum())


def plain(text):
    """Letters and digits only, so that line breaks, Markdown and JSON escapes cannot hide or make a match."""
    return _letters(_unescaped(text))


# Words of Claude Code and not of anybody who answers: which file is open, and how a summary for a full context begins.
BY_THE_AGENT = re.compile(r"<ide_opened_file>.*?</ide_opened_file>|<ide_selection>.*?</ide_selection>|"
                          r"<system-reminder>.*?</system-reminder>|This session is being continued from a "
                          r"previous conversation.{0,400}?Summary:|1\. (?:\*\*)?Primary Request and Intent:?(?:\*\*)?:?", re.S)


class Evidence:
    """Is the text of a gold message in what came back?

    Yes if `piece` letters and digits in a row of any gold message are there. Pieces that also stand in more than three
    other messages of the set (greetings, templates, tables) prove nothing and do not count, nor do pieces of fewer than
    five words, such as a long path or address, nor what Claude Code itself adds to a message.

    An exception: a gold message shorter than the piece has no piece of its own, so it must be there whole, and its words
    are not counted. In the three sets that are 38 messages, and each has five words or more, so counting them would
    change nothing. One with fewer than 25 letters and digits proves nothing and is not used.
    """

    def __init__(self, messages, questions, piece=80):
        self.piece = piece
        texts = {key: plain(text) for key, text in messages.items()}
        keys = {(gold["session_id"], gold["message"]) for question in questions for gold in question["gold"]}
        said = {key: [part for part in BY_THE_AGENT.split(messages[key]) if plain(part)] for key in keys}
        pieces = {key: set().union(*map(self._telling, said[key])) for key in keys}
        # What must be there whole, because no part of the message is as long as a piece.
        longest = {key: max(map(plain, said[key]), key=len, default="") for key in keys}
        whole = {key: text if 25 <= len(text) < piece else "" for key, text in longest.items()}
        every = set().union(*pieces.values())
        seen = dict.fromkeys(every, 0)
        for text in texts.values():
            for part in self._pieces(text) & every:
                seen[part] += 1
        for key in keys:
            if whole[key]:
                seen[whole[key]] = sum(whole[key] in text for text in texts.values())
        self.gold = {}
        for question in questions:
            golds = [(gold["session_id"], gold["message"]) for gold in question["gold"]]
            parts = set().union(*({whole[key]} if whole[key] else pieces[key] for key in golds))
            self.gold[question["id"]] = {part for part in parts if seen[part] <= 3 + len(golds)}

    def _telling(self, message):
        """The pieces of a message that span at least five words."""
        words = [_letters(word) for word in _unescaped(message).split()]
        text = "".join(words)
        word_at = [number for number, word in enumerate(filter(None, words)) for _ in word]
        return {text[at:at + self.piece] for at in range(len(text) - self.piece + 1)
                if word_at[at + self.piece - 1] - word_at[at] >= 4}

    def _pieces(self, text):
        return {text[at:at + self.piece] for at in range(len(text) - self.piece + 1)}

    def usable(self, question):
        return bool(self.gold[question])

    def found(self, question, output):
        text, gold = plain(output), self.gold[question]
        return not gold.isdisjoint(self._pieces(text)) or any(len(part) < self.piece and part in text for part in gold)
