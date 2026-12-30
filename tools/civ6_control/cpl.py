"""Fetch and check the four non-broadcast CPL mods for private Civ VI matches.

Run `python3 -m tools.civ6_control.cpl fetch` once per host. `check` records
the source digests and MPH settings. Only a disposable game home gets enabled
copies. Neither command writes to Steam, the Civ VI install or the user's Mods.
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import tarfile
import tempfile
import xml.etree.ElementTree as ET
from dataclasses import dataclass
from pathlib import Path, PurePosixPath

from .mod_folders import content_digest, enabled_by_default
from .steam_workshop import _open_details  # use the same verified system CA fallback on macOS


@dataclass(frozen=True)
class Release:
    repository: str
    version: str
    item: int
    commit: str
    mod_id: str
    digest: str

    @property
    def url(self) -> str:
        return f"https://codeload.github.com/CivilizationVIBetterBalancedGame/{self.repository}/tar.gz/{self.commit}"

    def verify(self, folder: Path) -> Path:
        if not folder.is_dir():
            raise ValueError(f"{self.repository} {self.version} is missing. Run the CPL fetch command.")
        if folder.is_symlink() or any(p.is_symlink() for p in folder.rglob("*")):
            raise ValueError(f"unexpected link in {self.repository}")
        if content_digest(folder) != self.digest:
            raise ValueError(f"{self.repository} differs from the pinned {self.version} release")
        manifests = list(folder.glob("*.modinfo"))
        if len(manifests) != 1 or ET.parse(manifests[0]).getroot().get("id", "").lower() != self.mod_id:
            raise ValueError(f"wrong manifest in {self.repository}")
        return manifests[0]

    def fetch(self, root: Path, *, opener=_open_details) -> Path:
        dest = root / self.repository
        if dest.exists() or dest.is_symlink():
            self.verify(dest)
            return dest
        root.mkdir(parents=True, exist_ok=True)
        with tempfile.TemporaryDirectory(dir=root) as stage:
            unpacked = Path(stage) / "release"
            with opener(self.url, timeout=180) as stream:
                unpack(stream, unpacked, f"{self.repository}-{self.commit}")
            self.verify(unpacked)
            unpacked.rename(dest)
        return dest


# Public release tags of the league mods. BBM's stable release advanced
# from 1.39.5 during the season. Pin the commit, never a moving branch.
RELEASES = (
    Release("BetterBalancedGame", "7.5.1", 2865001760,
            "75788da7a1a35443a8ece91ec0e58c27fa620f30", "cb84075d-5007-4207-b662-c35a5f7be260",
            "9a3c6bb4e09858dc99f817a4f3a47ec7d1637a8bdc38595ef838149266168463"),
    Release("BetterBalancedGameExpanded", "2.1", 3533091092,
            "acbf5c6a3a0ff922fb0c78ae71efd5fac3dca18c", "2a0aa96a-a31c-4ce2-87ec-09152f6f3e00",
            "e42bd0d96cce18fdface270c74d8219e85d8516fb5ca7ca5d798cffb83ef903a"),
    Release("BetterBalancedStarts", "1.40.1", 3179425402,
            "4261c6c696336db7976caa185aabad598e6b53a2", "c88cba8b-8311-4d35-90c3-51a4a5d66542",
            "91e7640a16bd5b4b460e262b90763fadae66c610a88667b1bd43375dace87479"),
    Release("MultiplayerHelper", "1.8.0", 3307282026,
            "60fd715d8d2f15284720bb7594507ff19cc9eb7f", "619ac86e-d99d-4bf3-b8f0-8c5b8c402567",
            "ee75271edb8739015616cce2996e391bbeb5f1d9be1eae1743837eb693b02a6f"),
)
PRESETS = {"ffa": 2, "premier": 4}
#: The league table of the Hot Seat series (`civ6_hotseat.py --league ffa`): the
#: lobby is MPH's own free-for-all preset, the rules are BBG's and the map is
#: BBM's. BBG Expanded stays out: its art crashed repeated Mac games
#: (`docs/CIV6_LAB.md`), and its leaders are new to our deciders and to RHAI.
HOTSEAT_MODS = ("BetterBalancedGame", "BetterBalancedStarts", "MultiplayerHelper")
#: The folder name prefix of an installed copy, beside CIVVIS Control. Only
#: folders with this prefix are ever written or removed.
INSTALLED_PREFIX = "CivvisLeague_"
#: What CIVVIS Control's `seat` event says of a game that plays by `ffa`.
LEAGUE_SIGNS = ("bbg", "bbm", "no_barbarians", "no_trading_gold", "no_trading_strategics",
                "no_trading_favor", "no_military_alliance")
#: The values the series marks as its own beside the preset (docs/SERIES.md, "The
#: lobby of Series 4 and 5"). The game draws the leaders here, so it has to keep
#: the ten civilizations different.
SERIES_OWN = {"Game": {"GAME_REALISM": "1", "NO_DUPLICATE_CIVILIZATIONS": "1"},
              "Map": {"start": "1"}}
#: What a table sets for itself, so the preset does not (`_frontend_defaults_xml`).
TABLE_OWN = {"MAP_SIZE", "GAME_TURN_LIMIT"}
#: Preset values that name a type: the game stores their hash.
_TYPE_NAME = re.compile(r"(?:ERA|MAPSIZE|TURNLIMIT)_[A-Z_]+")


def cache() -> Path:
    return Path(os.environ.get("CIVVIS_CPL_DIR") or Path.home() / "civvis-civ6-cpl")


def unpack(stream, folder: Path, prefix: str) -> None:
    """Stream the large art files directly into a new staging tree."""
    folder.mkdir()
    with tarfile.open(fileobj=stream, mode="r|gz") as archive:
        for entry in archive:
            path = PurePosixPath(entry.name)
            if (not path.parts or path.parts[0] != prefix or ".." in path.parts
                    or "\\" in entry.name or ":" in entry.name or not (entry.isdir() or entry.isfile())):
                raise ValueError(f"unexpected release archive member {entry.name!r}")
            if entry.isdir():
                continue
            dest = folder.joinpath(*path.parts[1:])
            dest.parent.mkdir(parents=True, exist_ok=True)
            with archive.extractfile(entry) as source, dest.open("xb") as target:
                shutil.copyfileobj(source, target)


def preset(folder: Path, name: str) -> dict:
    """Read MPH configuration updates. These are overrides, not a complete lobby.

    Read the files MPH actually imports in manifest order. Keep values as XML
    strings here. Configuration IDs distinguish bool, int, enum and hash.
    """
    index = str(PRESETS[name])
    updates = {"Game": {}, "Map": {}}
    manifest, = folder.glob("*.modinfo")
    for node in ET.parse(manifest).findall("./FrontEndActions/UpdateDatabase[@id='CPL_SETTINGS']/File"):
        path = folder / node.text
        if path.suffix != ".xml":
            continue
        for row in ET.parse(path).findall("./ConfigurationUpdates/Row[@SourceId='MPH_PRESET']"):
            if row.get("SourceValue") != index:
                continue
            key, value = row.attrib["TargetId"], row.attrib["TargetValue"]
            group = updates[row.attrib["TargetGroup"]]
            if group.setdefault(key, value) != value:
                raise ValueError(f"conflicting MPH defaults for {key}")
    if not all(updates.values()):
        raise ValueError(f"no complete MPH configuration updates for {name}")
    if name == "premier":
        # The exclusions are applied by the lobby script, outside the XML.
        host = (folder / "ui" / "hostgame.lua").read_text(encoding="utf-8-sig")
        body = host.split("function Premier_League_Natural_Wonders()", 1)
        excluded = re.findall(r'"(FEATURE_[A-Z_]+)"', body[-1].split("\nend", 1)[0])
        if len(body) != 2 or sorted(excluded) != ["FEATURE_BERMUDA_TRIANGLE", "FEATURE_MATTERHORN", "FEATURE_NAMIB"]:
            raise ValueError("Premier League wonder exclusions changed")
        updates["Game"]["EXCLUDE_NATURAL_WONDERS"] = excluded
    return updates


def checked(root: Path) -> dict:
    """Produce a portable receipt from a verified tree, independent of host paths."""
    mods = {}
    for release in RELEASES:
        release.verify(root / release.repository)
        mods[release.repository] = dict(version=release.version, workshop=release.item, id=release.mod_id,
                                        commit=release.commit, digest=release.digest)
    return {"mods": mods, "presets": {key: preset(root / "MultiplayerHelper", key) for key in PRESETS}}


def stage(root: Path, mods: Path) -> dict:
    """Install into an existing disposable Mods directory, refusing any collision."""
    receipt = checked(root)
    for release in RELEASES:
        dest = mods / release.repository
        if dest.exists() or dest.is_symlink():
            raise FileExistsError(dest)
    for release in RELEASES:
        dest = mods / release.repository
        shutil.copytree(root / release.repository, dest)
        info = release.verify(dest)
        info.write_text(enabled_by_default(info.read_text(encoding="utf-8-sig")), encoding="utf-8")
    return receipt


def _replace(source: Path, target: Path) -> None:
    if target.exists():
        shutil.rmtree(target)
    shutil.copytree(source, target)


def problem() -> str | None:
    """Why this host cannot install the league table's mods, or None when it can."""
    for release in RELEASES:
        if release.repository in HOTSEAT_MODS:
            try:
                release.verify(cache() / release.repository)
            except (OSError, ValueError, ET.ParseError) as why:
                return f"{why} Run `python3 -m tools.civ6_control.cpl fetch`."
    return None


