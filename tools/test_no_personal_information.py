#!/usr/bin/env python3
"""Nothing personal is in the tree, and nothing personal can get back in.

This repository is public and so is every page built from it. Until
2026-12-11 it carried its operator's name, the account and machine names made
from that name, home directory paths, and so the user names of the computers
the work ran on: in prose, in recorded commands, in the owner part of 170
links, and in the owner field of every member of 376 evidence archives. The
operator's order that day was that none of it stays ("absolutely no personal
information in all of civvis"). The sweep that removed it is one commit; this
file is what keeps it removed, because the things that put it there are still
running: a recorded command quotes its working directory, `tar` stamps the
user who ran it, and a page links the address it was given.

What is refused, in any tracked file, in any tracked file's name, and inside
any tracked archive (members, nested archives and the archive's own member
headers):

* the operator's given name and family name, and the fleet's name built from
  the first (the names are assembled below rather than written, so that this
  file passes its own check);
* a home directory that is anyone's (`/Users/<name>`, `C:\\Users\\<name>`) —
  write `~`, `$HOME`, or the placeholder `/Users/civvis`;
* a personal mailbox;
* this repository's owner written into a GitHub address — link
  `https://civvis.ai/github/...`, which the site forwards to the repository
  wherever it lives (`sourceAnswer` in `beta/_worker.js`), and in a tool ask
  `_common.repository_slug()`.

What is allowed, because it is not about a person: Civilization VI's own
people (a Great Prophet and a liberator share the given name), and the fleet's
GitHub account, which is the author GitHub shows on every commit and is named
only where a commit identity has to be exact.

A failure names the file, the line and the kind of thing found, never the
text itself: this job's log is public too.

The archives are 550 MB that unpack to several gigabytes, and reading them all
on every pull request would cost this job minutes it does not have. So an
archive already read to its end with nothing found is listed, by the Git blob
ID of its bytes, in `no_personal_information_read.txt`, and is not read again:
the same bytes hold the same things. A new or changed archive is not in the
list and is read where it stands. The list is written by

    python3 tools/test_no_personal_information.py --record        (or --record-new)

which reads every tracked archive (or only the ones not listed yet, which is
all a pull request that adds an archive needs: a listed archive saves every
later run the reading), and it is ignored (so everything is read
again) as soon as the rules below differ from the ones it was written under.

On a pull request the check answers for the files that pull request changes,
and on `main` and on a desk it answers for the whole tree. Two pull requests
cannot see each other: one that was green before this check existed, or green
on an older `main`, can still land a home directory, and a check of the whole
tree would then fail every other pull request in the repository over a file
none of them touched (an exact-equality check did exactly that three times on
2026-11-05, see `eval_manifest.RUNNING_COUNT_SLACK`). So the workflow lists
what the pull request changes in the file `CIVVIS_CHANGED_FILES` names, and
only those are held against it; the run on `main` reads everything and goes
red, which blocks nobody and says which file to clean.
"""

from __future__ import annotations

import gzip
import hashlib
import io
import lzma
import os
import re
import subprocess
import sys
import tarfile
import unittest
from pathlib import Path
from typing import Iterable, Iterator, List, Optional, Set, Tuple

ROOT = Path(__file__).resolve().parent.parent
READ_LIST = Path(__file__).resolve().parent / "no_personal_information_read.txt"

# Assembled, never written: adjacent literals join when the file is compiled.
GIVEN = "mar" "tin"
FAMILY = "halvor" "son"
FLEET = "mart" "bot"

#: Home directories that are nobody's: the placeholder, the system's shared
#: ones, and the one-letter and "somebody" stand-ins the tests use.
NOBODY = (
    "civvis", "Shared", "Public", "runner", "runneradmin",
    "x", "p", "a", "me", "you", "someone",
)

