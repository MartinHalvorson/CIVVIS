"""A headless Chrome to open a page in, for the site's checks.

`Chrome` starts one on a profile of its own, waits until it offers its page
and holds the connection to it:

    chrome = Chrome("homes", "--disable-gpu", url="http://127.0.0.1:8000/")
    try:
        chrome.dev.call("Runtime.enable")
        assert chrome.dev.evaluate("document.title")
    finally:
        chrome.close()

The rest of the module is what that takes: where Chrome is, how it is made to
end with the check that started it, and just enough of its debugging protocol,
from the standard library alone.
"""

from __future__ import annotations

import base64
import http.client
import json
import os
import pathlib
import queue
import shutil
import socket
import struct
import subprocess
import sys
import tempfile
import threading
import time
import urllib.parse
import urllib.request

# Where Chrome is, on whichever machine is cutting the build.
#
# Builds get published from a Mac and checked from the Windows box that runs
# the spectator, so a single hard-coded path means the check simply does not
# run on one of them — and a check that silently does not run is worse than
# no check.
CHROME_CANDIDATES = [
    "/Applications/Google Chrome.app/Contents/MacOS/Google Chrome",
    r"C:\Program Files\Google\Chrome\Application\chrome.exe",
    r"C:\Program Files (x86)\Google\Chrome\Application\chrome.exe",
    os.path.expandvars(r"%LOCALAPPDATA%\Google\Chrome\Application\chrome.exe"),
    "/usr/bin/google-chrome",
    "/usr/bin/chromium",
    "/usr/bin/chromium-browser",
    # Edge is the same browser underneath and is on every Windows machine,
    # which Chrome is not: a laptop that has only Edge runs these checks too
    # (2026-12-05, the Windows on ARM laptop the lean page was measured on).
    # After every Chrome, so a machine that has both is checked as before.
    r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe",
    r"C:\Program Files\Microsoft\Edge\Application\msedge.exe",
]


def find_chrome() -> str:
    """The browser the checks run in: `CIVVIS_TEST_CHROME` where it is set.
    On a Mac that plays the live game it has to be Chrome for Testing: the
    mirror's follower talks to the newest "Google Chrome", and sent the page
    of a check that had started one to the live game's address."""
    if os.environ.get("CIVVIS_TEST_CHROME"):
        return os.environ["CIVVIS_TEST_CHROME"]
    for candidate in CHROME_CANDIDATES:
        if candidate and pathlib.Path(candidate).exists():
            return candidate
    for name in ("google-chrome", "chromium", "chrome"):
        found = shutil.which(name)
        if found:
            return found
    return CHROME_CANDIDATES[0]


def chrome_installed() -> bool:
    """Whether this machine has a browser to open a page in."""
    chrome = find_chrome()
    return pathlib.Path(chrome).exists() or shutil.which(chrome) is not None


# Every cleanup a check promises happens in a ``finally``, and a ``finally``
# is a promise the operating system never co-signed: kill the checker — a
# harness timeout, a task kill, a closed session — and the headless Chrome it
# spawned keeps pumping animation frames forever. Twenty-six of them were once
# found on the Windows box sharing fifteen cores between them. A kill-on-close
# job object makes the OS itself the janitor: the browser's lifetime is tied
# to ours however we end, teardown code or none.
_JOBS: list = []  # job handles must outlive us; closing one is the kill

# macOS and Linux have no such object, and until 2026-11-29 a check killed
# there left its browser running just the same: four headless Chrome for
# Testing were found on the Mac after one to four days, 4 GB between them,
# one on a whole core, each with an icon of its own in the menu bar (the
# operator: "please invsetigate all the magnifying glassres appearing in the
# menu bar up top"). There a watchdog of its own session is the janitor: it
# waits for us or the child to end, and if we went first it ends the child,
# SIGTERM and then SIGKILL, so long as its pid is still that program's (a
# pid is handed out again once its process is gone). It polls once a
# second, and a child that ends first ends it.
_WATCH = r"""
parent=$1 child=$2 name=$3
while kill -0 "$parent" 2>/dev/null && kill -0 "$child" 2>/dev/null; do sleep 1; done
kill -0 "$parent" 2>/dev/null && exit 0
ours() { case "$(ps -o comm= -p "$child" 2>/dev/null)" in *"$name"*) return 0;; esac; return 1; }
ours || exit 0
kill "$child" 2>/dev/null
for _ in 1 2 3 4 5; do sleep 1; ours || exit 0; done
kill -9 "$child" 2>/dev/null
"""