def lobby_rows(name: str, ruleset: str) -> str:
    """MPH's preset as configuration rows that apply when the ruleset is chosen.

    MPH offers its preset list in network lobbies only (`SupportsHotSeat="0"` on
    `MPH_PRESET`, configuration/Config.xml), so a Hot Seat table cannot pick it.
    These rows write the same values the preset would, and the series' own.
    """
    rows = []
    for group, values in preset(cache() / "MultiplayerHelper", name).items():
        for key, value in sorted({**values, **SERIES_OWN[group]}.items()):
            if key in TABLE_OWN or isinstance(value, list):
                continue
            hashed = ' Hash="1"' if _TYPE_NAME.fullmatch(value) else ""
            rows.append(f'\t\t<Row SourceGroup="Game" SourceId="RULESET" SourceValue="{ruleset}" '
                        f'TargetGroup="{group}" TargetId="{key}" TargetValue="{value}"{hashed} Static="1"/>\n')
    return "".join(rows)


def victories_off_sql(victories: list[str]) -> str:
    """Setup-database statements that keep these victories off under BBG.

    BBG lists every victory again with a parameter of its own, on by default, and its
    victory speed setting switches each one on when the ruleset is chosen (config.xml,
    order 19998). So these run after its file (live 2026-12-29: Diplomatic Victory
    asked off, and the game had it on)."""
    if any(not re.fullmatch(r"VICTORY_[A-Z_]+", name) for name in victories):
        raise ValueError(f"not victory types: {victories!r}")
    names = ", ".join(f"'{name}'" for name in victories)
    return (f"UPDATE Victories SET EnabledByDefault = 0 WHERE VictoryType IN ({names});\n"
            f"UPDATE Parameters SET DefaultValue = 0 WHERE ParameterId IN ({names});\n"
            f"UPDATE ConfigurationUpdates SET TargetValue = 0 WHERE TargetId IN ({names});\n")


