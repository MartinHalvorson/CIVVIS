#!/usr/bin/env python3
"""What of an assembled site is uploaded: all of it but an engine the site
serves from its copies.

    python3 beta/upload_tree.py site --serve-from-copies test

Cloudflare Pages takes no file over 25 MiB. The engine, `civvis.wasm`, was
17.9 MB on 2026-12-15 and growing by about a megabyte a day, and it is one
file. Past the limit an upload that holds it is refused whole, and nothing
merged reaches civvis.ai until the engine shrinks.

It need not be uploaded. Beside it `beta/publish.sh` writes the engine again
in brotli (3.8 MB that day) and in gzip (5.9 MB), and `beta/_worker.js`
answers every request for the engine from one of the two and never asks the
deployment for the file itself: brotli to a browser that reads it, which is
all of them and what they were already sent; gzip to whatever does not.

So, run on the assembled site after its checks and before the upload, this
takes the engine itself out of:

  - each lane named with `--serve-from-copies` (`root` is `/`, `test` is
    `/test`), so that the way of serving a site falls back on is one a lane
    is served by every day and not one first tried on the day it is needed;
  - any lane whose engine is over the limit, named or not, since that file
    cannot be uploaded at all.

An engine is taken out only when what is left can stand for it: the Worker
in the tree is one that serves the engine from its copies, both copies are
there, and each decodes to the engine byte for byte. Otherwise a named lane
keeps its engine and the run says why, and an engine over the limit, which
can neither be kept nor left out, fails the run.

Last, every file left is held to the limit, here, by name, where the upload
would refuse the whole site in words about the upload.

The site's own checks (`beta/verify.py`) serve a lane from disk with a plain
file server that knows nothing of copies, and the desktop apps carry the
engine itself: both read the lane before this runs or never see this tree.
"""

from __future__ import annotations

import argparse
import gzip
import os
import shutil
import subprocess
import sys
from pathlib import Path
from typing import Iterable, List, Optional, Sequence, Tuple

#: The most Cloudflare Pages takes in one file.
FILE_LIMIT = 25 * 1024 * 1024

#: The lanes of an assembled site, by the name `beta/verify.py` mounts them
#: under, and where each is in the tree.
LANES = {"root": "", "test": "test"}

ENGINE = "civvis.wasm"

#: The function of `beta/_worker.js` that answers the engine from its gzip
#: copy, every request its brotli copy did not, without asking the deployment
#: for the file. A tree whose Worker has no such function would ask for an
#: engine left out of it, and be told 404, or be sent the engine of an
#: earlier deployment: Pages goes on serving a file at an address for up to
#: a week after a deployment drops it. (The Worker of the morning of
#: 2026-12-15, whose function was `engineOfLastResort`, asked for the file
#: first and was sent just that; this name is not that Worker's.)
#: `beta/upload_tree_test.py` holds the Worker as it ships to this name.
WORKER_SERVES_COPIES = "async function engineFromItsGzipCopy("


def brotli_decoded(path: Path) -> Optional[bytes]:
    """The bytes a brotli file decodes to, or None when it does not decode
    or there is no `brotli` here to decode it with."""
    tool = shutil.which("brotli")
    if not tool:
        return None
    ran = subprocess.run([tool, "-dc", str(path)], capture_output=True, check=False)
    return ran.stdout if ran.returncode == 0 else None


def gzip_decoded(path: Path) -> Optional[bytes]:
    try:
        return gzip.decompress(path.read_bytes())
    except (OSError, EOFError, ValueError):
        return None


def cannot_stand_in(site: Path, lane: Path) -> Optional[str]:
    """Why this lane's engine cannot be served from its copies, or None when
    it can: the tree's Worker does that, and both copies are the engine."""
    worker = site / "_worker.js"
    try:
        knows = WORKER_SERVES_COPIES in worker.read_text(encoding="utf-8")
    except OSError:
        knows = False
    if not knows:
        return "the tree's _worker.js does not serve the engine from its copies"
    engine = (lane / ENGINE).read_bytes()
    for name, decoded, what in (
        (ENGINE + ".br", brotli_decoded, "brotli"),
        (ENGINE + ".gz", gzip_decoded, "gzip"),
    ):
        copy = lane / name
        if not copy.is_file():
            return f"it has no {what} copy ({name})"
        if what == "brotli" and not shutil.which("brotli"):
            return "there is no brotli here to read its brotli copy with"
        if decoded(copy) != engine:
            return f"its {what} copy ({name}) does not decode to the engine"
    return None


