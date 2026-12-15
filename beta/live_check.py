#!/usr/bin/env python3
"""Whether the live site serves the engines a publish just built.

    python3 beta/live_check.py site --url https://civvis.ai

Everything a publish checks before it uploads, it checks on its own disk:
`beta/verify.py` plays each lane from a plain file server. What a visitor is
sent is decided after that, by what was uploaded, by the site's Worker
(`beta/_worker.js`) and by Cloudflare in front of both, and until this
nothing looked.

On 2026-12-15 it mattered the first day it could. The head lane's engine was
left out of the upload for the first time, to be served from its compressed
copies, and a request at `/test/civvis.wasm` that read neither brotli nor
gzip was sent the engine of an earlier deployment: Cloudflare Pages goes on
answering an address with a file it has served there after a deployment
drops the file, and the Worker asked for the file first. A 200, the right
type, the wrong engine, and no check that could have said so. It was found
by hand, by asking the one address that had not been asked, and mended the
same morning.

So, run on the tree that was uploaded, after the deploy, this asks the live
site for each lane's engine the ways a client can ask:

  - at the address a page asks for it at (`civvis.wasm?v=...`), reading
    brotli, as every browser does;
  - at the plain address, reading brotli, reading gzip, and reading neither.
    The plain address is the one a retained file answers at.

Each answer has to be that lane's engine, byte for byte once decoded, and
said to be WebAssembly, which a browser's streaming compile requires.

It waits first for the site to show the builds this run made
(`build.json`, each lane's): a deployment takes a few seconds to be the one
that answers.

What it says, and how loudly:

  - an answer that is not the engine fails the run (exit 1), by name, with
    the request that was sent it: other bytes, no file (404 or 410), or
    bytes said to be gzip or brotli that are not. Such an answer is asked
    for again once, after a pause, before it is believed, since an edge
    machine can go on answering from the deployment before; an answer that
    is the engine the second time passes, and says so. The deploy has
    happened by then; what failing does is say so, where `start` and `ship`
    repeat it.
  - anything it could not learn is a warning and passes (exit 0): a site
    that never showed this run's builds (another deployment came after it,
    or none arrived), or stopped showing them while it was being asked; a
    request that kept failing; a status that says nothing of the engine (a
    403, a 429 that did not let up); a brotli answer with no `brotli` here
    to read it with; a request the check had no time left for (an answer
    has two minutes, and the requests ten in all). So is a fault of this
    script's own. A check that runs after the deploy must not make a good
    one look bad.
"""

from __future__ import annotations

import argparse
import gzip
import hashlib
import http.client
import json
import re
import shutil
import subprocess
import sys
import time
import urllib.error
import urllib.request
import zlib
from pathlib import Path
from typing import Callable, List, Optional, Sequence, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from upload_tree import ENGINE, LANES  # noqa: E402

AGENT = "civvis-live-check"

#: How long the site is given to show this run's builds, and how often it is
#: asked. A Pages deployment has answered within ten seconds of the deploy
#: step ending every time it was timed.
WAIT_SECONDS = 180.0
ASK_EVERY = 5.0

#: How often one request is sent again before what it could not learn is
#: left unlearned.
TRIES = 3

#: Besides every 5xx, the statuses that say "not now" and are asked again:
#: Request Timeout, Too Early, Too Many Requests.
NOT_NOW = (408, 425, 429)

#: The statuses that say the engine is not there, which is wrong. Any other
#: status but 200 says nothing of the engine either way.
NOT_THERE = (404, 410)

#: How long after an answer that is not the engine the same request is sent
#: again, before the answer is believed: an edge machine can go on answering
#: from the deployment before for a while.
CONFIRM_SECONDS = 20.0

#: The longest one request may take, from asking to its last byte, and the
#: longest its socket may sit silent.
REQUEST_SECONDS = 120.0
SOCKET_SECONDS = 30.0

#: How long the requests for engines may take in all, counted from when the
#: wait for this run's builds ended. A request not started by then is not sent.
BUDGET_SECONDS = 600.0

#: How much of an answer is read at a time.
CHUNK = 1 << 20

Fetch = Callable[[str, Optional[str]], Tuple[int, dict, bytes]]


class Unlearned(Exception):
    """Something this could not find out. A warning, never a failure."""


def said(fault: BaseException) -> str:
    """An exception as one short line: its kind and what it says."""
    return f"{type(fault).__name__}: {' '.join(str(fault).split())[:300]}"