#: ...and the stand-in the evidence archives use. Captured game input is read
#: back by byte offset, so the sweep of 2026-12-11 could not shorten a path
#: inside an archive: there a home directory is named after the hardware
#: (`/Users/machine-mbp-m5-max-128`), in exactly as many bytes as before.
#: `tools/impersonal.py` writes the same kind of stand-in over anybody's home
#: directory in new evidence: the word machine padded with zeros, or a run of
#: the letter x where the name was shorter than the word.
_NOT_NOBODY = "(?!(?:" + "|".join(NOBODY) + r"|machine[a-z0-9-]*|x+)(?![A-Za-z0-9._-]))"

_MAILBOXES = ("gmail", "googlemail", "icloud", "yahoo", "outlook", "hotmail", "live", "proton", "protonmail")

#: What is refused: a label for the failure, the pattern, and the lower-case
#: words of which one must be present for the pattern to match at all. The
#: words are what make the check cheap: looking for a word is a memory scan,
#: and nearly every file holds none of them, so its patterns never run.
RULES: Tuple[Tuple[str, "re.Pattern[bytes]", Tuple[bytes, ...]], ...] = tuple(
    (label, re.compile(pattern.encode("ascii"), re.IGNORECASE), tuple(word.encode("ascii") for word in words))
    for label, pattern, words in (
        ("the operator's family name", FAMILY, (FAMILY,)),
        # The fleet's GitHub account, `<fleet>-1`, is the one allowed form.
        ("the fleet's name, which is built from the operator's",
         FLEET + r"(?!-1(?![A-Za-z0-9-]))", (FLEET,)),
        # Civilization VI's Great Prophet and its Argentine liberator are not
        # the operator.
        ("the operator's given name",
         r"(?<![A-Za-z])(?<!san[ _])" + GIVEN + r"(?:'?s)?(?![A-Za-z])(?![ _]luther)", (GIVEN,)),
        ("somebody's home directory (write ~, $HOME or /Users/civvis)",
         r"/Users/" + _NOT_NOBODY + r"[A-Za-z0-9][A-Za-z0-9._-]*", ("/users/",)),
        ("somebody's home directory (write %USERPROFILE%)",
         r"[A-Z]:[\\/]+Users[\\/]+" + _NOT_NOBODY + r"[A-Za-z0-9][A-Za-z0-9._-]*",
         ("/users", "\\users")),
        ("a personal mailbox",
         # Anchored on the provider, not on the name before it: a pattern that
         # starts with a run of name characters is quadratic on a megabyte of them.
         r"@(?:" + "|".join(_MAILBOXES) + r")\.(?:com|me)(?![A-Za-z])",
         tuple("@" + provider + "." for provider in _MAILBOXES)),
        ("this repository's owner in a GitHub address (link https://civvis.ai/github/...)",
         r"(?:github\.com[/:]|githubusercontent\.com/|api\.github\.com/repos/)"
         r"(?!\$|\{|<|%|OWNER-*/|someone/|owner/|o{1,4}/)[A-Za-z0-9-]+/CIVVIS(?![A-Za-z0-9_-])",
         ("/civvis",)),
    )
)

#: The home-directory rules are case-sensitive in their allowed names only by
#: accident of IGNORECASE; `/users/` in a URL path is not a home directory.
_CASED = re.compile(rb"/Users/|[A-Z]:[\\/]+Users[\\/]+")

CHUNK = 8 << 20
OVERLAP = 512


def findings(data: bytes) -> Iterator[Tuple[int, str]]:
    """Every refused thing in `data` as (byte offset, what kind of thing)."""
    lowered = data.lower()
    for label, pattern, words in RULES:
        if not any(word in lowered for word in words):
            continue
        for match in pattern.finditer(data):
            if "home directory" in label and not _CASED.match(match.group(0)):
                continue
            yield match.start(), label


def stream_findings(stream: io.BufferedIOBase) -> Iterator[Tuple[int, str]]:
    """`findings` over a stream too large to hold, a chunk at a time."""
    carried = b""
    base = 0
    seen = set()
    while True:
        chunk = stream.read(CHUNK)
        if not chunk:
            break
        window = carried + chunk
        for offset, label in findings(window):
            key = (base - len(carried) + offset, label)
            if key not in seen:
                seen.add(key)
                yield key
        carried = window[-OVERLAP:]
        base += len(chunk)
        seen = {key for key in seen if key[0] >= base - OVERLAP}


