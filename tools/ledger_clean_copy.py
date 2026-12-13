#!/usr/bin/env python3
"""A copy of the run ledger whose logs name nobody, built beside the ledger.

The `ledger` branch holds every live game's summary and event log. The check
on personal information reads tracked files of `main`, and the ledger is a
branch of its own, so nothing read it: on 2026-12-12 every event log written
before that day (6,600 of them, 35 GB) carried one line, the path of the run's
orders file, that spelled the home directory of the account the game ran
under. Logs written since carry none.

`copy` builds the same tree under another ref (`refs/civvis/ledger-clean`,
which no clone and no checkout fetches by default), a part at a time:

  * a file the check accepts is carried over as the blob it is, nothing sent;
  * a file it refuses goes through `impersonal.rewritten`, the same-length
    rewrite the reports use, is checked again, and is stored the way the
    ledger stores it (gzip, level 9, no timestamp);
  * a file the rewrite cannot make acceptable is left out and counted, and
    `check` then fails.

Each part is one commit of at most `--chunk-mb` of logs, pushed before the
next one starts, so a run that is cut off loses one part and the next run
goes on from what the ref already holds. It works in a scratch repository
that keeps trees only: the logs of a part are fetched in one request,
rewritten, pushed and dropped, so 35 GB never has to fit on the machine. It
is meant for a workflow run (ledger-clean-manual-only.yml), where the
transfer is inside the host's network.

Nothing here asks the tree for a file's size. In a repository without the
files, git answers that question by fetching every file, one request each
(the first trial, 2026-12-12: ten minutes and 485 MB for the listing alone).
A part is picked by count, and cut to `--chunk-mb` once its files are here.

`check` says whether the copy holds every path the ledger has.

`swap` makes the copy the ledger: it copies whatever arrived since, then
moves `ledger` to the copy with a lease on the tip it read, so a run
published in between makes it start over and nothing is lost. The ledger's
publishers fetch the tip with a forced refspec and commit on what they find
(`civ6_ladder.ledger_tip`), so they follow the move. It replaces a branch's
history and is not undone from here, so it asks for `--yes`, and no workflow
calls it.
"""
from __future__ import annotations

import argparse
import base64
import gzip
import io
import multiprocessing
import os
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path
from typing import Dict, Iterable, List, Optional, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))

import commit_identity  # noqa: E402
import impersonal  # noqa: E402
import test_no_personal_information as check_names  # noqa: E402

SOURCE = "refs/heads/ledger"
TARGET = "refs/civvis/ledger-clean"
CHUNK_MB = 1200
#: Logs asked for at a time. They average 5 MB and the largest is 20 MB, so
#: this is about a gigabyte; a heavier pick is cut to CHUNK_MB after the fetch.
FILES = 200
#: Stop starting parts after this long; a hosted job is cut at six hours.
SECONDS = 19_000
#: Small files (summaries, the results file) are settled before the logs, and
#: again on every run: unlike a log, the results file is written anew.
LOG_SUFFIX = ".jsonl.gz"

Tree = Dict[str, str]  # path -> blob


def git(repo: Path, *args: str, stdin: Optional[bytes] = None,
        env: Optional[dict] = None, check: bool = True) -> bytes:
    done = subprocess.run(["git", "-C", str(repo), *args], input=stdin,
                          capture_output=True, env={**os.environ, **(env or {})})
    if check and done.returncode != 0:
        raise RuntimeError(f"git {' '.join(args[:6])} failed ({done.returncode}): "
                           f"{done.stderr.decode(errors='replace').strip()[-400:]}")
    return done.stdout


def refuses(data: bytes) -> bool:
    return any(True for _ in check_names.findings(data))


def packed(data: bytes) -> bytes:
    """As the ledger stores a log: gzip, level 9, no timestamp, no name."""
    out = io.BytesIO()
    with gzip.GzipFile(fileobj=out, mode="wb", compresslevel=9, mtime=0) as stream:
        stream.write(data)
    return out.getvalue()


def cleaned(path: str, stored: bytes) -> Tuple[str, Optional[bytes]]:
    """What becomes of one stored file: ("same", None) when the check accepts
    it, ("rewritten", bytes) when the rewrite made it acceptable, and
    ("refused", None) when it did not."""
    is_log = path.endswith(".gz")
    try:
        inner = gzip.decompress(stored) if is_log else stored
    except (OSError, EOFError):
        # Not the archive its name says: judged as the bytes it is.
        is_log, inner = False, stored
    if not refuses(inner):
        return "same", None
    fresh = impersonal.rewritten(inner)
    if refuses(fresh):
        return "refused", None
    return "rewritten", packed(fresh) if is_log else fresh


