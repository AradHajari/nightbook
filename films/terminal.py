"""Types into a real terminal and keeps what it prints, as JSON: terminal.py <columns> <typed line> [<question> <answer>]...

Each answer is typed when its question appears. Ends when the shell asks for the next command."""

import json, os, pty, select, struct, sys, fcntl, termios

columns, line, *talk = sys.argv[1:]
child, screen = pty.fork()
if child == 0:
    os.environ.update(PS1="$ ", TERM="dumb", BASH_SILENCE_DEPRECATION_WARNING="1")
    # Without this the person's own browser would open in the middle of the film.
    rule = '(version 1)(allow default)(deny process-exec (literal "/usr/bin/open") (literal "/usr/bin/osascript"))'
    os.execv("/usr/bin/sandbox-exec", ["sandbox-exec", "-p", rule, "/bin/bash", "--norc", "--noprofile", "--noediting"])
fcntl.ioctl(screen, termios.TIOCSWINSZ, struct.pack("HHHH", 24, int(columns), 0, 0))

events = []


def wait_for(ending):
    """Reads until the screen ends like this, and keeps it."""
    seen = ""
    while not seen.endswith(ending):
        if not select.select([screen], [], [], 60)[0]:
            sys.exit(f"Waited too long for {ending!r} after {seen!r}")
        seen += os.read(screen, 4096).decode()
    events.append({"kind": "printed", "text": seen.replace("\r\n", "\n")})


def type_in(text):
    os.write(screen, (text + "\n").encode())
    echo = ""
    while not echo.endswith("\r\n"):
        echo += os.read(screen, 1).decode()
    events.append({"kind": "typed", "text": text})


wait_for("$ ")
type_in(line)
for question, answer in zip(talk[::2], talk[1::2]):
    wait_for(question)
    type_in(answer)
wait_for("$ ")
os.write(screen, b"exit\n")
print(json.dumps(events))
