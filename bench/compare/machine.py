"""Time, memory, disk and network. To be run at the end, one tool at a time, on a computer that is as quiet as it gets.

    run.py time TOOL [SET…]     three fresh starts, each with ten questions to warm up and then the same 50
    run.py rest TOOL [SET…]     memory six minutes after the last of twenty questions; tools can do this side by side
    run.py fresh TOOL [SET…]    one fresh import with the models already downloaded and the network open, kept until there are
                                three: seconds, disk, memory, and every connection to another computer; then 20 questions
"""
import json
import shutil
import socket
import statistics
import threading
import time as clock

import psutil

import transcripts
from harness import DATA, Place, size


# Hosts that the tools and their parts name in their code. An address that belongs to one of them is shown by that name.
HOSTS = ["huggingface.co", "us.aws.cdn.hf.co", "cas-bridge.xethub.hf.co", "cas-server.xethub.hf.co", "transfer.xethub.hf.co",
         "pypi.org", "files.pythonhosted.org", "registry.npmjs.org", "github.com", "api.github.com", "raw.githubusercontent.com",
         "objects.githubusercontent.com", "release-assets.githubusercontent.com", "chroma-onnx-models.s3.amazonaws.com",
         "api.workers.iii.dev", "workers.iii.dev", "iii.dev", "us.i.posthog.com", "app.posthog.com", "eu.i.posthog.com",
         "api2.amplitude.com", "mobile.events.data.microsoft.com", "v10.events.data.microsoft.com"]


class Watch:
    """The most memory the tool's processes hold together, looked at twice a second, and whom they connect to, looked
    at twenty times a second. A connection that lives for less than 50 ms could be missed."""

    def __init__(self, place, sockets=False):
        self.place, self.most, self.reached, self.on = place, 0, {}, True
        self.threads = [threading.Thread(target=self._memory, daemon=True)]
        self.processes = place.processes()
        if sockets:
            self.threads.append(threading.Thread(target=self._sockets, daemon=True))
        for thread in self.threads:
            thread.start()

    def _memory(self):
        while self.on:
            self.processes = self.place.processes()
            total = 0
            for process in self.processes:
                try:
                    total += process.memory_info().rss
                except (psutil.Error, SystemError):
                    pass
            self.most = max(self.most, round(total / 1e6))
            clock.sleep(0.5)

    def _sockets(self):
        while self.on:
            for process in self.processes:
                try:
                    for line in process.net_connections("inet"):
                        if line.raddr and not line.raddr.ip.startswith(("127.", "::1", "::ffff:127.")):
                            key = (process.name(), line.raddr.ip, line.raddr.port)
                            self.reached[key] = self.reached.get(key, 0) + 1
                except (psutil.Error, OSError, SystemError):
                    pass
            clock.sleep(0.05)

    def stop(self):
        self.on = False
        for thread in self.threads:
            thread.join()
        return self.most

    def places(self):
        known = {}
        for host in HOSTS:
            try:
                known.update({found[4][0]: host for found in socket.getaddrinfo(host, 443)})
            except OSError:
                pass

        def name(ip):
            if ip in known:
                return known[ip]
            try:
                return socket.gethostbyaddr(ip)[0]
            except OSError:
                return ip
        return sorted({f"{program} → {name(ip)}:{port}" for program, ip, port in self.reached})


class Door:
    """A proxy on this computer. It notes the name of every host that a tool asks for and lets the tool through, except to
    Hugging Face: the models are already there, and the tool must do with them. Programs that pay no attention to proxies
    go past it and are seen by Watch."""

    def __init__(self):
        self.asked = set()
        self.server = socket.create_server(("127.0.0.1", 0))
        self.port = self.server.getsockname()[1]
        threading.Thread(target=self._open, daemon=True).start()

    def env(self):
        way = f"http://127.0.0.1:{self.port}"
        return {**{name: way for name in ("HTTP_PROXY", "HTTPS_PROXY", "ALL_PROXY", "http_proxy", "https_proxy", "all_proxy")},
                "NO_PROXY": "127.0.0.1,localhost", "no_proxy": "127.0.0.1,localhost", "HF_ENDPOINT": way}

    def _open(self):
        while True:
            threading.Thread(target=self._serve, args=(self.server.accept()[0],), daemon=True).start()

    def _serve(self, caller):
        with caller:
            head = b""
            while b"\r\n\r\n" not in head:
                more = caller.recv(65536)
                if not more:
                    return
                head += more
            way, target = head.split(b" ", 2)[:2]
            host = target.decode() if way == b"CONNECT" else (target.decode().split("/")[2] if target.startswith(b"http") else "")
            name = host.rsplit(":", 1)[0] or "huggingface.co"  # a plain path is a request to HF_ENDPOINT
            self.asked.add(name + (" (refused by us)" if name.endswith(("huggingface.co", "hf.co")) or way != b"CONNECT" else ""))
            if way != b"CONNECT" or name.endswith(("huggingface.co", "hf.co")):
                caller.sendall(b"HTTP/1.1 503 Service Unavailable\r\nContent-Length: 0\r\nConnection: close\r\n\r\n")
                return
            with socket.create_connection((name, int(host.rsplit(":", 1)[1])), timeout=30) as there:
                caller.sendall(b"HTTP/1.1 200 OK\r\n\r\n")
                ways = [threading.Thread(target=self._pass, args=pair, daemon=True) for pair in ((caller, there), (there, caller))]
                for thread in ways:
                    thread.start()
                for thread in ways:
                    thread.join()

    @staticmethod
    def _pass(one, other):
        try:
            while data := one.recv(65536):
                other.sendall(data)
            other.shutdown(socket.SHUT_WR)
        except OSError:
            pass

    def take(self):
        asked, self.asked = self.asked, set()
        return sorted(asked)


