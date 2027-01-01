"""Vixi Memory, this repository, https://github.com/AradHajari/vixi-memory. What was measured is 0.1.0, which was called
Nightbook. So its command, this file and the files in results/ say `nightbook`.

Install: `cargo build --release` at the tag of the release. Past sessions: it reads the agents' own files
by itself once it runs; `nightbook mcp` starts it. Asked over `nightbook mcp` like any agent.
"""
import json
import re
import time

from adapters import Tool
from harness import TOOLS


class Nightbook(Tool):
    id, title, version = "nightbook", "Vixi Memory", "0.1.0"
    binary = TOOLS / "nightbook/nightbook"
    models = [".nightbook/models"]
    install = ["git clone -q https://github.com/AradHajari/vixi-memory $ROOT/src/nightbook && git -C $ROOT/src/nightbook checkout -q v0.1.0",
               "cargo build --release --manifest-path $ROOT/src/nightbook/Cargo.toml --target-dir $ROOT/work/target && "
               "mkdir -p $TOOLS/nightbook && cp $ROOT/work/target/release/nightbook $TOOLS/nightbook/"]

    def ingest(self):
        self.start(online=True)
        last = None
        while True:  # until all is read, the models are there and every passage is embedded
            time.sleep(2)
            status = " ".join(self.place.run([self.binary, "status"]).split())
            if "Search understands meaning." in status and status == last and not status.startswith("0 "):
                break
            last = status
        self.waited = 2
        self.place.run([self.binary, "stop"])
        self.stop()
        return status

    def command(self):
        return [self.binary, "mcp"]

    def query(self, question):
        return "recall", {"query": question, "chats": True}

    def more(self, text):  # `[k3ts8x2m:4]`: the match is in passage 4 of that message, and `read` opens it there
        for found in dict.fromkeys(re.findall(r"\[([0-9a-z]{6,12}(?::\d+)?)\]", text)):
            yield "read", {"id": found}

    def ends(self, text):  # a session's heading belongs to the first of its messages
        starts = [found.start() for found in re.finditer(r"\n(?:\n[^\n]+ · [^\n]+\n)?\[[0-9a-z]{6,12}(?::\d+)?\] ", text)]
        return [*starts[1:], len(text)] if starts else []

    def is_doubtful(self, text):
        return "Weak matches: they may not answer this." in text

    def is_empty(self, text):
        return text.startswith("Nothing ")


class NightbookMost(Nightbook):
    """The same store, asked for as much as `recall` gives: its `budget` argument goes up to 4,000 tokens."""
    id, title = "nightbook-4000", "Vixi Memory, budget 4,000"
    store_of = "nightbook"

    def query(self, question):
        return "recall", {"query": question, "chats": True, "budget": 4000}


class NightbookBefore(Nightbook):
    """Vixi Memory before its search was tuned, partly on these very questions: how much did that help? This version is from
    before it was published, so it cannot be installed. The class is here for the tables."""
    id, title, version = "nightbook-before", "Vixi Memory before tuning", "before 0.1.0"
    binary = TOOLS / "nightbook-before/nightbook"
    install = []