def fetch(url: str, accepts: Optional[str], *, limit: float = REQUEST_SECONDS,
          clock: Callable[[], float] = time.monotonic) -> Tuple[int, dict, bytes]:
    """One GET: the status, the headers (lower case) and the body as sent.
    `accepts` is the request's `Accept-Encoding`; None asks for `identity`,
    which is what a client that names none is taken to have said here.
    `TimeoutError` when the whole answer has not come within `limit`
    seconds, or the socket sat silent for `SOCKET_SECONDS`."""
    request = urllib.request.Request(
        url, headers={"User-Agent": AGENT, "Accept-Encoding": accepts or "identity", "Cache-Control": "no-cache"})
    deadline = clock() + limit
    try:
        response = urllib.request.urlopen(request, timeout=SOCKET_SECONDS)
        status = response.status
    except urllib.error.HTTPError as answer:
        response, status = answer, answer.code
    with response:
        headers = {k.lower(): v for k, v in response.headers.items()}
        body = bytearray()
        while True:
            if clock() > deadline:
                raise TimeoutError(f"no whole answer within {limit:.0f} s ({len(body):,} bytes by then)")
            chunk = response.read(CHUNK)
            if not chunk:
                return status, headers, bytes(body)
            body += chunk


def asked(fetcher: Fetch, url: str, accepts: Optional[str], *, tries: int = TRIES, pause: float = 2.0,
          sleep: Callable[[float], None] = time.sleep) -> Tuple[int, dict, bytes]:
    """`fetcher`'s answer, asked again when the asking failed or the site
    said it could not answer then (5xx, 408, 425, 429). `Unlearned` when it
    never did."""
    last = "no answer"
    for attempt in range(tries):
        try:
            status, headers, body = fetcher(url, accepts)
        except (OSError, ValueError, http.client.HTTPException) as error:
            last = str(error) or type(error).__name__
        else:
            if status < 500 and status not in NOT_NOW:
                return status, headers, body
            last = f"status {status}"
        if attempt + 1 < tries:
            sleep(pause)
    raise Unlearned(f"{url} ({accepts or 'identity'}) could not be read: {last}")


def brotli_decoded(data: bytes) -> Optional[bytes]:
    """What brotli bytes decode to. None when there is no `brotli` here to
    decode them with; `ValueError` when there is and they do not decode."""
    tool = shutil.which("brotli")
    if not tool:
        return None
    ran = subprocess.run([tool, "-dc"], input=data, capture_output=True, check=False)
    if ran.returncode != 0:
        raise ValueError(f"brotli does not read these {len(data):,} bytes: "
                         f"{ran.stderr.decode('utf-8', errors='replace').strip()[:200]}")
    return ran.stdout


def lane_of(site: Path, where: str) -> Optional[dict]:
    """What the tree holds of a lane, or None for a lane it has not got: its
    stamp, its engine (from the file, or from the gzip copy of a lane whose
    engine was left out of the upload), and the version its page asks for
    the engine by."""
    lane = site / where if where else site
    stamp_file = lane / "build.json"
    if not stamp_file.is_file():
        return None
    stamp = json.loads(stamp_file.read_text(encoding="utf-8"))
    engine = None
    if (lane / ENGINE).is_file():
        engine = (lane / ENGINE).read_bytes()
    elif (lane / (ENGINE + ".gz")).is_file():
        engine = gzip.decompress((lane / (ENGINE + ".gz")).read_bytes())
    version = None
    for name in ("shim.js", "index.html"):
        if (lane / name).is_file():
            found = re.search(r"civvis\.wasm\?v=([0-9a-f]{8,64})", (lane / name).read_text(encoding="utf-8", errors="replace"))
            if found:
                version = found.group(1)
                break
    return {"at": f"/{where}" if where else "", "stamp": stamp, "engine": engine, "version": version}