def sync(parent: Path, wanted: bool, *, remove_dir=shutil.rmtree, replace_dir=None) -> bool:
    """The league mods beside CIVVIS Control in `parent`, or none of them.

    True when a folder changed. A copy holds the pinned files with the mod
    switched on; one already right is left alone. `remove_dir` and `replace_dir`
    are the installer's, which can write where macOS refuses a Terminal."""
    replace_dir = replace_dir or _replace
    folders = {INSTALLED_PREFIX + name: name for name in HOTSEAT_MODS} if wanted else {}
    changed = False
    if parent.is_dir():
        for folder in sorted(parent.iterdir()):
            if folder.name.startswith(INSTALLED_PREFIX) and folder.name not in folders:
                remove_dir(folder)
                changed = True
    for release in RELEASES:
        target = parent / (INSTALLED_PREFIX + release.repository)
        if target.name not in folders:
            continue
        source = release.verify(cache() / release.repository)
        with tempfile.TemporaryDirectory(prefix="civvis-league-") as stage_dir:
            copy = Path(stage_dir) / target.name
            shutil.copytree(source.parent, copy)
            info = copy / source.name
            info.write_text(enabled_by_default(info.read_text(encoding="utf-8-sig")), encoding="utf-8")
            if target.is_dir() and content_digest(target) == content_digest(copy):
                continue
            replace_dir(copy, target)
            changed = True
    return changed


def main(argv=None) -> None:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("action", choices=("check", "fetch"))
    args = parser.parse_args(argv)
    root = cache()
    try:
        if args.action == "fetch":
            for release in RELEASES:
                release.fetch(root)
        print(json.dumps(checked(root), indent=2, sort_keys=True))
    except (OSError, EOFError, ValueError, ET.ParseError, tarfile.TarError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
