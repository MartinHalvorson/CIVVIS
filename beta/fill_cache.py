"""What one build of the site works out once and its page scripts share.

`beta/publish.sh` fills every page of a lane with a process of its own, several
at a time, and many of them read the same things: the run ledger, a page's
whole record, the self-play reports. It names a folder for the build in
`CIVVIS_FILL_CACHE`, and what one script has read is kept there for the next.
Outside a publish the variable is not set, and nothing is kept.

A record is kept as JSON, so one read back has lists where the script that
built it had tuples, and a dict's keys are text.
"""

from __future__ import annotations

import hashlib
import json
import os
import pathlib
import subprocess
import typing

#: What `held` answers when nothing is kept, which a kept `null` is not.
NOTHING = object()


def folder() -> pathlib.Path | None:
    """The folder of this build, or `None` outside a publish."""
    named = os.environ.get("CIVVIS_FILL_CACHE")
    return pathlib.Path(named) if named else None


def place(name: str, *read_from: object) -> pathlib.Path | None:
    """The file the record `name` is kept in, or `None` outside a publish.
    `read_from` is what it is worked out from (a tree, a revision, a file's
    `stamp`): a record worked out from something else has another file. What
    takes a while to find is given as a function, called only in a publish."""
    kept_in = folder()
    if kept_in is None:
        return None
    if read_from:
        told = "\0".join(str(each() if callable(each) else each) for each in read_from)
        name += "_" + hashlib.sha256(told.encode("utf-8")).hexdigest()[:16]
    return kept_in / f"{name}.json"


def held(at: pathlib.Path | None) -> typing.Any:
    """What is kept `at` a `place`, or `NOTHING` when nothing readable is."""
    if at is None:
        return NOTHING
    try:
        return json.loads(at.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return NOTHING


def keep(at: pathlib.Path | None, record: object) -> None:
    """Keep `record` at a `place`. One that cannot be written is not kept, and
    the next script works it out again."""
    if at is None:
        return
    # Several scripts may be writing the same record: each writes a file of its
    # own, and a reader sees one whole record or another.
    own = at.with_suffix(f".{os.getpid()}.tmp")
    try:
        at.parent.mkdir(parents=True, exist_ok=True)
        own.write_text(json.dumps(record, ensure_ascii=False, separators=(",", ":")), encoding="utf-8")
        own.replace(at)
    except OSError:
        pass


def kept(at: pathlib.Path | None, build: typing.Callable[[], typing.Any],
         usable: typing.Callable[[typing.Any], bool] = lambda record: record is not None) -> typing.Any:
    """The record kept `at` a `place`, or what `build` makes of it, kept there
    for the next script. One that is not `usable` is built again: by default a
    `None`, which is a script's word that it could not read its sources."""
    record = held(at)
    if record is NOTHING or not usable(record):
        record = build()
        keep(at, record)
    return record


def stamp(path: pathlib.Path) -> str:
    """A file's size and time, to tell a record of it from one of another
    version (`place`); empty when there is no file."""
    try:
        found = path.stat()
    except OSError:
        return ""
    return f"{found.st_size}:{found.st_mtime_ns}"


def revision(source: pathlib.Path, ref: str) -> str | None:
    """The commit or tree a `ref` of the repository at `source` stands at, or
    `None` when it has none."""
    try:
        shown = subprocess.run(["git", "-C", str(source), "rev-parse", "--verify", "--quiet", ref],
                               capture_output=True, text=True, check=False)
    except OSError:
        return None
    return shown.stdout.strip() or None if shown.returncode == 0 else None
