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

Then for every other file a page or script of the lane asks for by version:
some fifty a visit, where the engines are two. A version is the sha256 of
the file's bytes, or the first sixteen digits of it, so an answer needs
nothing but itself to be judged. What is asked for is what the tree's
`versions.json` (`beta/held_versions.py`) and its pages agree on: each
address a page names by the version the lane holds, reading brotli as a
browser does (a file that is gzip already is asked for as it is). Each
answer has to be the bytes its version names, and to be
told what the Worker tells such an answer: to be kept for a year
(`versionHeld` in `beta/_worker.js`). And once a lane, a file is asked for
by a version the lane does not hold, made of this run's own stamp: that
answer has to be told to be kept by no cache. The seconds after a deploy
are when the deployment before answers a new address with its older file,
and this is what stops a browser, or Cloudflare's edge, from keeping it
there for a year. The Worker's tests hold the Worker to that
(`beta/worker_test.py`); this holds the site to it, with Cloudflare in
front.

Then for every page of a lane that says its pages are packed ahead
(`page_copies` in build.json), reading brotli. Each has to be the lane's own
page once decoded, and no longer than the copy that was uploaded: Cloudflare
packs a page again as it passes, a quarter larger, unless the answer says
`no-transform` (the note at `PAGE_COPY` in `beta/_worker.js`), and nothing
but the length of what arrives shows which it did. Either is a warning.