def archive_kind(name: str) -> Optional[str]:
    lowered = name.lower()
    if lowered.endswith((".tar.gz", ".tgz", ".tar.xz", ".tar")):
        return "tar"
    if lowered.endswith(".gz"):
        return "gz"
    if lowered.endswith(".xz"):
        return "xz"
    return None


class Unxz(io.RawIOBase):
    """An `.xz` file as a stream of what it holds.

    Not `lzma.LZMAFile`: `bsdtar` pads what it writes with zero bytes to a
    whole block, and `LZMAFile` takes the padding for a damaged second stream.
    """

    def __init__(self, raw: io.BufferedIOBase) -> None:
        super().__init__()
        self._raw = raw
        self._unpacker = lzma.LZMADecompressor()
        self._ready = b""

    def readable(self) -> bool:
        return True

    def readinto(self, buffer) -> int:
        while not self._ready:
            if self._unpacker.eof:
                # Padding, then either the end or one more stream.
                rest = self._unpacker.unused_data.lstrip(b"\0")
                while not rest:
                    more = self._raw.read(1 << 16)
                    if not more:
                        return 0
                    rest = more.lstrip(b"\0")
                self._unpacker = lzma.LZMADecompressor()
                self._ready = self._unpacker.decompress(rest, CHUNK)
            elif self._unpacker.needs_input:
                packed = self._raw.read(1 << 16)
                if not packed:
                    raise EOFError("the xz stream stops before its end mark")
                self._ready = self._unpacker.decompress(packed, CHUNK)
            else:
                self._ready = self._unpacker.decompress(b"", CHUNK)
        count = min(len(buffer), len(self._ready))
        buffer[:count] = self._ready[:count]
        self._ready = self._ready[count:]
        return count


def unpacked(name: str, raw: io.BufferedIOBase) -> io.BufferedIOBase:
    """`raw` without the compression its name says it has."""
    lowered = name.lower()
    if lowered.endswith((".gz", ".tgz")):
        return gzip.GzipFile(fileobj=raw)
    if lowered.endswith(".xz"):
        return io.BufferedReader(Unxz(raw), CHUNK)
    return raw


def archive_findings(name: str, raw: io.BufferedIOBase) -> Iterator[Tuple[str, str]]:
    """What an archive holds that is refused, as (where inside it, what)."""
    kind = archive_kind(name)
    if kind in ("gz", "xz"):
        yield from _inner(name[:-3], unpacked(name, raw))
    elif kind == "tar":
        with tarfile.open(fileobj=unpacked(name, raw), mode="r|") as archive:
            for member in archive:
                header = " ".join(
                    [member.name, member.linkname or "", member.uname or "", member.gname or ""]
                    + [f"{key}={value}" for key, value in sorted(member.pax_headers.items())]
                ).encode("utf-8", "replace")
                for _, label in findings(header):
                    yield f"header of member {member.name!r}", label
                if not member.isfile():
                    continue
                body = archive.extractfile(member)
                if body is None:
                    continue
                for where, label in _inner(member.name, body):
                    yield f"member {member.name!r}{where}", label


def _inner(name: str, stream: io.BufferedIOBase) -> Iterator[Tuple[str, str]]:
    if archive_kind(name):
        for where, label in archive_findings(name, io.BytesIO(stream.read())):
            yield f" > {where}", label
        return
    for offset, label in stream_findings(stream):
        yield f" at byte {offset}", label


def tracked_files() -> List[str]:
    listed = subprocess.run(
        ("git", "-C", str(ROOT), "ls-files", "-z"), check=True, capture_output=True
    ).stdout.decode("utf-8")
    return [name for name in listed.split("\0") if name]


def changed_files(listing: Optional[str] = None) -> Optional[Set[str]]:
    """The files a pull request changes, when its workflow listed them
    (NUL-separated, in the file `CIVVIS_CHANGED_FILES` names); None anywhere
    else, which means the whole tree is answered for."""
    listing = os.environ.get("CIVVIS_CHANGED_FILES", "") if listing is None else listing
    if not listing:
        return None
    try:
        raw = Path(listing).read_bytes()
    except OSError:
        return None
    return {name for name in raw.decode("utf-8", "surrogateescape").split("\0") if name}