def _clean_one(job: Tuple[str, str, str, dict]) -> Tuple[str, str, Optional[bytes]]:
    path, blob, repo, env = job
    kind, fresh = cleaned(path, git(Path(repo), "cat-file", "blob", blob, env=env))
    return path, kind, fresh


class Scratch:
    """A bare repository that keeps the two tips' trees, and a second object
    directory for one part's logs that is emptied when the part is pushed."""

    def __init__(self, home: Path, url: str, headers: Iterable[Tuple[str, str]] = ()):
        self.home = home
        self.repo = home / "work.git"
        self.part = home / "part-objects"
        #: What `tip` last read for each ref, so a caller can act on exactly
        #: the commits the last look was at.
        self.seen: Dict[str, Optional[str]] = {}
        git(home, "init", "-q", "--bare", str(self.repo))
        git(self.repo, "remote", "add", "origin", url)
        for key, value in headers:
            git(self.repo, "config", "--add", key, value)

    def part_env(self) -> dict:
        self.part.mkdir(exist_ok=True)
        return {"GIT_OBJECT_DIRECTORY": str(self.part),
                "GIT_ALTERNATE_OBJECT_DIRECTORIES": str(self.repo / "objects")}

    def drop_part(self) -> None:
        shutil.rmtree(self.part, ignore_errors=True)

    def tip(self, ref: str) -> Optional[str]:
        """The remote's `ref`, its commit and trees fetched; None if absent."""
        self.seen[ref] = None
        if not git(self.repo, "ls-remote", "origin", ref).split():
            return None
        local = f"refs/scratch/{ref.rsplit('/', 1)[-1]}"
        git(self.repo, "fetch", "-q", "--no-tags", "--depth=1", "--filter=blob:none",
            "origin", f"+{ref}:{local}")
        self.seen[ref] = git(self.repo, "rev-parse", local).decode().strip()
        return self.seen[ref]

    def tree(self, commit: Optional[str]) -> Tree:
        if not commit:
            return {}
        out: Tree = {}
        # No `-l`: a size is a question about a file this repository lacks.
        for line in git(self.repo, "ls-tree", "-r", "-z", commit).split(b"\0"):
            if not line:
                continue
            meta, path = line.split(b"\t", 1)
            _mode, kind, blob = meta.decode().split()
            if kind == "blob":
                out[path.decode()] = blob
        return out

    def sizes(self, blobs: List[str], env: dict) -> Dict[str, int]:
        """The stored size of files that are here (a part's, after its fetch)."""
        listed = git(self.repo, "cat-file", "--batch-check=%(objectname) %(objectsize)",
                     stdin=("\n".join(blobs) + "\n").encode(), env=env).decode().split("\n")
        return {name: int(size) for name, size in (row.split() for row in listed if row)}

    def fetch_blobs(self, blobs: List[str], env: dict) -> None:
        """One request for all of a part's files, as git itself asks for the
        objects a partial clone lacks."""
        if blobs:
            git(self.repo, "-c", "fetch.negotiationAlgorithm=noop", "fetch", "-q", "origin",
                "--no-tags", "--no-write-fetch-head", "--recurse-submodules=no",
                "--filter=blob:none", "--stdin",
                stdin=("\n".join(blobs) + "\n").encode(), env=env)


def picked(todo: List[Tuple[str, str]], files: int) -> List[Tuple[str, str]]:
    """The next files to ask for: every small file there is, in one request,
    and after them `files` logs at a time."""
    small = [row for row in todo if not row[0].endswith(LOG_SUFFIX)]
    return small or todo[:max(1, files)]


def fitting(part: List[Tuple[str, str]], sizes: Dict[str, int], chunk_bytes: int) -> List[Tuple[str, str]]:
    """As much of `part`, from its start, as stays within `chunk_bytes` (one
    push); at least its first file. The rest waits for the next part."""
    kept: List[Tuple[str, str]] = []
    held = 0
    for path, blob in part:
        held += sizes.get(blob, 0)
        if kept and held > chunk_bytes:
            break
        kept.append((path, blob))
    return kept


def pending(source: Tree, target: Tree) -> List[Tuple[str, str]]:
    """The ledger's files the copy has not settled: a log it does not hold
    (logs are written once), and any other file it holds differently (a
    rewritten one is looked at again: the results file changes every run)."""
    rows = []
    for path, blob in sorted(source.items()):
        held = target.get(path)
        if held is None or (held != blob and not path.endswith(LOG_SUFFIX)):
            rows.append((path, blob))
    return rows