It waits first for the site to show the builds this run made
(`build.json`, each lane's): a deployment takes a few seconds to be the one
that answers.

What it says, and how loudly:

  - an answer that is not the engine fails the run (exit 1), by name, with
    the request that was sent it: other bytes, no file (404 or 410), or
    bytes said to be gzip or brotli that are not. Such an answer is asked
    for again over two minutes (`CONFIRM_SECONDS`) before it is believed,
    since an edge machine can go on answering from the deployment before; an
    answer that comes to be the engine passes, and says so. The deploy has
    happened by then; what failing does is say so, where `start` and `ship`
    repeat it. The same of a file asked for by its version whose bytes are
    not what the version names, and of an answer at a version the lane
    does not hold that is told to be kept for a year.
  - a file that is the bytes asked for and is told less than a year, or a
    version not held whose answer is told to be kept a while, is a warning
    under its own title and passes: a slower visit, not a wrong one.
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
import urllib.parse
import urllib.request
import zlib
from pathlib import Path
from typing import Callable, List, Optional, Sequence, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

from held_versions import NAME as HELD, asked_for  # noqa: E402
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

#: The pauses after an answer that is not the engine, each followed by the same
#: request again, before the answer is believed: an edge machine can go on
#: answering from the deployment before for a while. Of the 72 publishes of
#: December 22 to 24, 2026, 29 met such an answer and 3 met it again 20 s
#: later, which was all that was asked then: each of those was a failed publish.
CONFIRM_SECONDS = (20.0, 40.0, 60.0)

#: What the asking after each pause is called.
ASKING = ("second", "third", "fourth")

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


#: How long the Worker tells a browser to keep a versioned address answered
#: with the version asked for (`beta/_worker.js`): `max-age`, with
#: `immutable`.
A_YEAR = 31536000

#: Warnings of one kind a run prints as annotations: a run page shows ten.
SHOWN = 5

NOT_CHECKED = "The live site was not checked"
NOT_THE_ENGINE = "The live site does not serve the engine that was built"
NOT_THE_FILE = "The live site does not serve a file that was built"
KEPT_WRONGLY = "The live site tells a browser to keep a file that is not the one asked for"
NOT_KEPT = "A file the live site serves is not kept as it should be"
NOT_THE_PAGE = "The live site does not serve a page as it was built"
PACKED_AGAIN = "A page of the live site arrives larger than the copy it was sent from"


class Unlearned(Exception):
    """Something this could not find out. A warning, never a failure."""


class Said(str):
    """A line, and the title it is printed under where that is not the one
    its list has (`NOT_CHECKED` for what was not learned, `NOT_THE_ENGINE`
    for what is wrong)."""

    under: str

    def __new__(cls, line: str, under: str) -> "Said":
        made = super().__new__(cls, line)
        made.under = under
        return made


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


def sent(what: str, answer: Tuple[int, dict, bytes], decode_brotli: Callable[[bytes], Optional[bytes]],
         thing: str) -> Tuple[Optional[bytes], Optional[str], Optional[str]]:
    """`(bytes, wrong, unlearned)` for one answer: the bytes it carries once
    decoded, or one line saying why there are none to judge. `thing` is what
    was asked for, as the line names it."""
    status, headers, body = answer
    if status in NOT_THERE:
        return None, f"{what}: answered {status}, not {thing}", None
    if status != 200:
        return None, None, f"{what}: answered {status}, which says nothing of {thing}"
    encoding = (headers.get("content-encoding") or "").strip().lower()
    if encoding in ("", "identity"):
        return body, None, None
    if encoding == "gzip":
        try:
            return gzip.decompress(body), None, None
        except (OSError, EOFError, ValueError, zlib.error):
            return None, f"{what}: said to be gzip and is not ({len(body):,} bytes)", None
    if encoding == "br":
        try:
            got = decode_brotli(body)
        except ValueError:
            return None, f"{what}: said to be brotli and is not ({len(body):,} bytes)", None
        if got is None:
            return None, None, f"{what}: {len(body):,} bytes of brotli and no brotli here to read them with"
        return got, None, None
    return None, None, f"{what}: sent as {encoding}, which this does not read"


def judged(lane: dict, what: str, answer: Tuple[int, dict, bytes],
           decode_brotli: Callable[[bytes], Optional[bytes]] = brotli_decoded) -> Tuple[Optional[str], Optional[str]]:
    """`(wrong, unlearned)` for one answer to a request for a lane's engine:
    at most one of the two is said, and neither when the answer is the
    engine and is said to be WebAssembly."""
    headers = answer[1]
    engine = lane["engine"]
    got, bad, unknown = sent(what, answer, decode_brotli, "the engine")
    if got is None:
        return bad, unknown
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


def files_of(site: Path, where: str) -> Optional[dict]:
    """What the tree says a lane holds by version (its `versions.json`,
    `beta/held_versions.py`), and every address of the lane that a page or
    script of it asks for by the version held, the engine apart
    (`requests_for` asks for that). None for a lane that says nothing: a
    tree from before lanes did."""
    lane = site / where if where else site
    if not (lane / HELD).is_file():
        return None
    holds = json.loads((lane / HELD).read_text(encoding="utf-8"))
    if not isinstance(holds, dict):
        raise ValueError(f"{HELD} is no list of files by version")
    # In the tree that is uploaded, the other lanes are folders of the root one.
    inside = [other for other in LANES.values() if other] if not where else []
    asks = [(address, version) for address, version in asked_for(lane, holds, apart=inside) if address != ENGINE]
    unpacked = {address: hashlib.sha256(gzip.decompress((lane / address).read_bytes())).hexdigest()
                for address, _ in asks if address.endswith(".gz") and (lane / address).is_file()}
    return {"holds": holds, "asks": asks, "unpacked": unpacked}


def keeping(headers: dict) -> Tuple[bool, bool, str]:
    """What an answer's `Cache-Control` tells a browser: whether to keep it
    for a year and not ask again, whether to keep it nowhere, and the words
    themselves."""
    told = " ".join((headers.get("cache-control") or "").lower().split())
    words = [word.strip() for word in told.split(",")]
    ages = [int(word[len("max-age="):]) for word in words if word.startswith("max-age=") and word[len("max-age="):].isdigit()]
    return "immutable" in words and bool(ages) and min(ages) >= A_YEAR, "no-store" in words, told or "nothing"


def judged_file(version: str, what: str, answer: Tuple[int, dict, bytes],
                decode_brotli: Callable[[bytes], Optional[bytes]] = brotli_decoded,
                unpacked: Optional[str] = None) -> Tuple[str, str]:
    """What an answer at a file's versioned address came to, and the line
    that says so. "right": the bytes the version names, to be kept for a
    year. "slow": those bytes, told anything less. "wrong": other bytes, or
    no file. "unlearned": an answer that says nothing of the file.
    `unpacked` is the sha256 of what a gzip file holds: those bytes are the
    file too (`asked_as`)."""
    got, bad, unknown = sent(what, answer, decode_brotli, "the file")
    if bad:
        return "wrong", bad
    if got is None:
        return "unlearned", unknown or f"{what}: nothing to judge"
    a_year, _, told = keeping(answer[1])
    digest = hashlib.sha256(got).hexdigest()
    if not digest.startswith(version) and digest != unpacked:
        kept = ", and told to keep it for a year: a cache that took this answer holds it until it is emptied" if a_year else ""
        return "wrong", (f"{what}: sent {len(got):,} bytes (sha256 {digest[:12]}) where the version asked for is "
                         f"{version[:12]}{kept}")
    if not a_year:
        return "slow", f"{what}: the file, told `{told}` where the version asked for is kept for a year"
    encoding = (answer[1].get("content-encoding") or "as it is").strip()
    return "right", f"{what}: the file, kept for a year ({len(answer[2]):,} bytes sent, {encoding})"


def judged_other(what: str, answer: Tuple[int, dict, bytes]) -> Tuple[str, str]:
    """The same, for an address that names a version the lane does not hold
    of a file it does: the file is sent all the same, and what is judged is
    what a browser is told to do with it. "wrong" when that is to keep it for
    a year: the rule of `versionHeld` in `beta/_worker.js` is not in force,
    and the seconds after a deploy can leave a browser, or Cloudflare's
    edge, an older file under a new address."""
    if answer[0] != 200:
        return "unlearned", f"{what}: answered {answer[0]}, which says nothing of what a browser is told to keep"
    a_year, nowhere, told = keeping(answer[1])
    if a_year:
        return "wrong", (f"{what}: a version this lane does not hold, and the answer is told `{told}`: a browser keeps "
                         "for a year a file that is not the one its address names")
    if not nowhere:
        return "slow", f"{what}: a version this lane does not hold, told `{told}` where such an answer is for no cache"
    return "right", f"{what}: a version this lane does not hold, sent for no cache"


def pages_of(site: Path, where: str) -> List[Tuple[str, bytes, int]]:
    """The pages of a lane that are packed ahead: each one's address in the
    site, its bytes, and how many its copy is. None of a lane that does not
    say it has the copies."""
    lane = site / where if where else site
    stamp = json.loads((lane / "build.json").read_text(encoding="utf-8"))
    if stamp.get("page_copies") is not True:
        return []
    at = f"/{where}/" if where else "/"
    names = ["", *(f"{page}/" for page in stamp.get("pages") or [])]
    return [(at + name, (lane / name / "index.html").read_bytes(), (lane / name / "index.html.br").stat().st_size)
            for name in names if (lane / name / "index.html.br").is_file()]


def judged_page(what: str, answer: Tuple[int, dict, bytes], page: bytes, packed: int,
                decode_brotli: Callable[[bytes], Optional[bytes]]) -> Tuple[str, str]:
    """What an answer at a page's address came to: "right", "unlearned",
    "other" for a page that is not the lane's, or "again" for one packed
    again on its way here."""
    bytes_of, bad, unknown = sent(what, answer, decode_brotli, "the page")
    if unknown:
        return "unlearned", unknown
    if bad or bytes_of != page:
        return "other", bad or f"{what}: not the page that was uploaded ({len(bytes_of or b''):,} bytes where it is {len(page):,})"
    if len(answer[2]) > packed:
        return "again", f"{what}: {len(answer[2]):,} bytes sent, where the copy uploaded is {packed:,}"
    return "right", f"{what}: the page, as it was packed ({len(answer[2]):,} bytes sent)"


def not_held(lane: dict, holds: dict) -> Optional[Tuple[str, str]]:
    """An address of the lane and a version of it the lane does not hold, to
    ask what an answer that is not the version asked for is told. The
    version is made of this run's stamp, so no two runs ask at one address.
    None for a lane that lists no file to ask it of."""
    names = [name for name in sorted(holds) if name != ENGINE and isinstance(holds[name], str)]
    if not names:
        return None
    name = "shim.js" if "shim.js" in names else names[0]
    version = hashlib.sha256(("no version of " + name + json.dumps(lane["stamp"], sort_keys=True)).encode()).hexdigest()
    if holds[name].startswith(version[:16]):
        version = version[::-1]
    return name, version


def asked_as(address: str) -> Tuple[Optional[str], str]:
    """What a request at a versioned address reads, and the request as a
    line names it. Brotli, as a browser asks; but a file that is gzip
    already (`.gz`: the engine's differences, the opening bank) is asked for
    as it is, since its version is of those bytes. A browser that reads
    brotli is sent what such a file holds, in brotli, at the same address
    (`BANKED` and `DELTA` in `beta/_worker.js`), and once Cloudflare's edge
    keeps that answer it decodes it for whoever reads no encoding: the file
    unpacked, which no version names and the page reads as well. On
    2026-12-22 a good deployment was called wrong for one."""
    accepts = None if address.partition("?")[0].endswith(".gz") else "br"
    return accepts, f"{address} asked for {accepts or 'no encoding'}"


def file_answered(fetcher: Fetch, base: str, address: str, version: Optional[str], *, pause: float,
                  decode_brotli: Callable[[bytes], Optional[bytes]], sleep: Callable[[float], None],
                  unpacked: Optional[str] = None) -> Tuple[str, str]:
    """What one request at a versioned address came to (`judged_file`), or
    with no `version` what one at a version not held did (`judged_other`)."""
    accepts, what = asked_as(address)
    try:
        answer = asked(fetcher, base + address, accepts, pause=pause, sleep=sleep)
    except Unlearned as none:
        return "unlearned", str(none)
    return judged_other(what, answer) if version is None else judged_file(version, what, answer, decode_brotli, unpacked)


def check(site: Path, base: str, *, fetcher: Fetch = fetch, wait: float = WAIT_SECONDS, every: float = ASK_EVERY,
          pause: float = 2.0, confirm: Sequence[float] = CONFIRM_SECONDS, budget: float = BUDGET_SECONDS,
          decode_brotli: Callable[[bytes], Optional[bytes]] = brotli_decoded,
          sleep: Callable[[float], None] = time.sleep,
          clock: Callable[[], float] = time.monotonic, files: bool = False) -> Tuple[List[str], List[str], List[str]]:
    """What was confirmed, what could not be learned, and what is wrong:
    lines to print, in that order of gravity. With `files`, each lane's
    other versioned files are asked for after the engines."""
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
    pauses = tuple(confirm)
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
                # An edge machine still on the deployment before is not this
                # one: asked again before it is believed.
                first, waited = line, 0.0
                for nth, seconds in enumerate(pauses):
                    if kind != "wrong" or (nth and clock() >= until):
                        break
                    sleep(seconds)
                    waited += seconds
                    kind, line = answered(fetcher, base, lane, address, accepts, **how)
                    if kind == "right":
                        line = (f"{what}: the engine at the {ASKING[nth]} asking, {waited:.0f} s after an answer "
                                f"that was not ({first[len(what) + 2:]})")
                if kind == "wrong":
                    # The edge has had its time: the rest is asked again once.
                    pauses = pauses[:1]
            except Exception as fault:  # this request's own: the others are still judged
                kind, line = "unlearned", f"{what}: could not be judged ({said(fault)})"
            {"right": right, "unlearned": unlearned, "wrong": wrong}[kind].append(line)
    if files:
        how = {"pause": pause, "decode_brotli": decode_brotli, "sleep": sleep}

        def put(kind: str, line: str, version: Optional[str]) -> None:
            if kind == "right":
                right.append(Said(line, ""))
            elif kind == "slow":
                unlearned.append(Said(line, NOT_KEPT))
            elif kind == "wrong":
                wrong.append(Said(line, NOT_THE_FILE if version else KEPT_WRONGLY))
            else:
                unlearned.append(line)

        doubted: List[Tuple[str, Optional[str], str, str]] = []  # with what it first came to, and last
        unpacked: dict = {}  # by the address asked for: the sha256 of what a gzip file holds
        for lane in lanes:
            at = lane["at"]
            try:
                told = files_of(site, at.lstrip("/"))
                if told is None:
                    continue
                wanted: List[Tuple[str, Optional[str]]] = [
                    (f"{at}/{urllib.parse.quote(address)}?v={version}", version) for address, version in told["asks"]]
                unpacked.update((f"{at}/{urllib.parse.quote(address)}?v={version}", told["unpacked"].get(address))
                                for address, version in told["asks"])
                other = not_held(lane, told["holds"])
                if other:
                    wanted.append((f"{at}/{urllib.parse.quote(other[0])}?v={other[1]}", None))
            except Exception as fault:  # this lane's list: its engine has been judged, and the other lane is still asked
                unlearned.append(f"{at or '/'}: what the tree says this lane holds by version could not be read ({said(fault)})")
                continue
            unasked = 0
            for address, version in wanted:
                if clock() >= until:
                    unasked += 1
                    continue
                try:
                    kind, line = file_answered(fetcher, base, address, version, unpacked=unpacked.get(address), **how)
                except Exception as fault:  # this request's own: the others are still judged
                    kind, line = "unlearned", f"{asked_as(address)[1]}: could not be judged ({said(fault)})"
                if kind == "wrong":
                    doubted.append((address, version, line, line))
                else:
                    put(kind, line, version)
            if unasked:
                unlearned.append(f"{at or '/'}: {unasked} of its {len(wanted)} versioned addresses were not asked for: "
                                 f"the check had used its {budget:.0f} s")
        # As with an engine: an edge machine still on the deployment before is
        # not this one. One pause for them all.
        waited = 0.0
        for nth, seconds in enumerate(pauses):
            if not doubted:
                break
            sleep(seconds)
            waited += seconds
            still, doubted = doubted, []
            for address, version, first, line in still:
                what = asked_as(address)[1]
                if clock() >= until:
                    if nth:  # wrong twice and more
                        put("wrong", line, version)
                    else:  # an answer not asked for again is not believed
                        unlearned.append(f"{what}: not asked for again: the check had used its {budget:.0f} s, after an "
                                         f"answer that was not ({first[len(what) + 2:]})")
                    continue
                try:
                    again, line_again = file_answered(fetcher, base, address, version, unpacked=unpacked.get(address), **how)
                except Exception as fault:
                    again, line_again = "unlearned", f"{what}: could not be judged ({said(fault)})"
                if again == "wrong":
                    doubted.append((address, version, first, line_again))
                    continue
                if again in ("right", "slow"):
                    line_again = (f"{line_again[len(what) + 2:]} at the {ASKING[nth]} asking, {waited:.0f} s after an answer "
                                  f"that was not ({first[len(what) + 2:]})")
                    line_again = f"{what}: {line_again}"
                put(again, line_again, version)
        for _, version, _, line in doubted:
            put("wrong", line, version)
        # The pages that are packed ahead. One that is not the lane's is asked
        # for again after a pause, as the files are.
        asks: List[Tuple[str, bytes, int]] = []
        for lane in lanes:
            try:
                asks += pages_of(site, lane["at"].lstrip("/"))
            except Exception as fault:
                unlearned.append(f"{lane['at'] or '/'}: the tree's copies of its pages could not be read ({said(fault)})")
        for next_pause in (*pauses, None):
            others = []
            for address, page, packed in asks:
                what = f"{address} asked for br"
                if clock() >= until:
                    unlearned.append(f"{what}: not asked: the check had used its {budget:.0f} s")
                    continue
                try:
                    kind, line = judged_page(what, asked(fetcher, base + address, "br", pause=pause, sleep=sleep), page, packed,
                                             decode_brotli)
                except Exception as fault:
                    kind, line = "unlearned", str(fault) if isinstance(fault, Unlearned) else f"{what}: could not be judged ({said(fault)})"
                if kind == "right":
                    right.append(line)
                elif kind == "other" and next_pause is not None:
                    others.append((address, page, packed))
                else:
                    under = {"other": NOT_THE_PAGE, "again": PACKED_AGAIN}.get(kind)
                    unlearned.append(Said(line, under) if under else line)
            asks = others
            if not asks:
                break
            sleep(next_pause)
    if wrong:
        # A deployment that came after this run's, while it was being asked,
        # is not this run's fault.
        try:
            shows(base, lanes, fetcher, wait=0, every=every, clock=clock, sleep=sleep)
        except Unlearned as none:
            count = "1 answer was" if len(wrong) == 1 else f"{len(wrong)} answers were"
            whose = "what this run built" if any(isinstance(line, Said) for line in wrong) else "this run's engine"
            unlearned.append(f"the site stopped showing this run's builds while it was being asked "
                             f"({str(none).partition(': ')[2]}): {count} not {whose}, the first: {wrong[0]}")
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
        right, unlearned, wrong = check(args.site, args.url, wait=args.wait_seconds, files=True)
    except Exception as fault:  # this script's own: never a publish's
        print(f"::warning title={NOT_CHECKED}::beta/live_check.py failed by itself: {said(fault)}")
        return 0
    for line in right:
        print(f"    ok  {line}")
    shown: dict = {}
    for line in unlearned:
        title = line.under if isinstance(line, Said) else NOT_CHECKED
        shown[title] = shown.get(title, 0) + 1
        # A run page shows ten annotations: the first few of a kind that can
        # come by the dozen, and the rest as lines of the log.
        if title == NOT_CHECKED or shown[title] <= SHOWN:
            print(f"::warning title={title}::{' '.join(line.split())}")
        else:
            print(f"    slow  {' '.join(line.split())}")
    for title, count in shown.items():
        if title != NOT_CHECKED and count > SHOWN:
            print(f"::warning title={title}::and {count - SHOWN} more, in the lines of this step marked slow")
    for line in wrong:
        title = line.under if isinstance(line, Said) else NOT_THE_ENGINE
        print(f"::error title={title}::{' '.join(line.split())}", file=sys.stderr)
    if wrong:
        if not any(isinstance(line, Said) for line in wrong):
            what = "is serving an engine this run did not build"
        elif all(isinstance(line, Said) and line.under == KEPT_WRONGLY for line in wrong):
            what = "tells a browser to keep for a year a file that is not the one it asked for"
        else:
            what = "is serving what this run did not build"
        print(f"{args.url} {what}, at {len(wrong)} of the requests above. "
              "The deploy has happened: what is live is what is wrong.", file=sys.stderr)
        return 1
    if not unlearned:
        asked_of = sum(1 for line in right if isinstance(line, Said))
        also = f", and the {asked_of} other addresses its pages ask for by version" if asked_of else ""
        print(f"{args.url} serves the engines this run built, every way they were asked for{also}.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