def answered_for() -> List[str]:
    """The tracked files this run holds to the rules."""
    only = changed_files()
    return [name for name in tracked_files() if only is None or name in only]


def tracked_archives() -> List[str]:
    return [
        name for name in answered_for()
        if archive_kind(name) and (ROOT / name).is_file() and not (ROOT / name).is_symlink()
    ]


def archive_problems(name: str) -> List[str]:
    """Everything refused inside one tracked archive, or why it cannot be read."""
    problems = []
    try:
        with (ROOT / name).open("rb") as raw:
            for where, label in archive_findings(name, raw):
                problems.append(f"{name}: {where}: {label}")
    except (OSError, EOFError, lzma.LZMAError, tarfile.TarError) as error:
        problems.append(f"{name}: could not be read as the archive its name says ({error})")
    return problems


def blob_id(path: Path) -> str:
    """The ID Git gives these bytes: the same bytes anywhere have the same one."""
    digest = hashlib.sha1(b"blob %d\0" % path.stat().st_size)
    with path.open("rb") as raw:
        for block in iter(lambda: raw.read(1 << 20), b""):
            digest.update(block)
    return digest.hexdigest()


def rules_id() -> str:
    """What the read list was written under: any change to a rule changes it."""
    said = "\n".join(f"{label}\t{pattern.pattern.decode('ascii')}" for label, pattern, _ in RULES)
    return hashlib.sha256(said.encode("utf-8")).hexdigest()


def already_read(path: Path = READ_LIST) -> Set[str]:
    """Blob IDs of archives read to the end under these rules with nothing found."""
    try:
        lines = path.read_text(encoding="ascii").split()
    except OSError:
        return set()
    if lines[:2] != ["rules", rules_id()]:
        return set()
    return set(lines[2:])


def record(jobs: int, everything: bool = True) -> int:
    """Read the tracked archives (all of them, or only the ones not listed yet)
    and write the list of the ones found clean. An archive no longer tracked
    drops out of the list either way."""
    from concurrent.futures import ProcessPoolExecutor

    os.environ.pop("CIVVIS_CHANGED_FILES", None)
    kept = set() if everything else already_read()
    blobs = {name: blob_id(ROOT / name) for name in tracked_archives()}
    names = [name for name, blob in blobs.items() if blob not in kept]
    with ProcessPoolExecutor(max_workers=max(1, jobs)) as pool:
        results = list(pool.map(archive_problems, names, chunksize=4))
    problems = [problem for found in results for problem in found]
    clean = sorted(({blob for blob in blobs.values() if blob in kept})
                   | {blobs[name] for name, found in zip(names, results) if not found})
    READ_LIST.write_text("rules " + rules_id() + "\n" + "".join(blob + "\n" for blob in clean), encoding="ascii")
    print(f"read {len(names)} of {len(blobs)} archives: {len(clean)} distinct clean ones listed in {READ_LIST.name}")
    if problems:
        print(describe(problems), file=sys.stderr)
    return 1 if problems else 0


def describe(problems: Iterable[str], limit: int = 40) -> str:
    rows = list(problems)
    shown = rows[:limit]
    if len(rows) > limit:
        shown.append(f"... and {len(rows) - limit} more")
    return (
        f"{len(rows)} place(s) carry something personal. The tree is public: "
        "`python3 tools/impersonal.py <the files>` rewrites evidence in place "
        "(archives too, digests carried forward); this file's header says what "
        "to write instead by hand.\n  " + "\n  ".join(shown)
    )


