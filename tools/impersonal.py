#!/usr/bin/env python3
"""Take what is personal out of evidence before it is committed.

    python3 tools/impersonal.py PATH...           rewrite the files in place
    python3 tools/impersonal.py --check PATH...   only say what would change

`tools/test_no_personal_information.py` refuses a name, somebody's home
directory, a personal mailbox and an owner-named GitHub address anywhere in
the tree, and a recorded run is full of them: every log quotes its working
directory, and `tar` stamps the user who ran it on every member. This is the
other half of that check: give it the evidence a study is about to commit (the
archives, and the manifests and documents that cite them; a directory means
every file under it) and it rewrites them the way the sweep of 2026-12-11
rewrote the 572 archives already here. Three things make that more than a
`sed`, and each was learned from an archive it would have broken:

* **No byte moves.** Captured game input is read back by byte offset
  (`snapshots.jsonl` over `bytes.bin`), so a name is overwritten by a stand-in
  of exactly its length: this fleet's home directory comes out as
  `/Users/machine-mbp-m5-max-128`, anybody else's as `/Users/machine000`.
* **A recorded SHA-256 follows what it names.** The digest of a rewritten
  file, of its unpacked stream and of each rewritten tar member is replaced
  wherever the given files cite it, and that is repeated until nothing cites
  an old one (a manifest that cites a member is itself a member).
* **A self-hashed record is signed again.** A decision record carries the
  SHA-256 of its own canonical JSON (`civ6_decision_trace.py`); one whose path
  changed is given the hash it would have had.

Inside an archive it reads members, nested archives and the member headers;
an archive it has to rewrite is packed again as the same format (`xz` with a
64 MiB window, which packs these logs to half of what `xz -6` makes them).

The names themselves are not written here: the check assembles them, and this
reads them from the check.
"""

from __future__ import annotations

import gzip
import hashlib
import io
import json
import lzma
import os
import re
import sys
import tarfile
from pathlib import Path
from typing import Callable, Dict, Iterable, List, Optional, Set, Tuple

sys.path.insert(0, str(Path(__file__).resolve().parent))
import test_no_personal_information as rules  # noqa: E402

GIVEN, FAMILY, FLEET = (name.encode("ascii") for name in (rules.GIVEN, rules.FAMILY, rules.FLEET))
OWNER = GIVEN + FAMILY
_NOBODY = rules._NOT_NOBODY.encode("ascii")
_MAILBOXES = "|".join(rules._MAILBOXES).encode("ascii")
HEX64 = re.compile(rb"(?<![0-9a-f])[0-9a-f]{64}(?![0-9a-f])")

#: Lower-case words of which one must be near anything a rule below matches.
NEEDLES: Tuple[bytes, ...] = (
    GIVEN, FAMILY, FLEET, b"/users/", b"\\users", b"github",
    *(b"@" + provider.encode("ascii") + b"." for provider in rules._MAILBOXES),
)
#: How much is read either side of a word. Every rule's match is far shorter.
REACH = 160


def cased(seen: bytes, word: bytes) -> bytes:
    """`word` in the capitals `seen` was written in."""
    if seen.isupper():
        return word.upper()
    if seen[:1].isupper():
        return word[:1].upper() + word[1:]
    return word


def home_stand_in(length: int) -> bytes:
    """A home directory's name that is nobody's, in `length` bytes."""
    if length == 6:
        return b"civvis"
    if length < 6:
        return b"x" * length
    return (b"machine" + b"0" * length)[:length]


_IDENT = b"-_/.@\\:=0123456789"


def _given(match: "re.Match[bytes]") -> bytes:
    name, tail = match.group(1), match.group(2) or b""
    if tail in (b"s", b"S"):
        return cased(name, b"machine")
    data = match.string
    before = data[match.start() - 1:match.start()] if match.start() else b""
    after = data[match.end():match.end() + 1]
    joined = (before and before in _IDENT) or (after and after in _IDENT)
    return (cased(name, b"civvis") if joined else cased(name, b"the op")) + tail


