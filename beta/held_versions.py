#!/usr/bin/env python3
"""What a lane holds, by version: its `versions.json`.

    python3 beta/held_versions.py <lane>

A page asks for each of its files by a version: `civvis.wasm?v=<sha256>`,
`assets/app.js?v=<sha256>`. The version is the file's own bytes hashed
(`beta/cache_bust.py`), so the site's Worker (`beta/_worker.js`) tells a
browser to keep the answer for a year and not ask again: changed bytes
always have a new address.

That holds while the deployment that answers is the one the page came from.
For some seconds after a deploy it need not be. The deployment before goes
on answering some requests, and asked for the new version's address it sends
the file it has, the old one, and said "keep this for a year" of it.

On 2026-12-15 the publish's own check of the live site (`beta/live_check.py`,
its first run inside a publish) asked for the head lane's engine at its new
address, `/test/civvis.wasm?v=72de4c7f...`, six seconds after the deploy
step ended and after both lanes' `build.json` showed the new build. It was
sent 18,942,357 bytes whose sha256 was `61d12372...`: the engine of the
deployment before, byte for byte, by that deployment's own record. Twenty
seconds later the same request got the engine it named. A browser in those
seconds would have kept the older engine under the new address, and for a
file that changes seldom (a picture atlas, a small script) gone on using
the old one until the file changed again, with nothing on the site wrong.
Nor is it one browser's matter: Cloudflare keeps such an answer for a
script or a picture at its edge and sends it to whoever asks next.

So each lane says what it holds: this file, `versions.json` at the lane's
root, the sha256 of every file a versioned address can name. The Worker
reads the list of the deployment it is part of, and says "for a year" only
of an answer whose version is the one asked for. A file the lane holds at
another version is sent for that visit and for no cache (`no-store`), and
the next request is answered by whichever deployment answers it. Where
there is no list, or the list does not name the file, the answer is what
an address with no version gets: asked about again (which Cloudflare makes
four hours, for a script or a picture).

What is listed is what the Worker's rule can be asked of with a `?v=`
(`versioned`, the same three tests): every `.js`, the engine, and
everything under an `assets/` folder, the gzip files of the opening bank
and of the engine's differences among them, since those are asked for by
their own names. Not the `.br` copies, which answer in a file's place and
are never asked for.

A version is the whole sha256 or its first sixteen digits or more: the bank
and the differences are asked for by sixteen.

It is written last, when every file is what will be published. It also
reads the lane's pages and scripts and warns (never fails) of a `?v=` that
is not the version of the file it names: such a file is kept by no cache
and downloaded again on every visit, which is slow and breaks nothing, and
a publish is not refused for it. (`beta/publish_lanes_test.py` holds a
lane `publish.sh` builds to having none, where a change that makes one can
still be mended: in its pull request.)

Every lane has the file. Where this script fails, `publish.sh` writes an
empty list in its place and says so: an address a deployment has no file at
is answered, for up to a week, with the file an earlier deployment had
there, and the Worker would read the list of the lane before.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import re
import sys
from pathlib import Path
from typing import Dict, Iterator, List, Sequence, Tuple

#: The list's name, at the root of a lane.
NAME = "versions.json"

#: The fewest digits a version is asked by.
LEAST_DIGITS = 16

#: A reference to a file by its version, as a page or a script writes one.
REFERENCE = re.compile(r"""["'(`]((?:\.\./)*[A-Za-z0-9_][A-Za-z0-9_./-]*)\?v=([0-9a-f]{%d,64})\b""" % LEAST_DIGITS)


def versioned(relative: str) -> bool:
    """Whether the Worker can say "keep this for a year" of an answer at this
    address of a lane: the rule of `versionedBuildFile` in `beta/_worker.js`,
    of the address inside its lane. The stored copies are no addresses."""
    address = "/" + relative
    if address.endswith(".br") or relative in (NAME, "_worker.js"):
        return False
    return address.endswith(".js") or address.endswith(".wasm") or "/assets/" in address


def held(lane: Path) -> Dict[str, str]:
    """The sha256 of every file of the lane a versioned address can name, by
    its address inside the lane."""
    listed = {}
    for path in sorted(lane.rglob("*")):
        relative = path.relative_to(lane).as_posix()
        if path.is_file() and versioned(relative):
            listed[relative] = hashlib.sha256(path.read_bytes()).hexdigest()
    return listed


def references(lane: Path, apart: Sequence[str] = ()) -> Iterator[Tuple[str, str, str, List[str]]]:
    """Each `?v=` a page or script of the lane writes, once a file: the file
    it is written in, the name as written, the version, and the addresses
    inside the lane the name can mean. A page's is read from where the page
    is, as a browser reads it. A script's is read from where the script is,
    from the lane's root, and from `home/`: a script names its files as the
    page that loads it does. `apart` are folders at the lane's
    root that are no part of it: in the tree a publish uploads, the head
    lane is a folder of the stable one."""
    for path in sorted(lane.rglob("*")):
        relative = path.relative_to(lane).as_posix()
        if relative.split("/")[0] in apart or not path.is_file() or path.suffix not in (".html", ".js"):
            continue
        text = path.read_text(encoding="utf-8", errors="replace")
        seen = set()
        for named, version in REFERENCE.findall(text):
            if (named, version) in seen:
                continue
            seen.add((named, version))
            places = []
            for base in ((path.parent,) if path.suffix == ".html" else (path.parent, lane, lane / "home")):
                try:
                    places.append((base / named).resolve().relative_to(lane.resolve()).as_posix())
                except ValueError:  # it points out of the lane
                    continue
            yield relative, named, version, places


def strangers(lane: Path, listed: Dict[str, str]) -> List[str]:
    """Each `?v=` a page or script of the lane writes that is not the version
    of a file the lane holds, as a line to print."""
    return [f"{written_in} asks for {named} by {version[:16]}, which is not the version of a file the lane holds"
            for written_in, named, version, places in references(lane)
            if not any(listed.get(place, "").startswith(version) for place in places)]


def asked_for(lane: Path, listed: Dict[str, str], apart: Sequence[str] = ()) -> List[Tuple[str, str]]:
    """Every address of the lane that a page or script of it asks for by the
    version the lane holds, with the version as it is written (an address is
    its `?v=` too, to a cache): what a visit asks the site for and is told to
    keep. In order, each once. `beta/live_check.py` asks the live site for
    them."""
    asked = set()
    for _, _, version, places in references(lane, apart):
        for place in places:
            if place.split("/")[0] not in apart and listed.get(place, "").startswith(version):
                asked.add((place, version))
                break
    return sorted(asked)


def main(argv=None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("lane", type=Path, help="a built lane: the folder `beta/publish.sh` wrote")
    args = parser.parse_args(argv)
    if not args.lane.is_dir():
        print(f"{args.lane} is not a folder", file=sys.stderr)
        return 1
    listed = held(args.lane)
    (args.lane / NAME).write_text(json.dumps(listed, sort_keys=True, separators=(",", ":")) + "\n", encoding="utf-8")
    print(f"  versions    {len(listed)} files a versioned address can name, in {NAME}")
    for line in strangers(args.lane, listed):
        print(f"::warning title=A version that names no file here::{line}; no cache keeps it, and it is downloaded on every visit")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
