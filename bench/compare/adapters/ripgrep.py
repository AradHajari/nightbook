"""An agent's own means: ripgrep 16.0.0 over the raw session files. No index, no model, nothing to install for most agents.

The question's words without the common ones are searched in any letter case. Every message that has one is a hit, shown as
up to three pieces of 200 characters either side of a match, with its time, file and line. `rg-newest` shows the newest
messages first, `rg-best` those with the most different words first, then the newest. Both stop at 4,000 tokens.
"""
import re
import subprocess
from collections import defaultdict

from adapters import Tool
from harness import TOOLS, first_tokens

COMMON = set("""a about after all also an and any are as at be been before but by can could did do does for from had has
have how if in into is it its many much no not of on one only or other our out over said same should so some such than that
the their them then there these they this those to up use used using was way we were what when where which while who why
will with would you your a ao aos as com como da das de do dos e em entre era essa esse esta este foi foram isso mais mas
na nas no nos o os ou para pela pelo por porque qual quais quando que quem se sem ser seu sua são só também tem uma um você
the per via given gave named""".split())


class RgBest(Tool):
    id, title, version = "rg-best", "ripgrep, most words first", "16.0.0"
    store_of = "rg"
    binary = TOOLS / "ripgrep/rg"
    newest = False
    install = ["mkdir -p $TOOLS/ripgrep && cd $TOOLS/ripgrep && curl -sfL https://github.com/BurntSushi/ripgrep/releases/"
               "download/16.0.0/ripgrep-16.0.0-aarch64-apple-darwin.tar.gz | tar xz --strip-components 1"]

    def ingest(self):
        return "nothing to do"

    def start(self, online=False):
        self.folder = self.place.home / ".claude/projects"

    def stop(self):
        pass

    def ask(self, question):
        words = [word for word in dict.fromkeys(re.findall(r"\w+", question.lower())) if word not in COMMON and len(word) > 1]
        done = subprocess.run([self.binary, "-i", "-o", "-n", "-b", "--no-heading", "--sortr", "modified",
                               r"\b(?:" + "|".join(map(re.escape, words)) + r")\b", "."],
                              cwd=self.folder, capture_output=True, text=True, errors="ignore")
        places = defaultdict(list)  # (file, line) → where the words are, in bytes
        for match in filter(None, done.stdout.split("\n")):
            file, line, at, word = match.split(":", 3)
            places[file, int(line)].append((int(at), word.lower()))
        order = {file: at for at, file in enumerate(dict.fromkeys(file for file, _ in places))}

        def rank(hit):
            count = len({word for _, word in places[hit]})
            return (0 if self.newest else -count, order[hit[0]], -hit[1])
        out, length = [], 0
        for hit in sorted(places, key=rank):
            pieces = []
            with open(self.folder / hit[0], "rb") as file:
                end = -1
                for at, word in places[hit]:
                    if at > end and len(pieces) < 3:  # pieces do not overlap
                        file.seek(max(0, at - 200))
                        piece = file.read(400 + len(word)).decode(errors="ignore")
                        before = piece[:min(at, 200)].rfind("\n") + 1  # stay on the line
                        pieces.append(piece[before:].split("\n")[0])
                        end = at + 400
            out.append(f"{hit[0]}:{hit[1]}: " + " … ".join(pieces))
            length += len(out[-1])
            if length > 24000:
                break
        return first_tokens("\n".join(out), 4000)

    def ends(self, text):
        return [at for at, c in enumerate(text) if c == "\n"] + [len(text)] * bool(text)

    def is_empty(self, text):
        return not text


class RgNewest(RgBest):
    id, title = "rg-newest", "ripgrep, newest first"
    newest = True
