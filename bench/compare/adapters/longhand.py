"""Longhand 1.3.2, https://github.com/Wynelson94/longhand

Install: the PyPI package, with one change. On 27 December 2026 a fresh `pip install longhand` gets tokenizers 1.0.1,
which its chromadb 0.6.3 cannot use: every file then fails with "'tokenizers.Tokenizer' object has no attribute
'enable_truncation'". `tokenizers<1` repairs it. Past sessions: `longhand ingest`. No telemetry (README).
`recall` is the tool its README says to use first; `longhand-search` asks its other search, `search`.
"""
import re

from adapters import Tool, parsed
from harness import TOOLS


class Longhand(Tool):
    id, title, version = "longhand", "Longhand", "1.3.2"
    binary = TOOLS / "longhand/bin/longhand"
    models = [".cache/chroma"]
    install = ["uv venv --python 3.12 $TOOLS/longhand && uv pip install -p $TOOLS/longhand/bin/python longhand==1.3.2 'tokenizers<1'"]

    def ingest(self):
        said = self.place.run([self.binary, "ingest"], online=True)
        return " ".join(said.split())[-200:]

    def command(self):
        return [self.binary, "mcp-server"]

    def query(self, question):
        return "recall", {"query": question}

    def query_open(self, session):
        """Its `search` tool says how to read a match with what surrounds it: name the session and pass context_events."""
        return "search", {"query": self.question, "session_id": session, "context_events": 2, "limit": 3}

    def more(self, text):
        for session in dict.fromkeys(re.findall(r'"session_id": "([^"]+)"', text)):
            yield self.query_open(session)

    def ask(self, question):
        self.question = question
        return super().ask(question)

    def is_empty(self, text):
        answer = parsed(text)
        return isinstance(answer, dict) and not answer.get("episodes") and not answer.get("segments") \
            and "No matching" in answer.get("narrative", "No matching")


class LonghandSearch(Longhand):
    id, title = "longhand-search", "Longhand, search"
    store_of = "longhand"

    def query(self, question):
        return "search", {"query": question}

    def is_empty(self, text):
        return text.strip() in ("[]", "")
