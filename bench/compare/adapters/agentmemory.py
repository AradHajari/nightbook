"""agentmemory 0.9.40, https://github.com/rohitg00/agentmemory

Install: the npm package. Keyless mode, the default. Past sessions: `agentmemory import-jsonl` (README, "Session Replay").
It takes at most 1,000 files a run and says to batch by folder, so the transcripts are put in folders of 1,000.
MCP: the published `@agentmemory/mcp` shim in front of the running server, with all tools, the default.
Two searches exist. `memory_recall` returns text and is what is scored for one call. For open questions its recall skill
says to call `memory_smart_search` and then to expand hits: `agentmemory-smart` does that.
"""
import json
import time
import urllib.request

from adapters import Tool, parsed
from harness import TOOLS, Mcp


class AgentMemory(Tool):
    id, title, version = "agentmemory", "agentmemory", "0.9.40"
    binary = TOOLS / "agentmemory/node_modules/.bin/agentmemory"
    env = {"CI": "1", "III_TELEMETRY_ENABLED": "false", "AGENTMEMORY_FORCE_PROXY": "1"}
    models = [".agentmemory/bin"]  # its engine
    settings = ""
    instance = 1
    batch = 1000
    install = ["npm install --prefix $TOOLS/agentmemory @agentmemory/agentmemory@0.9.40 @agentmemory/mcp@0.9.40"]

    def __init__(self, name):
        super().__init__(name)
        self.number = self.instance * 3 + ["funes-memory", "sharegpt-en", "swe-chat-pt"].index(name)
        self.port = 3111 + 100 * self.number
        self.env = {**self.env, "AGENTMEMORY_URL": f"http://localhost:{self.port}"}

    def index(self):
        """The state of the search index, from the server's own status page."""
        secret = self.place.home / f"Library/Application Support/agentmemory/instance-{self.number}/secret"
        ask = urllib.request.Request(f"http://localhost:{self.port}/agentmemory/status",
                                     headers={"Authorization": "Bearer " + secret.read_text().strip()})
        with urllib.request.urlopen(ask, timeout=60) as answer:
            return json.load(answer)["index"]

    def serve(self, online=False):
        folder = self.place.home / ".agentmemory"
        folder.mkdir(exist_ok=True)
        if self.settings:
            (folder / ".env").write_text(self.settings)
        self.place.start([self.binary, "--instance", self.number], self.env, online)
        self.wait_for_port(self.port, 300)
        for _ in range(300):  # the port opens first, then the service answers, then it builds its keyword index anew
            try:
                if not self.index()["keywordRebuildRunning"]:
                    return
            except (OSError, KeyError):
                pass
            time.sleep(1)
        raise RuntimeError("agentmemory did not start")

    def ingest(self):
        root = self.place.home / ".claude/projects"
        folder = next(root.iterdir())
        files = sorted(folder.glob("*.jsonl"))
        batches = [folder]
        for at in range(self.batch, len(files), self.batch):
            batches.append(root / f"{folder.name}-{at // self.batch}")
            batches[-1].mkdir()
            for file in files[at:at + self.batch]:
                file.rename(batches[-1] / file.name)
        self.serve(online=True)
        said = [self.take(batch) for batch in batches]
        index = self.settle()
        status = self.place.run([self.binary, "status", "--instance", self.number], self.env)
        self.place.stop()
        return " | ".join([line.strip() for text in said for line in text.splitlines() if "imported" in line]
                          + [f"index: {index['bm25Documents']} by keyword, {index['vectorDocuments']} by meaning",
                             " ".join(status.split())[-600:]])

    def take(self, batch):
        return self.place.run([self.binary, "import-jsonl", batch, "--max-files", "1000", "--instance", self.number], self.env,
                              online=True)

    def settle(self):
        return self.index()

    def start(self, online=False):
        self.serve(online)
        for left in range(60, -1, -1):  # the port is open some seconds before the tools are there
            try:
                self.mcp = Mcp(self.place, self.command(), self.env, online)
                return
            except RuntimeError:
                if not left:
                    raise
                time.sleep(2)

    def command(self):
        return [TOOLS / "agentmemory/node_modules/.bin/agentmemory-mcp"]

    def query(self, question):
        return "memory_recall", {"query": question}

    def is_empty(self, text):
        answer = parsed(text) or {}
        return not answer.get("results") and not answer.get("lessons")


class AgentMemorySmart(AgentMemory):
    id, title = "agentmemory-smart", "agentmemory, smart search"
    store_of = "agentmemory"

    def query(self, question):
        return "memory_smart_search", {"query": question}

    def more(self, text):
        for hit in (parsed(text) or {}).get("results", []):
            seen = hit.get("observation") or hit
            yield "memory_smart_search", {"expandIds": [{"obsId": seen.get("id") or seen.get("obsId"),
                                                         "sessionId": hit.get("sessionId")}]}


class AgentMemoryLocal(AgentMemory):
    """With the README's one-line option for meaning: EMBEDDING_PROVIDER=local.

    The model is kept in a cache inside the npm package, so the tool may write there. (Without that it fetches the model
    again for every batch until the host refuses, and then quietly stores no vectors.)
    """
    id, title = "agentmemory-local", "agentmemory with local embeddings"
    settings = "EMBEDDING_PROVIDER=local\n"
    instance = 5

    def __init__(self, name):
        super().__init__(name)
        self.batch = 25 if name == "sharegpt-en" else 1
        self.moved()

    def moved(self):
        cache = TOOLS / "agentmemory/node_modules/@huggingface/transformers/.cache"
        cache.mkdir(exist_ok=True)
        self.place.writable = [cache]

    def take(self, batch):
        """The command gives up after two minutes, but the server goes on. So we wait for it."""
        try:
            return super().take(batch)
        except RuntimeError as error:
            if "timed out after" not in str(error):
                raise
        self.settle()
        return ""

    def settle(self):
        """Waits until every entry has its vector."""
        before, quiet = None, 0
        while quiet < 12:
            time.sleep(5)
            index = self.index()
            now = index["bm25Documents"], index["vectorDocuments"]
            quiet = quiet + 1 if now == before else 0
            before = now
            if quiet >= 2 and now[0] == now[1]:
                return index
        raise RuntimeError(f"not everything has a vector: {index}")

    def serve(self, online=False):
        super().serve(online)
        index = self.index()
        if index["vectorDocuments"] != index["bm25Documents"]:
            raise RuntimeError(f"not everything has a vector: {index}")