def _watch(child: subprocess.Popen) -> int | None:
    """The watchdog that ends *child* if we die first (`_WATCH`), by its pid.
    It is started in the background by a shell that ends at once, so it is
    nobody's child of ours and no zombie of it waits on us once it is done."""
    program = child.args[0] if isinstance(child.args, (list, tuple)) else str(child.args).split()[0]
    # A process's name as `ps` gives it is its whole path on macOS and the
    # first fifteen characters of its file's name on Linux: both hold this.
    name = os.path.basename(str(program))[:15]
    start = '/bin/sh -c "$0" tether "$1" "$2" "$3" </dev/null >/dev/null 2>&1 & echo $!'
    try:
        said = subprocess.run(["/bin/sh", "-c", start, _WATCH, str(os.getpid()), str(child.pid), name],
                              stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=10,
                              start_new_session=True, close_fds=True).stdout.strip()
        return int(said) if said.isdigit() else None
    except (OSError, subprocess.SubprocessError):
        return None


def tether(child: subprocess.Popen) -> int | None:
    """Kill *child* the moment we die, however we die: by a kill-on-close job
    object on Windows, and elsewhere by a watchdog, whose pid is returned."""
    if sys.platform != "win32":
        return _watch(child)
    import ctypes

    class Basic(ctypes.Structure):
        _fields_ = [
            ("PerProcessUserTimeLimit", ctypes.c_int64),
            ("PerJobUserTimeLimit", ctypes.c_int64),
            ("LimitFlags", ctypes.c_uint32),
            ("MinimumWorkingSetSize", ctypes.c_size_t),
            ("MaximumWorkingSetSize", ctypes.c_size_t),
            ("ActiveProcessLimit", ctypes.c_uint32),
            ("Affinity", ctypes.c_size_t),
            ("PriorityClass", ctypes.c_uint32),
            ("SchedulingClass", ctypes.c_uint32),
        ]

    class Io(ctypes.Structure):
        _fields_ = [(field, ctypes.c_uint64) for field in (
            "ReadOperationCount", "WriteOperationCount", "OtherOperationCount",
            "ReadTransferCount", "WriteTransferCount", "OtherTransferCount",
        )]

    class Extended(ctypes.Structure):
        _fields_ = [
            ("BasicLimitInformation", Basic),
            ("IoInfo", Io),
            ("ProcessMemoryLimit", ctypes.c_size_t),
            ("JobMemoryLimit", ctypes.c_size_t),
            ("PeakProcessMemoryUsed", ctypes.c_size_t),
            ("PeakJobMemoryUsed", ctypes.c_size_t),
        ]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    job = kernel32.CreateJobObjectW(None, None)
    if not job:
        return
    limits = Extended()
    limits.BasicLimitInformation.LimitFlags = 0x2000  # KILL_ON_JOB_CLOSE
    assigned = kernel32.SetInformationJobObject(
        job, 9, ctypes.byref(limits), ctypes.sizeof(limits)
    ) and kernel32.AssignProcessToJobObject(job, int(child._handle))
    if assigned:
        _JOBS.append(job)
    else:
        kernel32.CloseHandle(job)
    return None


def fresh_profile(prefix: str) -> str:
    """A throwaway browser profile, minus the wreckage of dead runs.

    The ``shutil.rmtree`` in ``Chrome.close`` has the same blind spot as the
    ``terminate`` beside it: a hard-killed run leaves its profile behind, a
    few hundred megabytes each. Anything under this prefix untouched for a
    day belongs to no live check — with ``tether`` its Chrome is already
    gone — so each run starts by burying the previous casualties.
    """
    temp = pathlib.Path(tempfile.gettempdir())
    cutoff = time.time() - 24 * 3600
    for stale in temp.glob(prefix + "*"):
        try:
            if stale.is_dir() and stale.stat().st_mtime < cutoff:
                shutil.rmtree(stale, ignore_errors=True)
        except OSError:
            pass
    return tempfile.mkdtemp(prefix=prefix)


def free_port() -> int:
    with socket.socket() as s:
        s.bind(("127.0.0.1", 0))
        return s.getsockname()[1]


