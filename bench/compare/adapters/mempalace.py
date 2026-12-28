"""MemPalace 3.12.1, https://github.com/MemPalace/mempalace

Install: the PyPI package in an environment of its own (README, "Direct CLI setup").
Past sessions: `mempalace mine ~/.claude/projects/ --mode convos` (README, "Quickstart").
`--no-llm`, because `init` otherwise asks a local Ollama, if one runs, to help; nothing here may depend on that.
The default model is all-MiniLM-L6-v2, English only. The README recommends `embeddinggemma`, which knows 100 languages:
`mempalace-gemma` is the same with that model.
"""
from adapters import Tool, parsed
from harness import TOOLS


class MemPalace(Tool):
    id, title, version = "mempalace", "MemPalace", "3.12.1"
    bin = TOOLS / "mempalace/bin"
    model = []
    models = [".cache/chroma", ".cache/huggingface"]
    install = ["uv venv --python 3.12 $TOOLS/mempalace && uv pip install -p $TOOLS/mempalace/bin/python mempalace==3.12.1"]

    def ingest(self):
        self.place.run([self.bin / "mempalace", "init", self.place.project, "--yes", "--no-llm", *self.model], online=True)
        said = self.place.run([self.bin / "mempalace", "mine", self.place.home / ".claude/projects", "--mode", "convos"],
                              online=True, timeout=6 * 3600)
        return " ".join(said.split())[-500:]

    def command(self):
        return [self.bin / "mempalace-mcp"]

    def query(self, question):
        return "mempalace_search", {"query": question[:250]}

    def more(self, text):
        for hit in (parsed(text) or {}).get("results", []):
            if hit.get("drawer_id"):
                yield "mempalace_get_drawer", {"drawer_id": hit["drawer_id"]}

    def is_empty(self, text):
        return not (parsed(text) or {}).get("results")


class MemPalaceGemma(MemPalace):
    id, title = "mempalace-gemma", "MemPalace with EmbeddingGemma"
    model = ["--embedding-model", "embeddinggemma"]