def _owner(match: "re.Match[bytes]") -> bytes:
    owner = match.group(2)
    if owner.lower() in (b"owner", b"someone") or re.fullmatch(rb"OWNER-*|o{1,4}", owner):
        return match.group(0)
    stand_in = (b"OWNER" + b"-" * len(owner))[:len(owner)] if len(owner) >= 5 else b"o" * len(owner)
    return match.group(1) + stand_in + match.group(3)


_PROVIDER = re.compile(rb"@((?:" + _MAILBOXES + rb")\.(?:com|me))(?![A-Za-z])", re.IGNORECASE)
_LOCAL_PART = frozenset(b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789._%+-")


def _mailboxes(piece: bytes) -> bytes:
    """Found from the provider backwards: a pattern that starts with the run of
    name characters before the `@` is quadratic on a megabyte of them."""
    out = None
    for match in _PROVIDER.finditer(piece):
        start = match.start()
        while start > 0 and match.start() - start < 64 and piece[start - 1] in _LOCAL_PART:
            start -= 1
        local, host = match.start() - start, len(match.group(1))
        place = b"x" * (host - 8) + b".invalid" if host >= 9 else b"x" * (host - 5) + b".test"
        out = bytearray(piece) if out is None else out
        out[start:match.end()] = (b"noreply" + b"x" * local)[:local] + b"@" + place
    return piece if out is None else bytes(out)


def _home(match: "re.Match[bytes]") -> bytes:
    return match.group(1) + home_stand_in(len(match.group(2)))


def _each(pattern: "re.Pattern[bytes]", stand_in: Callable[["re.Match[bytes]"], bytes]) -> Callable[[bytes], bytes]:
    return lambda piece: pattern.sub(stand_in, piece)


#: Applied in order; every one keeps the byte count of what it rewrites.
REWRITES: Tuple[Callable[[bytes], bytes], ...] = tuple(
    step if callable(step) else _each(*step) for step in (
    (re.compile(rb"(github\.com[/:]|githubusercontent\.com/|api\.github\.com/repos/)"
                rb"(?!\$|\{|<|%)([A-Za-z0-9-]+)(/CIVVIS(?![A-Za-z0-9_-]))", re.IGNORECASE), _owner),
    _mailboxes,
    (re.compile(GIVEN + rb" " + FAMILY, re.IGNORECASE), lambda m: cased(m.group(0), b"the CIVVIS owner")),
    (re.compile(OWNER, re.IGNORECASE), lambda m: cased(m.group(0), b"civvis-operator")),
    (re.compile(FLEET + rb"(?!-1(?![A-Za-z0-9-]))", re.IGNORECASE), lambda m: cased(m.group(0), b"machine")),
    (re.compile(FAMILY, re.IGNORECASE), lambda m: cased(m.group(0), b"anonymous")),
    (re.compile(rb"(?<![A-Za-z])(?<!san[ _])(" + GIVEN + rb")('s|s)?(?![A-Za-z])(?![ _]luther)", re.IGNORECASE),
     _given),
    (re.compile(rb"(/Users/)" + _NOBODY + rb"([A-Za-z0-9][A-Za-z0-9._-]*)"), _home),
    (re.compile(rb"([A-Z]:[\\/]+Users[\\/]+)" + _NOBODY + rb"([A-Za-z0-9][A-Za-z0-9._-]*)"), _home),
))


def rewritten(data: bytes) -> bytes:
    """`data` with nothing personal in it and not one byte longer or shorter;
    the same object when it held nothing."""
    lowered = data.lower()
    spots: List[int] = []
    for needle in NEEDLES:
        at = lowered.find(needle)
        while at != -1:
            spots.append(at)
            at = lowered.find(needle, at + 1)
    if not spots:
        return data
    spots.sort()
    windows: List[List[int]] = []
    for at in spots:
        low, high = max(0, at - REACH), min(len(data), at + REACH)
        if windows and low <= windows[-1][1]:
            windows[-1][1] = max(windows[-1][1], high)
        else:
            windows.append([low, high])
    pieces, last, changed = [], 0, False
    for low, high in windows:
        piece = data[low:high]
        new = piece
        for step in REWRITES:
            new = step(new)
        if new != piece:
            changed = True
        pieces += [data[last:low], new]
        last = high
    if not changed:
        return data
    pieces.append(data[last:])
    return b"".join(pieces)


# ---- archives ----------------------------------------------------------------

def kind_of(name: str) -> str:
    lowered = name.lower()
    if lowered.endswith((".tar.gz", ".tgz")):
        return "tar.gz"
    if lowered.endswith(".tar.xz"):
        return "tar.xz"
    if lowered.endswith(".tar"):
        return "tar"
    if lowered.endswith(".gz"):
        return "gz"
    if lowered.endswith(".xz"):
        return "xz"
    return "plain"


def unpack(name: str, data: bytes) -> bytes:
    kind = kind_of(name)
    if kind == "tar":
        return data
    if kind in ("gz", "tar.gz"):
        return gzip.decompress(data)
    with rules.unpacked("it.xz", io.BytesIO(data)) as stream:
        return stream.read()


def pack(name: str, raw: bytes) -> bytes:
    kind = kind_of(name)
    if kind == "tar":
        return raw
    if kind in ("gz", "tar.gz"):
        out = io.BytesIO()
        with gzip.GzipFile(filename="", fileobj=out, mode="wb", compresslevel=9, mtime=0) as packer:
            packer.write(raw)
        return out.getvalue()
    return lzma.compress(raw, format=lzma.FORMAT_XZ, check=lzma.CHECK_CRC64,
                         filters=[{"id": lzma.FILTER_LZMA2, "preset": 3, "dict_size": 64 << 20}])


def _text(value: str) -> str:
    return rewritten(value.encode("utf-8", "surrogateescape")).decode("utf-8", "surrogateescape")


def rebuilt_tar(raw: bytes, leaf: Callable[[bytes], bytes]) -> bytes:
    """The tar stream with `leaf` applied to every member and nobody's name on
    any header; the same object when nothing had to change."""
    changed, members = False, []
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as source:
        for member in source.getmembers():
            body = None
            if member.isfile():
                body = source.extractfile(member).read()
                new_body = transformed(member.name, body, leaf)
                changed = changed or new_body is not body
                body = new_body
            name, link = _text(member.name), _text(member.linkname or "")
            if member.uname or member.gname or name != member.name or link != (member.linkname or "") \
                    or any(True for _ in rules.findings(json.dumps(member.pax_headers).encode("utf-8", "replace"))):
                changed = True
            members.append((member, name, link, body))
    if not changed:
        return raw
    out = io.BytesIO()
    with tarfile.open(fileobj=out, mode="w:", format=tarfile.PAX_FORMAT) as target:
        for member, name, link, body in members:
            info = tarfile.TarInfo(name)
            info.mode, info.mtime, info.type, info.linkname = member.mode, int(member.mtime), member.type, link
            info.uid = info.gid = 0
            info.uname = info.gname = ""
            if body is not None:
                info.size = len(body)
                target.addfile(info, io.BytesIO(body))
            else:
                target.addfile(info)
    return out.getvalue()


def transformed(name: str, data: bytes, leaf: Callable[[bytes], bytes]) -> bytes:
    """`data` with `leaf` applied to every plain thing in it, however deep;
    the same object when nothing changed."""
    kind = kind_of(name)
    if kind == "plain":
        return leaf(data)
    raw = unpack(name, data)
    new = transformed_raw(name, raw, leaf)
    return data if new is raw else pack(name, new)


def transformed_raw(name: str, raw: bytes, leaf: Callable[[bytes], bytes]) -> bytes:
    """As `transformed`, for the unpacked form of the archive `name`."""
    if kind_of(name) in ("gz", "xz"):
        return transformed(name[:-3], raw, leaf)
    return rebuilt_tar(raw, leaf)


# ---- what a digest can be of ---------------------------------------------------

def sha(data: bytes) -> str:
    return hashlib.sha256(data).hexdigest()


def record_hashes(data: bytes, verified_only: bool) -> List[Tuple[str, str]]:
    """Self-hashed JSON lines as (which line and canonical form, the hash of
    the line without its own `sha256`). With `verified_only`, only the lines
    whose recorded hash is that hash: the ones that are self-hashed at all."""
    if b'"sha256"' not in data:
        return []
    found = []
    for number, line in enumerate(data.split(b"\n")):
        if not line.startswith(b"{") or b'"sha256"' not in line:
            continue
        try:
            record = json.loads(line)
        except ValueError:
            continue
        recorded = record.get("sha256") if isinstance(record, dict) else None
        if not (isinstance(recorded, str) and len(recorded) == 64):
            continue
        unsigned = {key: value for key, value in record.items() if key != "sha256"}
        for form, separators, ascii_only in (("c", (",", ":"), True), ("d", (", ", ": "), True),
                                             ("C", (",", ":"), False), ("D", (", ", ": "), False)):
            try:
                digest = sha(json.dumps(unsigned, sort_keys=True, separators=separators, allow_nan=False,
                                        ensure_ascii=ascii_only).encode("utf-8"))
            except ValueError:
                continue
            if not verified_only or digest == recorded:
                found.append((f"record {number}{form}", digest))
    return found


def layers(name: str, data: bytes, verified_only: bool) -> List[Tuple[str, str]]:
    """Everything in `data` a SHA-256 may have been recorded of."""
    found = [("file", sha(data))]
    if kind_of(name) == "plain":
        return found + record_hashes(data, verified_only)
    return found + raw_layers(name, unpack(name, data), verified_only)


def raw_layers(name: str, raw: bytes, verified_only: bool) -> List[Tuple[str, str]]:
    if kind_of(name) in ("gz", "xz"):
        return [("inner " + key, value) for key, value in layers(name[:-3], raw, verified_only)]
    found = [("stream", sha(raw))]
    with tarfile.open(fileobj=io.BytesIO(raw), mode="r:") as source:
        for index, member in enumerate(source.getmembers()):
            if member.isfile():
                body = source.extractfile(member).read()
                found += [(f"member {index} " + key, value) for key, value in layers(member.name, body, verified_only)]
    return found


def cites(mapping: Dict[bytes, bytes]) -> Callable[[bytes], bytes]:
    def leaf(data: bytes) -> bytes:
        new = HEX64.sub(lambda match: mapping.get(match.group(0), match.group(0)), data)
        return data if new == data else new
    return leaf


# ---- the sweep -----------------------------------------------------------------

def sweep(contents: Dict[str, bytes]) -> Tuple[Dict[str, bytes], Dict[str, str]]:
    """The given files (name -> bytes) rewritten, and the digests that moved
    (old -> new). A file that needed nothing is returned as the same object."""
    plain = {name for name in contents if kind_of(name) == "plain"}
    # An archive is worked on unpacked and packed once at the end: its packed
    # digest is the last thing to settle.
    work = {name: (data if name in plain else unpack(name, data)) for name, data in contents.items()}
    start = dict(work)

    def now(name: str) -> List[Tuple[str, str]]:
        return layers(name, work[name], False) if name in plain else raw_layers(name, work[name], False)

    first: Dict[Tuple[str, str], str] = {}
    for name, data in contents.items():
        head = layers(name, data, True) if name in plain else raw_layers(name, work[name], True)
        first.update({(name, key): value for key, value in head})
        if name not in plain:
            first[(name, "file")] = sha(data)
    seen: Dict[Tuple[str, str], Set[str]] = {key: {value} for key, value in first.items()}
    current = dict(first)

    for name in work:
        work[name] = rewritten(work[name]) if name in plain else transformed_raw(name, work[name], rewritten)

    packed: Dict[str, bytes] = {}

    def settle() -> None:
        for _ in range(24):
            for name in work:
                for key, value in now(name):
                    if (name, key) in current and current[(name, key)] != value:
                        seen[(name, key)].add(current[(name, key)])
                        current[(name, key)] = value
            targets: Dict[str, Set[str]] = {}
            for key, olds in seen.items():
                for old in olds:
                    targets.setdefault(old, set()).add(current[key])
            mapping = {old.encode("ascii"): next(iter(news)).encode("ascii")
                       for old, news in targets.items() if len(news) == 1 and next(iter(news)) != old}
            moved = False
            for name in work:
                new = cites(mapping)(work[name]) if name in plain else transformed_raw(name, work[name], cites(mapping))
                if new is not work[name]:
                    work[name], moved = new, True
                    packed.pop(name, None)
            if not moved:
                return
        raise RuntimeError("the recorded digests of these files do not settle: two of them cite each other")

    for _ in range(8):
        settle()
        repacked = False
        for name in work:
            if name in plain or name in packed:
                continue
            packed[name] = contents[name] if work[name] is start[name] else pack(name, work[name])
            if current[(name, "file")] != sha(packed[name]):
                seen[(name, "file")].add(current[(name, "file")])
                current[(name, "file")] = sha(packed[name])
                repacked = True
        if not repacked:
            break
    else:
        raise RuntimeError("the packed digests of these archives do not settle")

    out = {name: (work[name] if name in plain else packed[name]) for name in contents}
    out = {name: (contents[name] if data == contents[name] else data) for name, data in out.items()}
    return out, {first[key]: current[key] for key in first if first[key] != current[key]}


def files_under(paths: Iterable[str]) -> List[Path]:
    found: List[Path] = []
    for given in paths:
        path = Path(given)
        if path.is_dir():
            found += sorted(inner for inner in path.rglob("*") if inner.is_file() and not inner.is_symlink())
        elif path.is_file() and not path.is_symlink():
            found.append(path)
        else:
            raise SystemExit(f"{given}: not a file or a directory")
    return found


def main(argv: Optional[List[str]] = None) -> int:
    args = list(sys.argv[1:] if argv is None else argv)
    check = "--check" in args
    paths = [arg for arg in args if arg != "--check"]
    if not paths or any(arg.startswith("-") for arg in paths):
        print(__doc__.split("\n\n")[1], file=sys.stderr)
        return 2
    files = files_under(paths)
    before = {str(path): path.read_bytes() for path in files}
    after, moved = sweep(before)
    changed = [name for name in before if after[name] is not before[name]]
    for name in changed:
        if not check:
            scratch = Path(name + ".impersonal-tmp")
            scratch.write_bytes(after[name])
            os.replace(scratch, name)
        print(("would rewrite " if check else "rewrote ") + name)
    left = []
    for name in before:
        if kind_of(name) == "plain":
            left += [f"{name}: {label}" for _, label in rules.findings(after[name])]
        else:
            left += [f"{name}: {where}: {label}" for where, label in rules.archive_findings(name, io.BytesIO(after[name]))]
    print(f"{len(files)} file(s) read, {len(changed)} {'to rewrite' if check else 'rewritten'}, "
          f"{len(moved)} recorded digest(s) carried forward")
    if left:
        # Never the text: a pull request's log is public.
        print("still refused by tools/test_no_personal_information.py (rewrite these by hand):\n  "
              + "\n  ".join(left[:40]), file=sys.stderr)
        return 1
    return 1 if check and changed else 0


if __name__ == "__main__":
    sys.exit(main())