def copy(scratch: Scratch, *, source: str = SOURCE, target: str = TARGET,
         chunk_bytes: int = CHUNK_MB * 1_000_000, files: int = FILES,
         seconds: float = SECONDS, max_parts: Optional[int] = None,
         jobs: Optional[int] = None, say=print) -> Dict[str, int]:
    """Carry what the copy lacks from the ledger, a part a commit. Returns
    the counts: same, rewritten, refused, parts, left."""
    began = time.monotonic()
    counts = {"same": 0, "rewritten": 0, "refused": 0, "parts": 0, "left": 0}
    refused: set = set()
    settled: set = set()  # looked at in this run: a rewritten small file differs for good
    identity = dict(commit_identity.FLEET_IDENTITY)
    while True:
        source_tip = scratch.tip(source)
        if not source_tip:
            raise RuntimeError(f"the remote has no {source}")
        target_tip = scratch.tip(target)
        todo = [row for row in pending(scratch.tree(source_tip), scratch.tree(target_tip))
                if row[0] not in refused and row[0] not in settled]
        if not todo:
            break
        if (max_parts is not None and counts["parts"] >= max_parts) or \
                time.monotonic() - began > seconds:
            counts["left"] = len(todo)
            break
        part = picked(todo, files)
        env = scratch.part_env()
        try:
            scratch.fetch_blobs([blob for _path, blob in part], env)
            sizes = scratch.sizes([blob for _path, blob in part], env)
            if part[0][0].endswith(LOG_SUFFIX):  # small files are one request and one commit
                part = fitting(part, sizes, chunk_bytes)
            work = [(path, blob, str(scratch.repo), env) for path, blob in part]
            workers = jobs or os.cpu_count() or 2
            if workers == 1:
                results = [_clean_one(job) for job in work]
            else:
                with multiprocessing.Pool(workers) as pool:
                    results = pool.map(_clean_one, work, chunksize=1)
            entries: List[Tuple[str, str]] = []
            tally = {"same": 0, "rewritten": 0, "refused": 0}
            blob_of = dict(part)
            for path, kind, fresh in results:
                tally[kind] += 1
                settled.add(path)
                if kind == "refused":
                    refused.add(path)
                elif kind == "same":
                    entries.append((path, blob_of[path]))
                else:
                    written = git(scratch.repo, "hash-object", "-w", "--stdin",
                                  stdin=fresh, env=env).decode().strip()
                    entries.append((path, written))
            if entries:
                commit = _commit(scratch, target_tip, entries,
                                 f"ledger copy: {len(entries)} files, {tally['rewritten']} rewritten",
                                 {**env, **identity})
                if commit != target_tip:
                    git(scratch.repo, "push", "-q", "origin", f"{commit}:{target}", env=env)
            for kind, n in tally.items():
                counts[kind] += n
            counts["parts"] += 1
            say(f"part {counts['parts']}: {len(part)} files "
                f"({sum(sizes.get(blob, 0) for _p, blob in part) / 1e6:.0f} MB), "
                f"{tally['same']} carried over, {tally['rewritten']} rewritten, "
                f"{tally['refused']} refused; {len(todo) - len(part)} left")
        finally:
            scratch.drop_part()
    counts["refused"] = len(refused)
    return counts


def _commit(scratch: Scratch, parent: Optional[str], entries: List[Tuple[str, str]],
            message: str, env: dict) -> str:
    """One commit on `parent` setting `entries`, built in an index of its own."""
    index = scratch.home / f".index-{os.getpid()}"
    index_env = {**env, "GIT_INDEX_FILE": str(index)}
    try:
        git(scratch.repo, "read-tree", parent or "--empty", env=index_env)
        listing = "".join(f"100644 blob {blob}\t{path}\0" for path, blob in entries)
        git(scratch.repo, "update-index", "-z", "--add", "--index-info",
            stdin=listing.encode(), env=index_env)
        tree = git(scratch.repo, "write-tree", "--missing-ok", env=index_env).decode().strip()
    finally:
        index.unlink(missing_ok=True)
    if parent and tree == git(scratch.repo, "rev-parse", f"{parent}^{{tree}}").decode().strip():
        return parent  # nothing changed: a file looked at again came out the same
    parents = ["-p", parent] if parent else []
    return git(scratch.repo, "commit-tree", tree, *parents, "-m", message, env=env).decode().strip()


def compare(scratch: Scratch, source_tip: Optional[str], target_tip: Optional[str]) -> Dict[str, int]:
    """How a copy stands against a ledger: paths held as the same blob,
    held rewritten, missing, and held but no longer on the ledger."""
    src, dst = scratch.tree(source_tip), scratch.tree(target_tip)
    return {
        "ledger": len(src),
        "same": sum(1 for path, blob in src.items() if dst.get(path) == blob),
        "rewritten": sum(1 for path, blob in src.items() if path in dst and dst[path] != blob),
        "missing": sum(1 for path in src if path not in dst),
        "extra": sum(1 for path in dst if path not in src),
    }