class TheMatcher(unittest.TestCase):
    def kinds(self, text: str) -> List[str]:
        return [label for _, label in findings(text.encode("utf-8"))]

    def test_names_are_refused_however_they_are_cased_or_joined(self):
        for text in (
            GIVEN.capitalize() + " asked for it",
            "checked with " + GIVEN,
            GIVEN.capitalize() + "'s requirement",
            GIVEN + "s-m4-air",
            GIVEN.capitalize() + FAMILY.capitalize() + "/thing",
            "12+" + GIVEN + FAMILY + "@users.noreply.github.com",
            FLEET + "-mbp-m5-max-128",
            "com." + FLEET + ".civvis-keepplaying",
            FLEET.upper(),
            FLEET + "-12",
        ):
            self.assertTrue(self.kinds(text), text.replace(GIVEN, "<given>"))

    def test_the_game_and_the_fleet_account_are_not_the_operator(self):
        for text in (
            GIVEN.capitalize() + " Luther",
            '"' + GIVEN + '_luther": {"kind": "prophet"}',
            "Jose de San " + GIVEN.capitalize(),
            "LEADER_JOSE_DE_SAN_" + GIVEN.upper(),
            GIVEN.capitalize() + "ique",
            "285244636+" + FLEET + "-1@users.noreply.github.com",
            "credited to " + FLEET + "-1.",
        ):
            self.assertEqual(self.kinds(text), [], text)

    def test_a_home_directory_is_refused_unless_it_is_nobodys(self):
        for text in ("/Users" "/ada/CIVVIS", "/Users" "/mbp-m5/x", "C:\\Users" "\\ada\\x", "C:\\\\Users" "\\\\ada",
                     "/Users" "/mach/x", "/Users" "/xavier/x"):
            self.assertTrue(self.kinds(text), text)
        for text in ("/Users/civvis/CIVVIS", "/Users/Shared/CIVVIS", "/Users/x/Movies", "$HOME/CIVVIS",
                     "/Users/machine-mbp-m5-max-128/civvis-civ6-runs", "/Users/machine/x",
                     "/Users/machine000/x", "/Users/xxx/x",
                     "~/CIVVIS", "/Users/$USER", "/Users/<somebody>", "C:/Users/Public/CIVVIS",
                     "https://example.com/users/ada"):
            self.assertEqual(self.kinds(text), [], text)

    def test_a_personal_mailbox_and_an_owner_named_address_are_refused(self):
        self.assertTrue(self.kinds("ada.lovelace@" + "gmail.com"))
        self.assertTrue(self.kinds("https://github.com/" "ada/CIVVIS/pull/7"))
        self.assertTrue(self.kinds("git@github.com:" "ada/CIVVIS.git"))
        self.assertTrue(self.kinds("https://api.github.com/repos/" "ada/CIVVIS/issues"))
        for text in ("noreply@anthropic.com", "probe@civvis.invalid", "noreplyxx@x.invalid",
                     "https://github.com/OWNER----------/CIVVIS/pull/7", "git@github.com:ooo/CIVVIS.git",
                     "https://civvis.ai/github/pull/7", "https://github.com/someone/CIVVIS",
                     "https://github.com/${REPOSITORY}/issues", "gh pr list --repo OWNER/CIVVIS"):
            self.assertEqual(self.kinds(text), [], text)

    def test_a_long_stream_is_read_across_its_chunk_boundaries(self):
        padding = b"." * (CHUNK - 3)
        stream = io.BytesIO(padding + (FLEET + "-mbp").encode() + b"." * 64)
        self.assertEqual(len(list(stream_findings(stream))), 1)


class TheTree(unittest.TestCase):
    def test_no_tracked_name_is_personal(self):
        problems = [
            f"{name}: its name carries {label}"
            for name in answered_for()
            for _, label in findings(name.encode("utf-8"))
        ]
        self.assertFalse(problems, describe(problems))

    def test_no_tracked_file_carries_anything_personal(self):
        problems = []
        for name in answered_for():
            path = ROOT / name
            if path.is_symlink() or not path.is_file() or archive_kind(name):
                continue
            data = path.read_bytes()
            for offset, label in findings(data):
                line = data.count(b"\n", 0, offset) + 1
                problems.append(f"{name}:{line}: {label}")
        self.assertFalse(problems, describe(problems))

    def test_no_tracked_archive_carries_anything_personal(self):
        read = already_read()
        problems = [
            problem
            for name in tracked_archives()
            if blob_id(ROOT / name) not in read
            for problem in archive_problems(name)
        ]
        self.assertFalse(problems, describe(problems))


