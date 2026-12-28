"""ai-memory 3.8.3, https://github.com/akitaonrails/ai-memory

Install: the macOS archive of the release, checked against its .sha256, as install.sh does.
Past sessions: `ai-memory backfill`, the documented import of sessions from before the install (docs/cookbook.md). By
itself it takes the newest 25 sessions of an empty project and sees at most 200, so every session is named with
`--session`, which the docs give for older ones. Default settings: no language model, local all-MiniLM-L6-v2 embeddings,
which work from the second start on, after the download. `ai-memory-e5` uses the multilingual model the docs offer.
For each file that a tool call names, it looks there for privacy settings, within a time limit. Some sessions were recorded
on Linux, and macOS takes long to say that nothing is under /home, so the limit ran out by chance: tool calls lost their
text, or the import of a session stopped with "dropped_policy". So its copy of the transcripts says /Users/ for /home/.
MCP: the session-aware `mcp-bridge` that `install-mcp --client claude-code --session-aware` registers.
"""
import json
import os
import re
import time
import uuid
from collections import Counter
from concurrent.futures import ThreadPoolExecutor

from adapters import Tool, parsed
from adapters.ripgrep import COMMON
from harness import TOOLS


class AiMemory(Tool):
    id, title, version = "ai-memory", "ai-memory", "3.8.3"
    binary = TOOLS / "ai-memory/ai-memory"
    base, settings = 49500, ""
    models = ["Library/Application Support/ai-memory/models"]
    install = ["mkdir -p $TOOLS/ai-memory && cd $TOOLS/ai-memory && curl -sfLO https://github.com/akitaonrails/ai-memory/"
               "releases/download/v3.8.3/ai-memory-macos-aarch64.tar.gz && curl -sfLO https://github.com/akitaonrails/"
               "ai-memory/releases/download/v3.8.3/ai-memory-macos-aarch64.tar.gz.sha256 && shasum -a 256 -c *.sha256 && "
               "tar xzf *.tar.gz"]

    def __init__(self, name):
        super().__init__(name)
        self.seen = Counter()
        self.port = self.base + ["funes-memory", "sharegpt-en", "swe-chat-pt"].index(name)
        self.url = f"http://127.0.0.1:{self.port}"
        self.env = {"AI_MEMORY_SERVER_URL": self.url, "CLAUDE_CODE_SESSION_ID": str(uuid.uuid4())}
        self.moved()

    def moved(self):
        self.folder = self.place.home / "Library/Application Support/ai-memory"

    def serve(self, online=False):
        self.place.start([self.binary, "serve", "--transport", "http", "--bind", f"127.0.0.1:{self.port}"], self.env, online)
        self.wait_for_port(self.port)

    def ingest(self):
        self.place.run([self.binary, "init"], self.env)
        if self.settings:
            config = self.folder / "config.toml"
            config.write_text(self.settings + (config.read_text() if config.exists() else ""))
        for _ in range(5):  # it fetches its model at the start, and does without one if that fails
            self.serve(online=True)
            for _ in range(180):
                if list(self.folder.glob("models/*/config.json")) and not list(self.folder.glob("models/*/*.part*")):
                    break
                time.sleep(1)
            time.sleep(3)
            self.place.stop()
            if list(self.folder.glob("models/*/*.safetensors")):
                break
        else:
            raise RuntimeError("no model")
        self.serve()
        files = sorted((self.place.home / ".claude/projects").glob("*/*.jsonl"))
        for file in files:
            when, text = file.stat().st_mtime, file.read_text()
            file.write_text(text.replace("/home/", "/Users/"))
            os.utime(file, (when, when))
        sessions = [file.stem for file in files]

        def take(session):
            for tries in range(5):
                try:
                    said = self.place.run([self.binary, "backfill", "--force", "--session", session, "--json"], self.env)
                    return {**json.loads(said), "tried_again": tries}
                except RuntimeError as error:
                    if "keeping transcript" not in str(error):
                        raise
            return {"failed_sessions": 1, "tried_again": tries}
        with ThreadPoolExecutor(4) as pool:
            reports = list(pool.map(take, sessions))
        self.settle()
        self.waited = 13  # 10 here and 3 before the restart
        status = self.place.run([self.binary, "status"], self.env)
        self.place.stop()
        count = {key: sum(report.get(key) or 0 for report in reports)
                 for key in ("imported_sessions", "imported_events", "skipped_for_cap", "failed_sessions", "tried_again")}
        return json.dumps(count) + " | " + " ".join(status.split())[:600]

    def settle(self):
        """Waits until the server has nothing left to embed: until it is idle for ten seconds."""
        quiet = 0
        while quiet < 10:
            before = sum(sum(p.cpu_times()[:2]) for p in self.place.processes())
            time.sleep(1)
            quiet = quiet + 1 if sum(sum(p.cpu_times()[:2]) for p in self.place.processes()) - before < 0.05 else 0

    def command(self):
        return [self.binary, "mcp-bridge", "--server-url", self.url]

    # Its instructions: a client whose session the hooks did not announce passes workspace and project, the folder's name,
    # with every call. Without them it finds nothing, because the bridge cannot tell which project is meant.
    scope = {"workspace": "default", "project": "app"}

    def query(self, question):
        self.words = question if self.set == "sharegpt-en" else self.telling(question)
        return "memory_query", {"query": question, **self.scope}

    def telling(self, question):
        """The question's two rarest words in these sessions: what an agent that knows the subject would pick."""
        if not self.seen:
            for file in (self.place.home / ".claude/projects").glob("*/*.jsonl"):
                for line in open(file, errors="ignore"):
                    self.seen.update(set(re.findall(r"\w+", line.lower())))
        words = [word for word in dict.fromkeys(re.findall(r"\w+", question.lower()))
                 if len(word) > 1 and word not in COMMON and self.seen[word]]
        return " ".join(sorted(words, key=self.seen.get)[:2]) or question

    def more(self, text):
        """A hit is the page of a session, with each reply cut short. The words are in the session's observations.

        The tool lists the matching ones in order of time and takes any word as a match. The whole question then gives
        the start of the session. We tried 21 ways to ask on the two sets with long sessions and use the one that found
        most: the two rarest words, five observations a session. In the short chats of sharegpt-en the whole question
        finds more (94, three rare words 82), so there we use that."""
        limit = {} if self.set == "sharegpt-en" else {"limit": 5}
        for hit in (parsed(text) or {}).get("hits", []):
            path = hit.get("path") or ""
            if path.startswith("sessions/"):
                yield "memory_read_session_observations", {"session_id": path[9:-3], "query": self.words, **limit, **self.scope}
            elif path:
                yield "memory_read_page", {"path": path, **self.scope}

    def is_empty(self, text):
        answer = parsed(text) or {}
        return not any(answer.get(key) for key in ("hits", "raw_hits", "global_scope_hits"))


class AiMemoryE5(AiMemory):
    id, title = "ai-memory-e5", "ai-memory with multilingual-e5-small"
    base, settings = 49510, 'embedding_model = "intfloat/multilingual-e5-small"\n'
