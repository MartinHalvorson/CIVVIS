#!/usr/bin/env python3
"""Small helpers shared by tools/ scripts.

`tools/` grew to 139 scripts with no shared module: dozens of them
`sys.path.insert` the tools directory and re-derive the same handful of
things -- where the repo root is, how to shell out to `git` and swallow its
failures the same way, and how to find the most recent run directory under a
runs root. This module exists so those get written once.

It is imported the same way every other tool-to-tool import in this
directory works (see how 16 files import `civ6_env`): the importer inserts
`tools/` onto `sys.path` before importing, so this file has no import-time
dependency on being run from a particular working directory.

    import sys
    from pathlib import Path
    sys.path.insert(0, str(Path(__file__).resolve().parent))
    import _common  # noqa: E402

This module is intentionally small and dependency-free (standard library
only) so it stays safe to import from anywhere in `tools/`, including from
scripts invoked as plain `python3 tools/x.py` with no package context.
"""

from __future__ import annotations

import datetime
import hashlib
import json
import os
import re
import subprocess
import tempfile
from pathlib import Path


def repo_root() -> Path:
    """Return the repository root (the parent of the `tools/` directory).

    Computed from this file's own location -- the same
    `Path(__file__).resolve().parent.parent` convention every standalone
    tool in this directory already uses -- rather than shelling out to git,
    so it works even when a script is run outside a git checkout (e.g. from
    an extracted archive) and never blocks on the git executable.
    """
    return Path(__file__).resolve().parent.parent


#: Where a person is sent to read the source, file an issue or fetch a
#: release. The site forwards every path under it to the same path of the
#: repository (`sourceAnswer` in `beta/_worker.js`), so a page, a document or
#: an app's Help menu never spells the repository's owner.
SOURCE_URL = "https://civvis.ai/github"

_GITHUB_ORIGIN = re.compile(
    r"^(?:https://(?:[^@/\s]+@)?github\.com/|git@github\.com:|ssh://git@github\.com/)"
    r"(?P<slug>[A-Za-z0-9._-]+/[A-Za-z0-9._-]+?)(?:\.git)?/?$"
)


def slug_of_origin(url: str) -> str:
    """`owner/name` out of a GitHub remote URL, or "" when it is not one."""
    match = _GITHUB_ORIGIN.match((url or "").strip())
    return match.group("slug") if match else ""


def repository_slug(root: Path | str | None = None) -> str:
    """This repository's `owner/name` on GitHub, asked for rather than written.

    The owner of a repository is an account, and an account's name is a
    person's: nothing in this tree spells it (`test_no_personal_information`
    holds that), so a tool that calls GitHub's API asks here. A workflow is
    told (`GITHUB_REPOSITORY`); a checkout reads its own `origin`. Returns ""
    when neither says, and the caller's request then fails naming nothing,
    which is the honest outcome for a tree that is not a clone of anything.
    Moving the repository to another owner therefore needs no edit here.
    """
    told = os.environ.get("GITHUB_REPOSITORY", "").strip()
    if told:
        return told
    return slug_of_origin(git("config", "--get", "remote.origin.url", cwd=root or repo_root()))


_GITHUB_PAGE = re.compile(
    r"^https://github\.com/(?P<slug>[A-Za-z0-9._-]+/[A-Za-z0-9._-]+)(?P<rest>(?:[/?#].*)?)$"
)


def source_link(url: str | None, root: Path | str | None = None) -> str | None:
    """`url` as a reader is shown it: a page of this repository on GitHub
    becomes the same page under `SOURCE_URL`.

    GitHub's API answers with `html_url`, which spells the repository's owner.
    A report, a receipt or a log line that passes it on publishes the name
    `repository_slug` exists to keep out of the tree: the tree stays clean and
    what it writes does not. Any other address, and None, comes back as given.
    """
    match = _GITHUB_PAGE.match(url or "")
    if not match or match.group("slug").lower() != repository_slug(root).lower():
        return url
    return SOURCE_URL + match.group("rest")


def public_text(text: str) -> str:
    """`text` as it may be published in an issue, a comment or a summary.

    A report quotes what it finds: branch names, commit subjects, pull request
    titles. Those were written before 2026-12-11, when a machine ID could be
    built from a person's name, and a commit subject cannot be edited after
    the fact. The check on tracked files never sees a report's output, so the
    report passes it through the rewrite `tools/impersonal.py` applies to
    evidence: each name becomes a stand-in of the same length, and text that
    names nobody comes back unchanged.
    """
    import impersonal  # here, not at the top: that module is not needed to import this one

    return impersonal.rewritten(text.encode("utf-8")).decode("utf-8", "replace")


def run(
    cmd,
    *,
    cwd: Path | str | None = None,
    check: bool = True,
    capture: bool = True,
    env: dict | None = None,
) -> subprocess.CompletedProcess:
    """Run a subprocess in text mode and return its `CompletedProcess`.

    A thin wrapper around `subprocess.run` with this fleet's common
    defaults: `text=True` always, `capture_output=True` unless
    `capture=False` (to let a long-running child stream to the parent's own
    stdout/stderr), and `check=True` by default so a nonzero exit raises
    `CalledProcessError` unless the caller opts out.
    """
    kwargs: dict = {"text": True, "cwd": cwd, "env": env, "check": check}
    if capture:
        kwargs["capture_output"] = True
    return subprocess.run(cmd, **kwargs)