def swap(scratch: Scratch, *, source: str = SOURCE, target: str = TARGET,
         attempts: int = 5, say=print, **copy_options) -> str:
    """Make the copy the ledger. Returns the commit the ledger now is."""
    for _ in range(max(1, attempts)):
        counts = copy(scratch, source=source, target=target, say=say, **copy_options)
        if counts["refused"] or counts["left"]:
            raise RuntimeError(f"the copy is not whole: {counts}")
        # The two commits the copy's last look was at: the lease is on that
        # ledger, so one that moved since is copied again, not overwritten.
        source_tip, target_tip = scratch.seen[source], scratch.seen[target]
        if compare(scratch, source_tip, target_tip)["missing"]:
            raise RuntimeError("the copy lacks files the ledger has")
        moved = subprocess.run(
            ["git", "-C", str(scratch.repo), "push", "-q",
             f"--force-with-lease={source}:{source_tip}", "origin", f"{target_tip}:{source}"],
            capture_output=True)
        if moved.returncode == 0:
            git(scratch.repo, "push", "-q", "origin", f":{target}")
            say(f"{source} is now {target_tip} (was {source_tip}); {target} is deleted")
            return str(target_tip)
        say("the ledger moved while the copy was checked; copying what arrived")
    raise RuntimeError(f"{source} kept moving for {attempts} attempts; nothing was replaced")


def origin_of(checkout: Path) -> Tuple[str, List[Tuple[str, str]]]:
    """The checkout's `origin` and the request headers it sends there (a
    workflow's checkout keeps its token in one)."""
    url = git(checkout, "remote", "get-url", "origin").decode().strip()
    listed = git(checkout, "config", "--get-regexp", r"^http\..*\.extraheader$", check=False)
    headers = [tuple(line.split(" ", 1)) for line in listed.decode().splitlines() if " " in line]
    token = os.environ.get("GH_TOKEN") or os.environ.get("GITHUB_TOKEN")
    if token and not headers and url.startswith("https://github.com/"):
        # A checkout that keeps its token elsewhere: the same header, from the
        # token the job was given.
        basic = base64.b64encode(f"x-access-token:{token}".encode()).decode()
        headers = [("http.https://github.com/.extraheader", f"AUTHORIZATION: basic {basic}")]
    return url, headers  # type: ignore[return-value]


def main(argv: Optional[List[str]] = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("action", choices=("copy", "check", "swap"))
    parser.add_argument("--source", default=SOURCE)
    parser.add_argument("--target", default=TARGET)
    parser.add_argument("--chunk-mb", type=int, default=CHUNK_MB, help="megabytes of logs in a part")
    parser.add_argument("--files", type=int, default=FILES, help="logs asked for at a time")
    parser.add_argument("--seconds", type=float, default=SECONDS)
    parser.add_argument("--parts", type=int, default=None, help="stop after this many parts")
    parser.add_argument("--jobs", type=int, default=None)
    parser.add_argument("--remote-url", default=None, help="default: this checkout's origin")
    parser.add_argument("--yes", action="store_true", help="swap: replace the ledger's history")
    args = parser.parse_args(argv)
    if args.action == "swap" and not args.yes:
        print("swap replaces the history of the ledger branch; pass --yes to do it", file=sys.stderr)
        return 2
    url, headers = origin_of(Path(__file__).resolve().parent.parent)
    with tempfile.TemporaryDirectory(prefix="ledger-clean-") as home:
        scratch = Scratch(Path(home), args.remote_url or url, headers)
        options = dict(chunk_bytes=args.chunk_mb * 1_000_000, files=args.files,
                       seconds=args.seconds, max_parts=args.parts, jobs=args.jobs)
        if args.action == "copy":
            counts = copy(scratch, source=args.source, target=args.target, **options)
            print(f"copy: {counts['parts']} parts, {counts['same']} carried over, "
                  f"{counts['rewritten']} rewritten, {counts['refused']} refused, "
                  f"{counts['left']} left for the next run")
            return 1 if counts["refused"] else 0
        if args.action == "swap":
            swap(scratch, source=args.source, target=args.target, **options)
            return 0
        state = compare(scratch, scratch.tip(args.source), scratch.tip(args.target))
        print(f"check: the ledger holds {state['ledger']} files; the copy has {state['same']} "
              f"as they are, {state['rewritten']} rewritten, {state['missing']} missing, "
              f"{state['extra']} the ledger no longer has")
        return 1 if state["missing"] else 0


if __name__ == "__main__":
    sys.exit(main())