def percentile(values, part):
    values = sorted(values)
    return values[min(len(values) - 1, int(len(values) * part))]


def load():
    return round(psutil.getloadavg()[0], 1)


def time_one(kind, name):
    from run import save
    asked = transcripts.questions(DATA, name)
    asked = [asked[at * len(asked) // 50] for at in range(50)] if len(asked) > 50 else asked
    repeats = []
    for _ in range(3):
        tool = kind(name)
        try:
            tool.start()
            clock.sleep(5)
            running = tool.mcp is not None
            started = tool.place.memory() if running else 0
            for question in asked[-10:]:
                tool.ask(question["question"])
            before, watch, took = load(), Watch(tool.place), []
            for question in asked:
                start = clock.perf_counter()
                tool.ask(question["question"])
                took.append((clock.perf_counter() - start) * 1000)
            most = watch.stop()
            clock.sleep(5)
            repeats.append({"ms_median": round(statistics.median(took), 1), "ms_p95": round(percentile(took, 0.95), 1),
                            "started_mb": started, "answering_mb": most, "idle_mb": tool.place.memory() if running else 0,
                            "load_before": before, "load_after": load(), "cpu_percent_of_mac": psutil.cpu_percent(1)})
        finally:
            tool.stop()
    save(kind, name, "time", {"tool": kind.id, "version": kind.version, "set": name, "questions": len(asked),
                              "repeats": repeats})
    print(kind.id, name, [(r["ms_median"], r["ms_p95"], r["idle_mb"], r["answering_mb"], r["load_before"])
                          for r in repeats], flush=True)


def fresh_one(kind, name):
    """One more import. Up to three are kept for a version, so that rounds over all tools can be run."""
    from run import HERE, save
    path = HERE / "results" / f"{kind.id}.{name}.fresh.json"
    kept = json.loads(path.read_text()) if path.exists() else {}
    runs = kept["repeats"] if kept.get("version") == kind.version else []
    if len(runs) >= 3:
        return
    models, tool, door = Place(kind.store_of or kind.id, name), kind(name), Door()
    tool.place = Place(tool.id + "-t", name)
    tool.moved()
    tool.place.open = tool.id != "funes"  # Funes heeds the proxy, so nothing is lost by closing every other way
    tool.place.extra = door.env()
    shutil.rmtree(tool.place.home, ignore_errors=True)
    tool.place.make()
    transcripts.write(DATA, name, tool.place.home, tool.place.project)
    for folder in tool.models:
        for found in models.home.glob(folder):
            to = tool.place.home / found.relative_to(models.home)
            to.parent.mkdir(parents=True, exist_ok=True)
            if found.is_dir():
                shutil.copytree(found, to, symlinks=True)
            else:
                shutil.copy2(found, to)
    given, before, start = size(tool.place.home), load(), clock.time()
    storing = asking = Watch(tool.place, sockets=True)
    try:
        said = tool.ingest()
        took = clock.time() - start - tool.waited
        most = storing.stop()
        run = {"seconds": round(took, 1), "disk_mb": round(size(tool.place.home) - given, 1), "memory_mb": most,
               "asked_storing": door.take(), "past_the_proxy_storing": storing.places(),
               "load_before": before, "load_after": load(), "said": said[-300:]}
        asking = Watch(tool.place, sockets=True)
        tool.start(online=True)
        for question in transcripts.questions(DATA, name)[:20]:
            tool.ask(question["question"])
        clock.sleep(20)  # for whatever is sent later, in a batch
        asking.stop()
        run |= {"asked_searching": door.take(), "past_the_proxy_searching": asking.places()}
    finally:
        storing.on = asking.on = False
        tool.stop()
    shutil.rmtree(tool.place.home, ignore_errors=True)
    print(kind.id, name, {key: run[key] for key in run if key != "said"}, flush=True)
    save(kind, name, "fresh", {"tool": kind.id, "version": kind.version, "set": name, "repeats": [*runs, run]})


def time(kind, names):
    for name in names:
        time_one(kind, name)


def rest(kind, names):
    """Some tools give memory back when nobody asks."""
    from run import save
    for name in names[:1]:
        tool, minutes, footprint = kind(name), {}, {}
        try:
            tool.start()
            for question in transcripts.questions(DATA, name)[:20]:
                tool.ask(question["question"])
            for minute in range(7):
                minutes[minute], footprint[minute] = tool.place.memory(), tool.place.footprint()
                if minute < 6:
                    clock.sleep(60)
        finally:
            tool.stop()
        save(kind, name, "rest", {"tool": kind.id, "version": kind.version, "set": name, "mb_after_minutes": minutes,
                                  "footprint_after_minutes": footprint})
        print(kind.id, name, minutes, footprint, flush=True)


def fresh(kind, names):
    for name in names:
        fresh_one(kind, name)