class WebSocket:
    """Just enough RFC 6455 to talk to Chrome: text frames, client-masked."""

    def __init__(self, url: str):
        rest = url.split("://", 1)[1]
        hostport, _, path = rest.partition("/")
        host, _, port = hostport.partition(":")
        self.sock = socket.create_connection((host, int(port or 80)), timeout=30)
        key = base64.b64encode(os.urandom(16)).decode()
        self.sock.sendall(
            (
                f"GET /{path} HTTP/1.1\r\n"
                f"Host: {hostport}\r\n"
                "Upgrade: websocket\r\n"
                "Connection: Upgrade\r\n"
                f"Sec-WebSocket-Key: {key}\r\n"
                "Sec-WebSocket-Version: 13\r\n\r\n"
            ).encode()
        )
        self.buffer = b""
        while b"\r\n\r\n" not in self.buffer:
            chunk = self.sock.recv(65536)
            if not chunk:
                raise RuntimeError("the browser closed the debugging socket")
            self.buffer += chunk
        head, _, self.buffer = self.buffer.partition(b"\r\n\r\n")
        if b"101" not in head.split(b"\r\n")[0]:
            raise RuntimeError(f"the debugging socket refused the upgrade: {head!r}")

    def _need(self, count: int) -> bytes:
        while len(self.buffer) < count:
            try:
                chunk = self.sock.recv(1 << 20)
            except socket.timeout:
                # The connection/handshake has a deadline, not an otherwise
                # healthy idle reader. Keep even a partial frame. Each CDP
                # command still has its own separate response deadline.
                continue
            if not chunk:
                raise RuntimeError("the browser closed the debugging socket")
            self.buffer += chunk
        held, self.buffer = self.buffer[:count], self.buffer[count:]
        return held

    def send(self, text: str) -> None:
        payload = text.encode()
        header = bytearray([0x81])
        length = len(payload)
        if length < 126:
            header.append(0x80 | length)
        elif length < (1 << 16):
            header.append(0x80 | 126)
            header += struct.pack(">H", length)
        else:
            header.append(0x80 | 127)
            header += struct.pack(">Q", length)
        mask = os.urandom(4)
        header += mask
        self.sock.sendall(
            bytes(header) + bytes(b ^ mask[i % 4] for i, b in enumerate(payload))
        )

    def recv(self) -> str:
        while True:
            first, second = self._need(2)
            opcode = first & 0x0F
            length = second & 0x7F
            if length == 126:
                (length,) = struct.unpack(">H", self._need(2))
            elif length == 127:
                (length,) = struct.unpack(">Q", self._need(8))
            payload = self._need(length)
            if opcode == 0x8:  # close
                raise RuntimeError("the browser closed the debugging socket")
            if opcode == 0x9:  # ping -> pong
                self.sock.sendall(b"\x8a\x80" + os.urandom(4))
                continue
            if opcode in (0x1, 0x2, 0x0):
                return payload.decode("utf-8", "replace")


class Devtools:
    """Request/response and events over one CDP socket."""

    def __init__(self, url: str):
        self.ws = WebSocket(url)
        self.next_id = 1
        self.answers: dict[int, queue.Queue] = {}
        self.console: list[str] = []
        self.lock = threading.Lock()
        self.alive = True
        self.read_error: Exception | None = None
        threading.Thread(target=self._read, daemon=True).start()

    def _disconnect(self, error: Exception) -> None:
        with self.lock:
            if not self.alive:
                return
            self.alive = False
            self.read_error = error
            pending, self.answers = self.answers, {}
        for waiting in pending.values():
            waiting.put(error)

    def _read(self) -> None:
        try:
            self._listen()
        except Exception as error:
            self._disconnect(error)

    def _listen(self) -> None:
        while self.alive:
            message = json.loads(self.ws.recv())
            if "id" in message:
                with self.lock:
                    waiting = self.answers.pop(message["id"], None)
                if waiting:
                    waiting.put(message)
            elif message.get("method") == "Page.screencastFrame":
                # Acking is what keeps frames — and so rAF — coming.
                self.call(
                    "Page.screencastFrameAck",
                    {"sessionId": message["params"]["sessionId"]},
                    wait=False,
                )
            elif message.get("method") == "Runtime.consoleAPICalled":
                if message["params"].get("type") in ("error", "warning"):
                    parts = [
                        str(a.get("value", a.get("description", "")))
                        for a in message["params"].get("args", [])
                    ]
                    self.console.append(" ".join(parts))
            elif message.get("method") == "Runtime.exceptionThrown":
                detail = message["params"]["exceptionDetails"]
                self.console.append(
                    detail.get("exception", {}).get("description") or detail.get("text", "")
                )

    def call(self, method: str, params: dict | None = None, wait: bool = True):
        box = queue.Queue() if wait else None
        with self.lock:
            if not self.alive:
                raise RuntimeError(f"{method}: debugging connection closed") from self.read_error
            ident = self.next_id
            self.next_id += 1
            if box is not None:
                self.answers[ident] = box
        try:
            self.ws.send(json.dumps({"id": ident, "method": method, "params": params or {}}))
        except OSError as error:
            self._disconnect(error)
            raise RuntimeError(f"{method}: debugging connection closed") from error
        if box is None:
            return None
        try:
            answer = box.get(timeout=60)
        except queue.Empty:
            raise RuntimeError(f"{method} never answered")
        finally:
            with self.lock:
                self.answers.pop(ident, None)
        if isinstance(answer, Exception):
            raise RuntimeError(f"{method}: debugging connection closed") from answer
        if "error" in answer:
            raise RuntimeError(f"{method} failed: {answer['error']}")
        return answer.get("result", {})

    def evaluate(self, expression: str):
        result = self.call(
            "Runtime.evaluate",
            {"expression": expression, "returnByValue": True, "awaitPromise": True},
        )
        if result.get("exceptionDetails"):
            raise RuntimeError(result["exceptionDetails"].get("text", "evaluation failed"))
        return result.get("result", {}).get("value")


