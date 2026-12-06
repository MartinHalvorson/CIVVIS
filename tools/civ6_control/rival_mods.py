#!/usr/bin/env python3
"""AI mods the rival civilizations can play with (`civ6_play --rival-mods`).

Operator 2026-12-06 (/goal, verbatim): "we should test our top strategies
against the existing mods too. real strategy or whatever else is best."

Every live game so far was CIVVIS against Firaxis' own AI. The community's AI
mods change how those rivals think (their AI lists, strategies and operations),
not the rules: a game with one on is the same Gathering Storm game against a
different opponent. Real Strategy (AI) by Infixo is the most used of them and
its last release, v2.3.1 (2023-08-05), is the one the Steam Workshop serves
(item 1617282434). What it changes, read from its files: `AiFavoredItems`,
`AiLists`, `AiListTypes`, `PseudoYields`, strategies and AI operations, a few
internal-only AI traits on leaders, one `Units.PseudoYieldType` (an AI
valuation), its own `GlobalParameters`, and a gameplay script that sets AI
strategy priorities each turn. Nothing a seat plays by.

How a run gets one, measured on this build (`install.py` docstring): the
install's DLC tree is scanned at launch and a mod there with `EnabledByDefault`
is in every game that launch hosts, exactly how CIVVIS Control itself is
switched on. So a run that names a rival mod gets a copy of it beside CIVVIS
Control with that flag set, and a run that names none gets every copy taken
away again; the installer drops `Mods.sqlite` after either, so the next launch
scans what is there now. The game says which were active (`seat` event,
`rival_mods`), and `civ6_play` refuses a game whose answer differs from the
request.

The mods themselves are not in this repository: they are their authors' work
and carry no licence that lets us redistribute them. `fetch` downloads the
pinned release from the author's own GitHub repository into
`~/civvis-civ6-rival-mods/<name>` (or `$CIVVIS_RIVAL_MODS_DIR/<name>`) and
checks it against the digest recorded here, so every host plays the same
files.

    python3 tools/civ6_control/rival_mods.py fetch real-strategy
    python3 tools/civ6_control/rival_mods.py status
"""

from __future__ import annotations

import argparse
import hashlib
import io
import os
import re
import shutil
import sys
import tarfile
import tempfile
import urllib.request
from dataclasses import dataclass
from pathlib import Path

#: The environment variable naming where fetched mods are kept.
HOME_ENV = "CIVVIS_RIVAL_MODS_DIR"
#: The folder name prefix of an installed copy, beside CIVVIS Control. Only
#: folders with this prefix are ever written or removed.
INSTALLED_PREFIX = "CivvisRival_"


@dataclass(frozen=True)
class RivalMod:
    name: str
    title: str
    mod_id: str
    modinfo: str
    repository: str
    release: str
    commit: str
    #: sha256 over the sorted `relative path NUL file sha256` lines of the
    #: release's files (`content_digest`): stable whatever the archive's
    #: compression, and it changes if any file does.
    digest: str

    @property
    def archive_url(self) -> str:
        return f"https://codeload.github.com/{self.repository}/tar.gz/{self.commit}"


REAL_STRATEGY = RivalMod(
    name="real-strategy",
    title="Real Strategy (AI)",
    mod_id="99D9DDFE-85FB-2D92-1893-92A015B5899A",
    modinfo="RealStrategy.modinfo",
    repository="Infixo/Civ6-Real-Strategy",
    release="v2.3.1",
    commit="b5cb3e6587e32fae035620de92c403d591dbb561",
    digest="0a5d09a0e174087d04651a4e74897e8259a5067be8da8b444dd930501013e11a",
)

REGISTRY: dict[str, RivalMod] = {mod.name: mod for mod in (REAL_STRATEGY,)}


def parse_names(raw: "str | list[str] | tuple[str, ...] | None") -> list[str]:
    """Names from `a,b` (or a list), checked against REGISTRY, de-duplicated, sorted.

    Raises ValueError naming the unknown ones: a typo must not quietly play a
    game against the stock AI and file it under the mod.
    """
    if raw is None:
        return []
    parts = raw.split(",") if isinstance(raw, str) else list(raw)
    names = sorted({str(part).strip() for part in parts if str(part).strip()})
    unknown = [name for name in names if name not in REGISTRY]
    if unknown:
        raise ValueError(f"unknown rival AI mod {', '.join(unknown)}; "
                         f"known: {', '.join(sorted(REGISTRY))}")
    return names


def home() -> Path:
    named = os.environ.get(HOME_ENV)
    return Path(named).expanduser() if named else Path.home() / "civvis-civ6-rival-mods"


def source_dir(name: str) -> Path:
    return home() / name


def content_digest(root: Path) -> str:
    """sha256 over `relative path NUL sha256(file)` lines, sorted by path."""
    digest = hashlib.sha256()
    paths = sorted(path.relative_to(root).as_posix()
                   for path in root.rglob("*") if path.is_file())
    for rel in paths:
        file_hash = hashlib.sha256((root / rel).read_bytes()).hexdigest()
        digest.update(rel.encode() + b"\0" + file_hash.encode() + b"\n")
    return digest.hexdigest()


def problem(name: str) -> str | None:
    """Why `name` cannot be installed from this host, or None when it can."""
    mod = REGISTRY[name]
    root = source_dir(name)
    if not (root / mod.modinfo).is_file():
        return (f"{mod.title} is not fetched on this host ({root}); run "
                f"`python3 tools/civ6_control/rival_mods.py fetch {name}`")
    have = content_digest(root)
    if have != mod.digest:
        return (f"{root} does not hold {mod.title} {mod.release} (content digest {have}, "
                f"expected {mod.digest}); fetch it again")
    return None