def git(*args: str, cwd: Path | str | None = None) -> str:
    """Run a git command and return its stdout.

    Mirrors the idiom already duplicated in `tools/overwrite_guard.py` and
    `tools/stranded_work_report.py`: `check=False`, UTF-8 decoding with
    `errors="replace"`, and the raw stdout is returned even on failure
    (often empty) rather than raising -- callers that treat "no output" as
    "no answer" keep working unchanged.
    """
    return subprocess.run(
        ["git", *args],
        capture_output=True,
        text=True,
        encoding="utf-8",
        errors="replace",
        check=False,
        cwd=cwd,
    ).stdout


def newest_run(run_dir: Path | str, pattern: str) -> Path | None:
    """Return the most recently modified immediate subdirectory of
    `run_dir` that contains a file named `pattern`, ranked by that file's
    mtime -- or `None` if no subdirectory qualifies.

    Matches the shape duplicated in `tools/civ6_watchdogs.py` and
    `tools/civ6_civvis_status.py`, both of which scan a runs root
    (`~/civvis-civ6-runs/control`) for the newest run directory that has
    already written an `events.jsonl`.
    """
    run_dir = Path(run_dir)
    candidates = [p for p in run_dir.iterdir() if (p / pattern).exists()]
    if not candidates:
        return None
    return max(candidates, key=lambda p: (p / pattern).stat().st_mtime)


def read_events(path: Path | str) -> list:
    """Parse a JSON-lines events file into a list of dicts, skipping any
    line that fails to parse.

    `path` may be the events file itself, or a run directory containing
    `events.jsonl` (the layout `~/civvis-civ6-runs/control/<run>/` uses) --
    a directory is resolved to `<path>/events.jsonl` automatically.
    """
    path = Path(path)
    if path.is_dir():
        path = path / "events.jsonl"
    events = []
    for line in path.read_text(errors="replace").splitlines():
        try:
            events.append(json.loads(line))
        except ValueError:
            continue
    return events


def utc_now() -> datetime.datetime:
    """Return the current time as a timezone-aware UTC `datetime`.

    Matches the idiom already used throughout `tools/` (`datetime.now(
    timezone.utc)`) in preference to the deprecated, naive
    `datetime.utcnow()`.
    """
    return datetime.datetime.now(datetime.timezone.utc)


def utc_stamp(moment: float | None = None) -> str:
    """An instant as every record here writes one, `2026-12-24T16:06:36Z`:
    `moment` in seconds since the epoch, or now."""
    at = utc_now() if moment is None else datetime.datetime.fromtimestamp(moment, datetime.timezone.utc)
    return at.strftime("%Y-%m-%dT%H:%M:%SZ")


def write_json_atomic(path: Path, payload: dict) -> None:
    """Write `payload` so that a reader sees the old file or the whole new one,
    never part of it, and it survives the machine going down."""
    path.parent.mkdir(parents=True, exist_ok=True)
    temporary: str | None = None
    try:
        with tempfile.NamedTemporaryFile(
            "w", encoding="utf-8", dir=path.parent,
            prefix=f".{path.name}.", suffix=".tmp", delete=False,
        ) as handle:
            temporary = handle.name
            json.dump(payload, handle, indent=2, sort_keys=True)
            handle.write("\n")
            handle.flush()
            os.fsync(handle.fileno())
        os.replace(temporary, path)
    except OSError:
        if temporary:
            Path(temporary).unlink(missing_ok=True)
        raise


def sha256_file(path: Path) -> str:
    """The sha256 of the whole file at `path`, read a piece at a time."""
    with path.open("rb") as stream:
        digest = hashlib.sha256()
        while piece := stream.read(1024 * 1024):
            digest.update(piece)
    return digest.hexdigest()


def pull_request_files(listing: str | None = None) -> set[str] | None:
    """The files the pull request under test changes, or None when that is not
    known: on a push to `main`, on a developer's machine, or when the list
    cannot be read.

    The workflow writes them, NUL-separated, to the file `CIVVIS_CHANGED_FILES`
    names (`tests.yml`, "List what this pull request changes"). A check that
    reads the whole tree holds a pull request to these files only; None means
    the run answers for everything.
    """
    listing = os.environ.get("CIVVIS_CHANGED_FILES", "") if listing is None else listing
    if not listing:
        return None
    try:
        raw = Path(listing).read_bytes()
    except OSError:
        return None
    return {name for name in raw.decode("utf-8", "surrogateescape").split("\0") if name}


def strip_rust_comments(text: str) -> str:
    """`text` without its `/* */` and `//` comments, so a name a comment
    mentions is not read as code. Knows nothing of strings: a `//` inside one
    is cut too."""
    text = re.sub(r"/\*.*?\*/", "", text, flags=re.DOTALL)
    return re.sub(r"//[^\n]*", "", text)
