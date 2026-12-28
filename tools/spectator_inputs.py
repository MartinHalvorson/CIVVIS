"""Content stamp shared by the spectator and the desktop app that ships it."""

from __future__ import annotations

import hashlib
import os
from pathlib import Path
from typing import Iterator, Sequence


def runtime_files(root: Path, paths: Sequence[str]) -> Iterator[str]:
    """Expand the literal paths and directory exclusions used by Git.

    Keep names relative with forward slashes on every platform. Prune an
    excluded directory before listing it. Like Path.rglob, don't descend
    through a directory symlink.
    """
    exclude = ":(exclude)"
    skipped = {p[len(exclude):] for p in paths if p.startswith(exclude)}

    def walk(directory: str) -> Iterator[str]:
        with os.scandir(root / directory) as entries:
            for entry in entries:
                name = directory + "/" + entry.name
                if name in skipped:
                    continue
                if entry.is_dir(follow_symlinks=False):
                    yield from walk(name)
                elif entry.is_file():
                    yield name

    for relative in paths:
        if relative.startswith(exclude):
            continue
        path = root / relative
        if path.is_file():
            yield relative
        elif path.is_dir():
            yield from walk(relative)


def runtime_snapshot(root: Path, paths: Sequence[str]) -> str:
    """Preserve the desktop stamp format, including for older pinned releases."""
    digest = hashlib.sha256()
    for name in sorted(runtime_files(root, paths)):
        relative = name.encode()
        digest.update(len(relative).to_bytes(4, "big"))
        digest.update(relative)
        with open(os.path.join(root, name), "rb") as source:
            digest.update(source.read())
    return digest.hexdigest()