#: How long Chrome is given to offer the page it was started on.
#:
#: It was 30, and `published-build` failed intermittently on a loaded hosted
#: runner with no way to tell a slow start from a dead browser. The wait costs
#: nothing when Chrome is ready in a second, which is the ordinary case, and a
#: check that fails at random is worse than a slow one: it teaches every reader
#: to ignore the colour, which is how a real failure gets through.
READY_SECONDS = 90


def stderr_tail(path: pathlib.Path, lines: int = 12) -> str:
    """The tail of Chrome's own stderr, for a failure message.

    A browser that exited silently is a different problem from one that
    explained itself, so say which.
    """
    try:
        said = path.read_text(encoding="utf-8", errors="replace").strip()
    except OSError as why:
        return f"\nChrome's stderr could not be read: {why}"
    if not said:
        return "\nChrome wrote nothing to stderr."
    tail = "\n".join(said.splitlines()[-lines:])
    return f"\nChrome's stderr (last {lines} lines):\n{tail}"


def page_at(targets: list[dict], url: str) -> dict | None:
    """Chrome's page at the site of `url`, among what it offers to be driven:
    any page, where `url` is of no site (`about:blank`). A browser may list
    another beside it: Edge opens a sign-in page of its own in a fresh profile."""
    site = urllib.parse.urlsplit(url)
    begins = f"{site.scheme}://{site.netloc}/" if site.netloc else ""
    return next((target for target in targets
                 if target.get("type") == "page" and target.get("webSocketDebuggerUrl")
                 and target.get("url", "").startswith(begins)), None)


class Chrome:
    """A headless Chrome on a profile of its own, opened at `url`. `dev` is
    the connection to that page. It ends with `close`, or with this process.

    `name` tells its profile's folder from another check's, and `binary` is
    the browser to start where that is not `find_chrome()`'s."""

    def __init__(self, name: str, *flags: str, url: str = "about:blank", binary: str | None = None):
        self.profile = pathlib.Path(fresh_profile(f"civvis-{name}-profile-"))
        self.port = free_port()
        # When Chrome fails to start (a missing shared library, a sandbox
        # refusal, a port already taken) the reason it printed is the only
        # thing that says which.
        self.stderr = self.profile / "civvis-stderr.log"
        self.process = None
        try:
            with self.stderr.open("wb") as log:
                self.process = subprocess.Popen(
                    [binary or find_chrome(), "--headless=new", f"--remote-debugging-port={self.port}",
                     f"--user-data-dir={self.profile}", "--no-first-run", *flags, url],
                    stdin=subprocess.DEVNULL, stdout=subprocess.DEVNULL, stderr=log)
            tether(self.process)
            self.dev = Devtools(self._page(url)["webSocketDebuggerUrl"])
        except BaseException:
            self.close()
            raise

    def ask(self, what: str):
        """What Chrome's debugging port says of `what`: its `list` of targets,
        its `version`."""
        with urllib.request.urlopen(f"http://127.0.0.1:{self.port}/json/{what}", timeout=2) as answer:
            return json.load(answer)

    def _page(self, url: str) -> dict:
        """The page at `url`, once Chrome offers it."""
        seen = "its debugging port never answered"
        started = time.monotonic()
        while time.monotonic() - started < READY_SECONDS:
            # A Chrome that has ended is never going to offer a page, and
            # waiting the whole time to say so hides its exit code.
            if self.process.poll() is not None:
                seen = f"it ended with status {self.process.returncode}"
                break
            try:
                targets = self.ask("list")
            except (OSError, ValueError, http.client.HTTPException) as why:
                seen = f"{type(why).__name__}: {why}"
            else:
                page = page_at(targets, url)
                if page:
                    return page
                kinds = ", ".join(sorted({str(target.get("type")) for target in targets})) or "none"
                seen = f"it offered {len(targets)} target(s) ({kinds}) and no page at {url}"
            time.sleep(0.1)
        waited = time.monotonic() - started
        raise RuntimeError(f"Chrome never offered a page to drive in {waited:.0f}s: {seen}."
                           + stderr_tail(self.stderr))

    def close(self) -> None:
        if self.process:
            self.process.terminate()
            try:
                self.process.wait(timeout=10)
            except subprocess.TimeoutExpired:
                self.process.kill()
                self.process.wait()
        shutil.rmtree(self.profile, ignore_errors=True)