def shows(base: str, lanes: List[dict], fetcher: Fetch, *, wait: float = WAIT_SECONDS, every: float = ASK_EVERY,
          clock: Callable[[], float] = time.monotonic, sleep: Callable[[float], None] = time.sleep) -> None:
    """Return once the site shows every lane's stamp as the tree has it.
    `Unlearned` if it has not within `wait` seconds, with what it shows."""
    deadline = clock() + wait
    turn = 0
    while True:
        turn += 1
        behind = []
        for lane in lanes:
            url = f"{base}{lane['at']}/build.json?fresh={int(time.time())}-{turn}"
            try:
                status, _, body = fetcher(url, None)
                live = json.loads(body) if status == 200 else None
            except (OSError, ValueError, http.client.HTTPException):
                live = None
            if live != lane["stamp"]:
                # Both builds by commit and by when: the stable lane is built
                # again by every publish, from the same commit.
                shown = (f"{live.get('short')} built at {live.get('built_at')}" if isinstance(live, dict)
                         else "nothing it could read")
                behind.append(f"{lane['at'] or '/'} shows {shown} where this run built {lane['stamp'].get('short')} "
                              f"at {lane['stamp'].get('built_at')}")
        if not behind:
            return
        if clock() >= deadline:
            raise Unlearned(f"after {wait:.0f} s the site does not show this run's builds: " + "; ".join(behind))
        sleep(every)


def judged(lane: dict, what: str, answer: Tuple[int, dict, bytes],
           decode_brotli: Callable[[bytes], Optional[bytes]] = brotli_decoded) -> Tuple[Optional[str], Optional[str]]:
    """`(wrong, unlearned)` for one answer to a request for a lane's engine:
    at most one of the two is said, and neither when the answer is the
    engine and is said to be WebAssembly."""
    status, headers, body = answer
    engine = lane["engine"]
    if status in NOT_THERE:
        return f"{what}: answered {status}, not the engine", None
    if status != 200:
        return None, f"{what}: answered {status}, which says nothing of the engine"
    encoding = (headers.get("content-encoding") or "").strip().lower()
    if encoding in ("", "identity"):
        got = body
    elif encoding == "gzip":
        try:
            got = gzip.decompress(body)
        except (OSError, EOFError, ValueError, zlib.error):
            return f"{what}: said to be gzip and is not ({len(body):,} bytes)", None
    elif encoding == "br":
        try:
            got = decode_brotli(body)
        except ValueError:
            return f"{what}: said to be brotli and is not ({len(body):,} bytes)", None
        if got is None:
            return None, f"{what}: {len(body):,} bytes of brotli and no brotli here to read them with"
    else:
        return None, f"{what}: sent as {encoding}, which this does not read"
    if got != engine:
        return (f"{what}: sent {len(got):,} bytes (sha256 {hashlib.sha256(got).hexdigest()[:12]}) where the "
                f"engine is {len(engine):,} (sha256 {hashlib.sha256(engine).hexdigest()[:12]})"), None
    kind = (headers.get("content-type") or "").split(";")[0].strip().lower()
    if kind != "application/wasm":
        return f"{what}: the engine, said to be {kind or 'nothing'} and not application/wasm", None
    return None, None


def requests_for(lane: dict) -> List[Tuple[str, Optional[str]]]:
    """Every request made for a lane's engine: its address in the site, and
    what the request reads."""
    plain = f"{lane['at']}/{ENGINE}"
    wanted: List[Tuple[str, Optional[str]]] = []
    if lane["version"]:
        wanted.append((f"{plain}?v={lane['version']}", "br"))
    wanted += [(plain, "br"), (plain, "gzip"), (plain, None)]
    return wanted


def answered(fetcher: Fetch, base: str, lane: dict, address: str, accepts: Optional[str], *, pause: float,
             decode_brotli: Callable[[bytes], Optional[bytes]], sleep: Callable[[float], None]) -> Tuple[str, str]:
    """What one request for a lane's engine came to: "right", "unlearned"
    or "wrong", and the line that says so."""
    what = f"{address} asked for {accepts or 'no encoding'}"
    try:
        answer = asked(fetcher, base + address, accepts, pause=pause, sleep=sleep)
    except Unlearned as none:
        return "unlearned", str(none)
    bad, unknown = judged(lane, what, answer, decode_brotli)
    if bad:
        return "wrong", bad
    if unknown:
        return "unlearned", unknown
    encoding = (answer[1].get("content-encoding") or "as it is").strip()
    return "right", f"{what}: the engine ({len(answer[2]):,} bytes sent, {encoding})"


