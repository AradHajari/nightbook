"""Funes 1.15.0, https://github.com/huggingface/funes

Install: the prebuilt macOS binary of the release, checked against SHA256SUMS (docs/installation.md).
Past sessions: the documented route for transcripts from an archive (docs/add.md, "Converting by hand"): the converter of
the Claude integration, then `funes index`. It makes the same turns as `funes add claude`, which would also register
hooks. For Portuguese sessions the docs say to create the memory with `--multilingual` (docs/index.md).
Telemetry: DO_NOT_TRACK=1, as the README says.
"""
import re
from concurrent.futures import ThreadPoolExecutor

from adapters import Tool
from harness import ROOT, TOOLS


class Funes(Tool):
    id, title, version = "funes", "Funes", "1.15.0"
    binary = TOOLS / "funes/funes"
    convert = ROOT / "src/funes-integrations/claude/claude-plugin/funes/convert"
    models = [".cache/huggingface"]
    install = [
        "mkdir -p $TOOLS/funes && cd $TOOLS/funes && curl -sfLO https://github.com/huggingface/funes/releases/download/"
        "v1.15.0/funes-arm64-apple-darwin && curl -sfLO https://github.com/huggingface/funes/releases/download/v1.15.0/"
        "SHA256SUMS && grep arm64-apple SHA256SUMS | shasum -a 256 -c && mv funes-arm64-apple-darwin funes && chmod +x funes",
        "git clone -q https://github.com/huggingface/funes-integrations $ROOT/src/funes-integrations && "
        "git -C $ROOT/src/funes-integrations checkout -q 30837b3d4d7d2ee95ca379b9681276dc4264588f",
    ]

    def ingest(self):
        imports = self.place.home / "imports"
        imports.mkdir()
        files = sorted((self.place.home / ".claude/projects").glob("*/*.jsonl"))
        with ThreadPoolExecutor(6) as pool:
            list(pool.map(lambda f: self.place.run([self.convert, f, imports / f"{f.stem}.funes.jsonl"]), files))
        language = ["--multilingual"] if self.set.endswith(("-pt", "-zh")) else []
        said = self.place.run([self.binary, "index", imports, "--yes", *language], online=True)
        self.start(online=True)  # the first recall downloads the reranker
        self.ask("What was decided?")
        self.stop()
        return said.strip().splitlines()[-1] + " | " + " ".join(self.place.run([self.binary, "status"]).split())[:400]

    def command(self):
        return [self.binary, "mcp"]

    def query(self, question):
        return "recall", {"query": question}

    def more(self, text):
        for session, first, last in re.findall(r"→ get (\S+) --from (\d+) --to (\d+)", text):
            yield "get", {"session_id": session, "from": int(first), "to": int(last)}

    def ends(self, text):
        return [found.start() for found in re.finditer(r"\n---\n(?=\[\d{4}-|if these miss)", text)]

    def is_empty(self, text):
        return text.startswith("no results")


class FunesText(Funes):
    """The same store, asked as the Claude plugin's skill tells the agent to when it looks for conclusions or decisions."""
    id, title = "funes-text", "Funes, text only"
    store_of = "funes"

    def query(self, question):
        return "recall", {"query": question, "block_type": "text"}
