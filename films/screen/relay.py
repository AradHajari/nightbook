"""Runs in the terminal of the take: relay.py <folder>. Starts what <folder>/command.json says, as if it was typed here.

What is written to <folder>/type.txt goes to it letter by letter, as from a keyboard. So nothing has to be typed on the
computer itself. Every size and every picture of the terminal is passed on as it is, but for the line that says how much
of the plan of the person who films is used."""

import fcntl, json, os, pty, re, select, signal, sys, termios, time, tty

PLAN = re.compile(rb"((?:\x1b\[[\d;?]*[A-Za-z])?)([^\x1b\r\n]*(?:used \d+%|(?:weekly|hour|usage) limit)[^\x1b\r\n]*)")

folder = sys.argv[1]
with open(f"{folder}/command.json") as file:
    said = json.load(file)
child, inner = pty.fork()
if child == 0:
    os.chdir(said["folder"])
    # The size of the terminal has to be known before the first picture.
    time.sleep(0.3)
    os.execvpe(said["command"][0], said["command"], said["env"])


def same_size(*_):
    size = fcntl.ioctl(sys.stdout, termios.TIOCGWINSZ, b"\0" * 8)
    fcntl.ioctl(inner, termios.TIOCSWINSZ, size)


def read():
    """All that is there, so that no line comes in two parts."""
    data = os.read(inner, 65536)
    while select.select([inner], [], [], 0.002)[0]:
        data += os.read(inner, 65536)
    return PLAN.sub(lambda line: line[1] + b" " * len(line[2].decode(errors="replace")), data)


same_size()
signal.signal(signal.SIGWINCH, same_size)
tty.setraw(sys.stdin)
letters, following = [], 0.0
while True:
    ready, _, _ = select.select([inner, sys.stdin], [], [], 0.01)
    if inner in ready:
        try:
            data = read()
        except OSError:
            break
        os.write(1, data)
        if "❯".encode() in data:
            open(f"{folder}/ready", "w").close()
    if sys.stdin in ready:
        os.write(inner, os.read(0, 65536))
    if not letters and os.path.exists(f"{folder}/type.txt"):
        with open(f"{folder}/type.txt", newline="") as file:
            letters = list(file.read())
        os.remove(f"{folder}/type.txt")
    if letters and time.time() > following:
        letter = letters.pop(0)
        os.write(inner, letter.encode())
        if letter == "\r":
            open(f"{folder}/sent", "w").close()
        # A person is slower between two words, and looks once more before the Enter key.
        following = time.time() + (0.45 if letters[:1] == ["\r"] else 0.1 if letter == " " else 0.055)