def check(site: Path, base: str, *, fetcher: Fetch = fetch, wait: float = WAIT_SECONDS, every: float = ASK_EVERY,
          pause: float = 2.0, confirm: float = CONFIRM_SECONDS, budget: float = BUDGET_SECONDS,
          decode_brotli: Callable[[bytes], Optional[bytes]] = brotli_decoded,
          sleep: Callable[[float], None] = time.sleep,
          clock: Callable[[], float] = time.monotonic) -> Tuple[List[str], List[str], List[str]]:
    """What was confirmed, what could not be learned, and what is wrong:
    lines to print, in that order of gravity."""
    right: List[str] = []
    unlearned: List[str] = []
    wrong: List[str] = []
    base = base.rstrip("/")
    lanes = []
    for where in LANES.values():
        try:
            lane = lane_of(site, where)
        except Exception as fault:  # one lane's tree: the other lane is still asked for
            unlearned.append(f"/{where}: the tree's copy of this lane could not be read ({said(fault)})")
            continue
        if lane:
            lanes.append(lane)
    if not lanes:
        return right, unlearned or [f"{site} has no lane with a build.json: nothing to ask the site for"], wrong
    try:
        shows(base, lanes, fetcher, wait=wait, every=every, clock=clock, sleep=sleep)
    except Unlearned as none:
        return right, unlearned + [str(none)], wrong
    until = clock() + budget
    for lane in lanes:
        if lane["engine"] is None:
            unlearned.append(f"{lane['at'] or '/'}: the tree has neither the engine nor its gzip copy to hold the site to")
            continue
        for address, accepts in requests_for(lane):
            what = f"{address} asked for {accepts or 'no encoding'}"
            if clock() >= until:
                unlearned.append(f"{what}: not asked: the check had used its {budget:.0f} s")
                continue
            how = {"pause": pause, "decode_brotli": decode_brotli, "sleep": sleep}
            try:
                kind, line = answered(fetcher, base, lane, address, accepts, **how)
                if kind == "wrong":
                    # An edge machine still on the deployment before is not
                    # this one: asked again once before it is believed.
                    sleep(confirm)
                    again, line_again = answered(fetcher, base, lane, address, accepts, **how)
                    if again == "right":
                        line = (f"{what}: the engine at the second asking, {confirm:.0f} s after an answer "
                                f"that was not ({line[len(what) + 2:]})")
                    else:
                        line = line_again
                    kind = again
            except Exception as fault:  # this request's own: the others are still judged
                kind, line = "unlearned", f"{what}: could not be judged ({said(fault)})"
            {"right": right, "unlearned": unlearned, "wrong": wrong}[kind].append(line)
    if wrong:
        # A deployment that came after this run's, while it was being asked,
        # is not this run's fault.
        try:
            shows(base, lanes, fetcher, wait=0, every=every, clock=clock, sleep=sleep)
        except Unlearned as none:
            count = "1 answer was" if len(wrong) == 1 else f"{len(wrong)} answers were"
            unlearned.append(f"the site stopped showing this run's builds while it was being asked "
                             f"({str(none).partition(': ')[2]}): {count} not this run's engine, the first: {wrong[0]}")
            wrong = []
        except Exception as fault:  # the answers stand: they were each wrong twice
            unlearned.append(f"this run's builds could not be asked for again after the engines ({said(fault)})")
    return right, unlearned, wrong


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("site", type=Path, help="the tree that was uploaded: the stable lane, with the head lane at test/")
    parser.add_argument("--url", default="https://civvis.ai", help="where the site answers (default: %(default)s)")
    parser.add_argument("--wait-seconds", type=float, default=WAIT_SECONDS,
                        help="how long the site is given to show this run's builds (default: %(default).0f)")
    args = parser.parse_args(argv)
    try:
        right, unlearned, wrong = check(args.site, args.url, wait=args.wait_seconds)
    except Exception as fault:  # this script's own: never a publish's
        print(f"::warning title=The live site was not checked::beta/live_check.py failed by itself: {said(fault)}")
        return 0
    for line in right:
        print(f"    ok  {line}")
    for line in unlearned:
        print(f"::warning title=The live site was not checked::{' '.join(line.split())}")
    for line in wrong:
        print(f"::error title=The live site does not serve the engine that was built::{' '.join(line.split())}",
              file=sys.stderr)
    if wrong:
        print(f"{args.url} is serving an engine this run did not build, at {len(wrong)} of the requests above. "
              "The deploy has happened: what is live is what is wrong.", file=sys.stderr)
        return 1
    if not unlearned:
        print(f"{args.url} serves the engines this run built, every way they were asked for.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
