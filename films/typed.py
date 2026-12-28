"""Asks Claude Code as a person does, in a real terminal: typed.py <transcript> <words> <command>...

Ends when the transcript holds the answer. What the terminal draws is not kept; the transcript says it all."""

import fcntl, json, os, pty, select, signal, struct, sys, termios, time

transcript, words, *command = sys.argv[1:]
child, screen = pty.fork()
if child == 0:
    os.execvp(command[0], command)
fcntl.ioctl(screen, termios.TIOCSWINSZ, struct.pack("HHHH", 40, 120, 0, 0))


def is_answered():
    if not os.path.exists(transcript):
        return False
    with open(transcript) as file:
        records = [json.loads(line) for line in file if line.endswith("\n")]
    return any(r.get("type") == "assistant" and r["message"].get("stop_reason") == "end_turn" for r in records)


seen = b""
end = time.time() + 150
enter = None
while not is_answered():
    if time.time() > end:
        os.kill(child, signal.SIGKILL)
        sys.exit("No answer. The terminal shows:\n" + seen[-3000:].decode(errors="replace"))
    if select.select([screen], [], [], 0.3)[0]:
        seen += os.read(screen, 65536)
    # Its tools need a moment to connect after it is there.
    if words and "❯".encode() in seen:
        time.sleep(4)
        os.write(screen, words.encode())
        words, enter = None, time.time() + 1
    if enter and time.time() > enter:
        os.write(screen, b"\r")
        enter = None
time.sleep(1)
os.kill(child, signal.SIGTERM)
