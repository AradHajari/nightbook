"""One computer of a test over real computers and real places, with a memory of its own and made-up text.

    python3 real.py <folder> start <path of vixi-memory> <name>     a new memory in that folder, and its process
    python3 real.py <folder> share git <address>                  the first way: git, folder, tailscale
    python3 real.py <folder> invite                               prints the code
    python3 real.py <folder> join <code> [shared folder]          the folder, if the code names one that is elsewhere here
    python3 real.py <folder> numbers                              waits for the three numbers and prints them
    python3 real.py <folder> same                                 they are the same on both, and waits until it is done
    python3 real.py <folder> note <text>                          prints when it was saved
    python3 real.py <folder> wait <seconds> <text>                until a note with that text is here: how long after it was saved
    python3 real.py <folder> gone <seconds> <text>                until none is here
    python3 real.py <folder> erase <text>
    python3 real.py <folder> state | now | words | stop | DELETE|GET|POST <path> [json]

Times between two computers are as exact as their clocks. Needs nothing but Python.
"""
import json, os, pathlib, subprocess, sys, time, urllib.error, urllib.parse, urllib.request

sys.stdout.reconfigure(encoding="utf-8")
folder = pathlib.Path(sys.argv[1]).resolve()
do, rest = sys.argv[2], sys.argv[3:]
home = folder / "memory"
ms = lambda: int(time.time() * 1000)


def ask(method, path, body=None):
    at = json.loads((home / "process.json").read_text())
    data = None if body is None else json.dumps(body).encode()
    request = urllib.request.Request(f"http://127.0.0.1:{at['port']}/api/{path}", data, method=method)
    request.add_header("Authorization", f"Bearer {at['token']}")
    request.add_header("Content-Type", "application/json")
    try:
        with urllib.request.urlopen(request, timeout=330) as answer:
            text = answer.read()
            return json.loads(text) if text else None
    except urllib.error.HTTPError as error:
        sys.exit(f"{error.code} {error.read().decode()}")


# Nothing else of the shell's environment is passed on: it could say where an agent keeps its real sessions.
KEPT = {"PATH", "LANG", "TMPDIR", "TEMP", "TMP", "USER", "LOGNAME", "USERNAME", "SSH_AUTH_SOCK", "APPDATA", "LOCALAPPDATA",
        "PROGRAMDATA", "PROGRAMFILES", "SYSTEMROOT", "SYSTEMDRIVE", "WINDIR", "COMSPEC", "PATHEXT"}


def person():
    """A home folder with nothing in it but the sign-in that git uses, so that no agent's real session is found."""
    real, empty = pathlib.Path.home(), folder / "person"
    for path in (".gitconfig", ".config/gh", "Library/Keychains"):
        if (real / path).exists() and not (empty / path).exists():
            (empty / path).parent.mkdir(parents=True, exist_ok=True)
            if os.name == "nt":
                (empty / path).write_bytes((real / path).read_bytes()) if (real / path).is_file() else None
            else:
                (empty / path).symlink_to(real / path)
    empty.mkdir(exist_ok=True)
    return empty


def made_up():
    """Before anything leaves this computer: nothing but notes of this test may be in the memory."""
    until(60, lambda: None if ask("GET", "state")["indexing"]["reading"] else True)
    if (counts := ask("GET", "state")["counts"])["messages"] or counts["sessions"]:
        sys.exit(f"Stopped: there are real sessions in this memory. {counts}")


def notes(text):
    found = ask("GET", "notes?" + urllib.parse.urlencode({"limit": 500}))
    return [note for note in (found["notes"] if isinstance(found, dict) else found) if text in note["text"]]


def until(seconds, look):
    end = time.time() + float(seconds)
    while time.time() < end:
        if (seen := look()) is not None:
            return seen
        time.sleep(0.1)
    sys.exit(f"not within {seconds} s")


def pairing(*stages):
    def look():
        now = ask("GET", "sharing/pairing")
        if now["stage"] == "failed":
            sys.exit(f"failed: {now['error']}")
        return now if now["stage"] in stages else None
    return look


if do == "start":
    program, name = rest
    home.mkdir(parents=True, exist_ok=True)
    settings = home / "settings.json"
    if not settings.exists():
        # No window on anybody's screen, and no download.
        settings.write_text(json.dumps({"models": False, "cards": True, "floating": False, "floatingAfter": 0, "autoApprove": False, "window": {}}))
    empty = person()
    moved = {"HOME": str(empty), "USERPROFILE": str(empty), "VIXI_MEMORY_HOME": str(home), "NIGHTBOOK_HOME": str(home)}
    own = {name: value for name, value in os.environ.items() if name in KEPT or name.startswith("LC_")} | moved
    log = open(folder / "process.txt", "ab")
    quiet = {"creationflags": 0x08000000 | 0x00000200} if os.name == "nt" else {"start_new_session": True}
    subprocess.Popen([program, "daemon"], env=own, stdin=subprocess.DEVNULL, stdout=log, stderr=log, **quiet)
    until(20, lambda: True if (home / "process.json").exists() else None)
    made_up()
    print(name, json.dumps(ask("GET", "state")["counts"]))
elif do == "share":
    made_up()
    begun = ms()
    ask("POST", "sharing/routes", {"kind": rest[0], "value": rest[1] if len(rest) > 1 else None})
    print(f"shares after {ms() - begun} ms")
elif do == "invite":
    print(ask("POST", "sharing/invite")["code"])
elif do == "join":
    made_up()
    ask("POST", "sharing/join", {"code": rest[0], "value": rest[1] if len(rest) > 1 else None})
elif do == "numbers":
    print(*until(300, pairing("compare"))["numbers"])
elif do == "same":
    begun = ms()
    ask("POST", "sharing/answer", {"same": True})
    until(300, pairing("done", "none"))
    print(f"done after {ms() - begun} ms")
elif do == "note":
    note = ask("POST", "notes", {"text": rest[0], "about": [], "project": None})
    print(note["made"])
elif do == "wait":
    note = until(rest[0], lambda: next(iter(notes(rest[1])), None))
    print(f"here {ms() - note['made']} ms after it was saved")
elif do == "gone":
    until(rest[0], lambda: None if notes(rest[1]) else True)
    print(f"gone at {ms()}")
elif do == "erase":
    for note in notes(rest[0]):
        ask("POST", "erase", {"id": note["id"], "notes": True})
    print(f"erased at {ms()}")
elif do == "state":
    print(json.dumps(ask("GET", "sharing")["sharing"], indent=1, ensure_ascii=False))
elif do == "now":
    ask("POST", "sharing/now")
elif do == "words":
    print(ask("POST", "sharing/recovery")["words"])
    ask("POST", "sharing/recovery/saved")
elif do == "stop":
    at = json.loads((home / "process.json").read_text())
    subprocess.run(["taskkill", "/pid", str(at["process"]), "/f"] if os.name == "nt" else ["kill", str(at["process"])])
elif do in ("GET", "POST", "DELETE"):
    print(json.dumps(ask(do, rest[0], json.loads(rest[1]) if len(rest) > 1 else None), indent=1, ensure_ascii=False))
else:
    sys.exit(__doc__)
