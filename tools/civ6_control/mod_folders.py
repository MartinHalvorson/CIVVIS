"""What installing any Civilization VI mod folder needs, whoever wrote the mod.

`player_mods.py` installs the interface mods a person plays with and
`rival_mods.py` the AI mods our opponents run. Both check a download against
its pinned digest and both must switch the copy on, so both do it here.
"""

from __future__ import annotations

import hashlib
import re
from pathlib import Path

_PROPERTIES = re.compile(r"<Properties>", re.I)
_ENABLED = re.compile(r"\s*<EnabledByDefault>[^<]*</EnabledByDefault>", re.I)


def content_digest(root: Path) -> str:
    """sha256 over `relative path NUL sha256(file)` lines, sorted by path.

    The pinned digests are made this way, so it cannot change without them.
    """
    digest = hashlib.sha256()
    paths = sorted(path.relative_to(root).as_posix()
                   for path in root.rglob("*") if path.is_file())
    for rel in paths:
        file_hash = hashlib.sha256((root / rel).read_bytes()).hexdigest()
        digest.update(rel.encode() + b"\0" + file_hash.encode() + b"\n")
    return digest.hexdigest()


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