def leave_out(site: Path, named: Iterable[str]) -> Tuple[List[str], List[str], List[str]]:
    """Take each engine out of `site` that is to be served from its copies.

    Returns what was done, what was left as it was and why, and what is
    wrong: lines to print, in that order of gravity. An engine over the limit
    that could not be left out is in the last, with the reason; `too_large`
    finds the same file again and says less, so `main` says it once.
    """
    done: List[str] = []
    kept: List[str] = []
    wrong: List[str] = []
    named = set(named)
    for name, where in LANES.items():
        lane = site / where if where else site
        engine = lane / ENGINE
        at = f"/{where}/{ENGINE}" if where else f"/{ENGINE}"
        if not engine.is_file():
            if name in named:
                kept.append(f"{at}: no engine in the tree to leave out")
            continue
        size = engine.stat().st_size
        over = size > FILE_LIMIT
        if name not in named and not over:
            continue
        why_not = cannot_stand_in(site, lane)
        if why_not is None:
            engine.unlink()
            copies = ", ".join(
                f"{(lane / (ENGINE + suffix)).stat().st_size:,} bytes of {what}"
                for suffix, what in ((".br", "brotli"), (".gz", "gzip")))
            done.append(
                f"{at}: left out of the upload ({size:,} bytes"
                + (f", over the {FILE_LIMIT:,} Cloudflare Pages takes in one file" if over else "")
                + f"); the site serves it from {copies}")
        elif over:
            wrong.append(
                f"{at} is {size:,} bytes, over the {FILE_LIMIT:,} that Cloudflare Pages takes in one file, "
                f"and cannot be served from its copies instead: {why_not}")
        else:
            kept.append(f"{at}: uploaded as it is ({size:,} bytes), because {why_not}")
    return done, kept, wrong


def too_large(site: Path) -> List[Tuple[str, int]]:
    """Every file of the tree over what Pages takes in one, largest first:
    its address in the site and its size."""
    found = []
    for path in site.rglob("*"):
        if path.is_file() and not path.is_symlink():
            size = path.stat().st_size
            if size > FILE_LIMIT:
                found.append((size, "/" + path.relative_to(site).as_posix()))
    return [(name, size) for size, name in sorted(found, reverse=True)]


def main(argv: Optional[Sequence[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("site", type=Path, help="the assembled site: the stable lane, with the head lane at test/")
    parser.add_argument(
        "--serve-from-copies", nargs="*", default=[], choices=sorted(LANES), metavar="LANE",
        help="lanes whose engine is left out whatever its size: root, test")
    args = parser.parse_args(argv)
    if not args.site.is_dir():
        print(f"{args.site} is not a directory", file=sys.stderr)
        return 2

    done, kept, wrong = leave_out(args.site, args.serve_from_copies)
    for name, size in too_large(args.site):
        if not any(line.startswith(f"{name} is ") for line in wrong):
            wrong.append(f"{name} is {size:,} bytes, over the {FILE_LIMIT:,} that Cloudflare Pages takes in one file")
    annotate = os.environ.get("GITHUB_ACTIONS") == "true"
    for line in done:
        print(line)
    for line in kept:
        print(f"::warning title=An engine was not left out of the upload::{line}" if annotate else f"kept: {line}")
    for line in wrong:
        print(f"::error title=A file Cloudflare Pages will not take::{line}" if annotate else line, file=sys.stderr)
    if not (done or kept or wrong):
        print("nothing to leave out: every file is uploaded as it is")
    return 1 if wrong else 0


if __name__ == "__main__":
    raise SystemExit(main())
