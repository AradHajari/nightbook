"""One file per tool. Each says how the tool is installed, takes in the sessions and is asked, and nothing else."""
import json
import socket
import time

from harness import Mcp, Place


class Tool:
    id = title = version = ""
    store_of = None    # another adapter whose store this one asks
    port = None
    install = []       # the commands, as the project's docs give them
    env = {}
    models = []        # what it downloads once, as patterns in its home folder
    waited = 0         # seconds of the last import in which the adapter only made sure that nothing happens any more

    def __init__(self, name):
        self.set = name
        self.place = Place(self.store_of or self.id, name)
        self.mcp = None
        self.server = None

    # -- to fill in ----
    def ingest(self):
        """Takes in the transcripts under the home folder. Returns what the tool says it holds."""
        raise NotImplementedError

    def command(self):
        """The MCP server, as the tool registers it with an agent."""
        raise NotImplementedError

    def query(self, question):
        """The call an agent makes: the tool's own search, with nothing but the question."""
        raise NotImplementedError

    def more(self, text):
        """Calls that open the hits in `text`, best first, as the tool's docs tell the agent to."""
        return []

    def ends(self, text):
        """Where each hit ends in the answer, in the tool's own order. For cutting answers at whole hits."""
        return json_ends(text)

    def is_empty(self, text):
        """Did the tool say that it has nothing?"""
        raise NotImplementedError

    def is_doubtful(self, text):
        """Did the tool say of this whole answer that it may not answer the question?"""
        return False

    def serve(self, online=False):
        """Starts what must run besides the MCP server."""

    def moved(self):
        """The home folder is another one now."""

    # -- the same for all ----
    def start(self, online=False):
        self.serve(online)
        self.mcp = Mcp(self.place, self.command(), self.env, online)

    def ask(self, question):
        text = self.mcp.call(*self.query(question))
        if text.lower().startswith(("recall error", "error:")):
            raise RuntimeError(text[:300])
        return text

    def stop(self):
        if self.mcp:
            self.mcp.close()
        self.mcp = None
        self.place.stop()

    def wait_for_port(self, port, seconds=180):
        end = time.time() + seconds
        while time.time() < end:
            with socket.socket() as probe:
                if probe.connect_ex(("127.0.0.1", port)) == 0:
                    return
            time.sleep(0.2)
        raise RuntimeError(f"{self.id}: nothing on port {port}")


def json_ends(text):
    """Where each hit of a JSON answer ends: every element of the outer list, or of the lists one level down. An answer
    that the tool itself cut short is read as far as it goes."""
    read, ends = json.JSONDecoder(strict=False).raw_decode, []

    def after(at, skip=" \t\r\n,:"):
        while at < len(text) and text[at] in skip:
            at += 1
        return at

    def elements(at):
        at = after(at + 1)
        while text[at] != "]":
            at = read(text, at)[1]
            ends.append(at)
            at = after(at)
        return at + 1
    try:
        at = after(0)
        if text[at] == "[":
            elements(at)
        elif text[at] == "{":
            at = after(at + 1)
            while text[at] != "}":
                at = after(read(text, at)[1])  # the name
                at = after(elements(at) if text[at] == "[" else read(text, at)[1])
    except (ValueError, IndexError):
        pass
    return ends


def parsed(text):
    try:
        return json.loads(text)
    except ValueError:
        return None