def fetch(name: str, *, opener=urllib.request.urlopen) -> Path:
    """Download the pinned release into `source_dir(name)` and verify it."""
    mod = REGISTRY[name]
    target = source_dir(name)
    with opener(mod.archive_url, timeout=120) as response:
        data = response.read()
    staging = Path(tempfile.mkdtemp(prefix=f"civvis-rival-{name}-"))
    try:
        unpacked = staging / "unpacked"
        unpacked.mkdir()
        with tarfile.open(fileobj=io.BytesIO(data), mode="r:gz") as archive:
            for member in archive.getmembers():
                # GitHub archives hold one top folder; anything else (a link,
                # a path leaving the folder) is not a release this fetch reads.
                parts = Path(member.name).parts[1:]
                if not parts or not (member.isfile() or member.isdir()):
                    continue
                if any(part in ("..", "") or part.startswith("/") for part in parts):
                    raise ValueError(f"unsafe path in the archive: {member.name}")
                dest = unpacked.joinpath(*parts)
                if member.isdir():
                    dest.mkdir(parents=True, exist_ok=True)
                    continue
                dest.parent.mkdir(parents=True, exist_ok=True)
                source = archive.extractfile(member)
                dest.write_bytes(source.read() if source else b"")
        have = content_digest(unpacked)
        if have != mod.digest:
            raise ValueError(f"{mod.archive_url} unpacked to digest {have}, expected {mod.digest}")
        if target.exists():
            shutil.rmtree(target)
        target.parent.mkdir(parents=True, exist_ok=True)
        shutil.move(str(unpacked), str(target))
    finally:
        shutil.rmtree(staging, ignore_errors=True)
    return target


def installed_folder(name: str) -> str:
    return INSTALLED_PREFIX + re.sub(r"[^A-Za-z0-9]", "", name.title())


_PROPERTIES = re.compile(r"<Properties>", re.I)
_ENABLED = re.compile(r"\s*<EnabledByDefault>[^<]*</EnabledByDefault>", re.I)


def enabled_by_default(modinfo: str) -> str:
    """The modinfo with `<EnabledByDefault>1</EnabledByDefault>` as its first property.

    Only the mod's own (first) `<Properties>` block is touched: action blocks
    carry `<Properties>` of their own (`LoadOrder`, `Context`).
    """
    text = _ENABLED.sub("", modinfo, count=1)
    match = _PROPERTIES.search(text)
    if match is None:
        raise ValueError("the modinfo has no <Properties> block")
    return (text[:match.end()] + "\n\t\t<EnabledByDefault>1</EnabledByDefault>"
            + text[match.end():])


def sync(parent: Path, names: list[str]) -> bool:
    """Make `parent` hold exactly the named rival mods; True when anything changed.

    Each named mod is copied from its fetched source into
    `parent/CivvisRival_<Name>` with `EnabledByDefault` set; every other
    `CivvisRival_*` folder there is removed. Nothing else in `parent` is read
    or written.
    """
    names = parse_names(names)
    for name in names:
        why = problem(name)
        if why:
            raise SystemExit(why)
    changed = False
    wanted = {installed_folder(name): name for name in names}
    if parent.is_dir():
        for folder in sorted(parent.iterdir()):
            if folder.name.startswith(INSTALLED_PREFIX) and folder.name not in wanted:
                shutil.rmtree(folder)
                changed = True
    for folder, name in wanted.items():
        mod = REGISTRY[name]
        target = parent / folder
        staging = Path(tempfile.mkdtemp(prefix="civvis-rival-copy-"))
        try:
            copy = staging / folder
            shutil.copytree(source_dir(name), copy)
            modinfo = copy / mod.modinfo
            modinfo.write_text(enabled_by_default(modinfo.read_text(encoding="utf-8-sig")),
                               encoding="utf-8")
            if target.is_dir() and content_digest(target) == content_digest(copy):
                continue
            if target.exists():
                shutil.rmtree(target)
            shutil.copytree(copy, target)
            changed = True
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    return changed


def installed_names(parent: Path) -> list[str]:
    """The rival mods with a copy in `parent`, by name."""
    by_folder = {installed_folder(name): name for name in REGISTRY}
    if not parent.is_dir():
        return []
    return sorted(by_folder[folder.name] for folder in parent.iterdir()
                  if folder.name in by_folder)


def names_for_ids(ids) -> list[str]:
    """Registry names for the mod ids a game reported active (case-insensitive)."""
    by_id = {mod.mod_id.upper(): mod.name for mod in REGISTRY.values()}
    return sorted({by_id[str(mod_id).upper()] for mod_id in ids or []
                   if str(mod_id).upper() in by_id})


def known_ids() -> list[str]:
    return sorted(mod.mod_id for mod in REGISTRY.values())


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    one = sub.add_parser("fetch", help="download and verify a pinned rival AI mod")
    one.add_argument("name", choices=sorted(REGISTRY))
    sub.add_parser("status", help="which rival AI mods this host has fetched")
    args = ap.parse_args(argv)
    if args.command == "fetch":
        target = fetch(args.name)
        mod = REGISTRY[args.name]
        print(f"{mod.title} {mod.release} ({mod.commit[:10]}) -> {target}")
        return 0
    for name, mod in sorted(REGISTRY.items()):
        why = problem(name)
        print(f"{name}: {mod.title} {mod.release} -- {why or 'fetched, digest verified'}")
    return 0


if __name__ == "__main__":
    sys.exit(main())