class TheArchives(unittest.TestCase):
    def packed(self, members, uname: str = "") -> bytes:
        out = io.BytesIO()
        with tarfile.open(fileobj=out, mode="w") as archive:
            for name, body in members:
                info = tarfile.TarInfo(name)
                info.size, info.uname = len(body), uname
                archive.addfile(info, io.BytesIO(body))
        return out.getvalue()

    def found(self, name: str, data: bytes) -> List[str]:
        return [f"{where}: {label}" for where, label in archive_findings(name, io.BytesIO(data))]

    def test_a_member_a_nested_archive_and_a_member_header_are_all_read(self):
        home = ("/Users" "/ada/run").encode()
        inner = lzma.compress(self.packed([("deep.txt", b"cwd " + home)]))
        self.assertEqual(len(self.found("a.tar.gz", gzip.compress(self.packed([("log.txt", home)])))), 1)
        self.assertEqual(len(self.found("a.tar.xz", lzma.compress(self.packed([("inner.tar.xz", inner)])))), 1)
        self.assertEqual(len(self.found("a.tar", self.packed([("log.txt", b"fine")], uname=FLEET))), 1)
        self.assertEqual(len(self.found("a.jsonl.gz", gzip.compress(home))), 1)
        self.assertEqual(self.found("a.tar.xz", lzma.compress(self.packed([("log.txt", b"/Users/civvis/run")]))), [])

    def test_the_zero_padding_bsdtar_writes_after_an_xz_stream_is_not_damage(self):
        packed = lzma.compress(self.packed([("log.txt", ("/Users" "/ada").encode())]))
        self.assertEqual(len(self.found("a.tar.xz", packed + b"\0" * 4096)), 1)
        two = lzma.compress(b"clean\n") + b"\0" * 512 + lzma.compress(("/Users" "/ada").encode())
        self.assertEqual(len(self.found("a.log.xz", two)), 1)
        with self.assertRaises(EOFError):
            self.found("a.log.xz", lzma.compress(b"x" * 100000)[:-40])

    def test_a_pull_request_answers_for_the_files_it_changes(self):
        import tempfile
        with tempfile.TemporaryDirectory() as scratch:
            listing = Path(scratch) / "changed"
            listing.write_bytes(b"docs/a.md\0tools/b.py\0")
            self.assertEqual(changed_files(str(listing)), {"docs/a.md", "tools/b.py"})
            listing.write_bytes(b"")
            self.assertEqual(changed_files(str(listing)), set())
            # No listing, or one that cannot be read: the whole tree.
            self.assertIsNone(changed_files(str(Path(scratch) / "absent")))
        self.assertIsNone(changed_files(""))

    def test_the_read_list_is_trusted_only_under_the_rules_it_was_written_for(self):
        import tempfile
        with tempfile.TemporaryDirectory() as scratch:
            listed = Path(scratch) / "read.txt"
            listed.write_text("rules " + rules_id() + "\n" + "a" * 40 + "\n", encoding="ascii")
            self.assertEqual(already_read(listed), {"a" * 40})
            listed.write_text("rules " + "0" * 64 + "\n" + "a" * 40 + "\n", encoding="ascii")
            self.assertEqual(already_read(listed), set())
            self.assertEqual(already_read(Path(scratch) / "absent.txt"), set())
            body = Path(scratch) / "body"
            body.write_bytes(b"hello\n")
            # `git hash-object` of the same six bytes.
            self.assertEqual(blob_id(body), "ce013625030ba8dba906f756967f9e9ca394464a")


if __name__ == "__main__":
    if "--record" in sys.argv[1:] or "--record-new" in sys.argv[1:]:
        asked = [value for value in sys.argv[1:] if value.isdigit()]
        sys.exit(record(int(asked[0]) if asked else 2, "--record" in sys.argv[1:]))
    unittest.main()
