#!/usr/bin/env python3
"""Standard Civ VI UI mods and optional Better Balanced Starts for Hot Seat.

Operator /goal (2026-12-14):
  "maybe we can make sure we have the 7 standard mods. betterbalanced starts
   can be an option too."

The seven community-standard Quality-of-Life UI mods change zero game rules
and dramatically improve playability in Civilization VI:
  1. Quick Deals (2460661464)               — all AI trade offers in one table
  2. Detailed Map Tacks (2428969051)        — live adjacency yields on map pins
  3. Extended Policy Cards (2266952591)     — exact yield preview per policy card
  4. Better Report Screen (UI) (1312585482) — empire reports (+ EPC engine)
  5. Better Trade Screen (873246701)        — sortable trade routes & durations
  6. Better Builder Charges Tracking (2409116842) — charges on map unit flags
  7. Sukritact's Simple UI Adjustments (939149009) — citizen hover & HUD polish

Optional map/spawn balance mod:
  * Better Balanced Starts (BBS) (2749991372) — balanced starts & fairer maps

The mods themselves are NOT shipped in this repository (they belong to their
authors). Instead, just like `rival_mods.py`, CIVVIS locates any copy the
player already has in Steam Workshop or in `~/civvis-civ6-player-mods/<name>`,
downloads missing ones on demand through the player's own running, signed-in
Steam client (`steam_workshop.download_many`, without subscribing the account),
and syncs copies with `<EnabledByDefault>1</EnabledByDefault>` into Civ VI's
scanned mods directory under `CivvisMod_<Name>` for the duration of the Hot
Seat session. Any mod the player already subscribed to and enabled in Steam
Workshop is left to Steam (never duplicated). When CIVVIS stops or uninstalls,
every `CivvisMod_*` folder is removed cleanly.

    python3 tools/civ6_control/player_mods.py status
    python3 tools/civ6_control/player_mods.py fetch --standard
    python3 tools/civ6_control/player_mods.py fetch --bbs
"""

from __future__ import annotations

import argparse
import contextlib
import hashlib
import os
import re
import shutil
import sqlite3
import sys
import tempfile
import zipfile
from dataclasses import dataclass
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ6_env as env  # noqa: E402

#: Environment variable overriding where downloaded player mods are cached.
HOME_ENV = "CIVVIS_PLAYER_MODS_DIR"
#: Folder prefix for CIVVIS-managed player mod copies beside CivvisControl.
#: Only folders with this prefix are ever written or removed here.
INSTALLED_PREFIX = "CivvisMod_"


@dataclass(frozen=True)
class PlayerMod:
    name: str
    title: str
    short_title: str
    workshop_id: int
    blurb: str
    #: Known ModId GUID (lowercase/uppercase insensitive) when verified; empty
    #: means accept the first valid `.modinfo` in the Workshop item.
    mod_id: str = ""
    #: "ui" (standard QoL UI mod, changes no rules) or "map" (gameplay/starts).
    kind: str = "ui"

    @property
    def workshop_url(self) -> str:
        return f"https://steamcommunity.com/sharedfiles/filedetails/?id={self.workshop_id}"


#: The seven standard Civ VI Quality-of-Life UI mods (purely UI, zero rules
#: changes). Ordered from highest impact to polish; Better Report Screen is
#: included beside Extended Policy Cards because EPC depends on it.
STANDARD_UI_MODS: tuple[PlayerMod, ...] = (
    PlayerMod(
        name="quick-deals",
        title="Quick Deals",
        short_title="Quick Deals",
        workshop_id=2460661464,
        mod_id="5aceed03-8639-4a81-8cbf-03f54d543502",
        blurb="All AI trade offers in one table",
    ),
    PlayerMod(
        name="detailed-map-tacks",
        title="Detailed Map Tacks",
        short_title="Detailed Map Tacks",
        workshop_id=2428969051,
        mod_id="4ecfcc62-5471-4435-b295-590df213e8d8",
        blurb="Live adjacency yields on map pins",
    ),
    PlayerMod(
        name="extended-policy-cards",
        title="Extended Policy Cards",
        short_title="Extended Policy Cards",
        workshop_id=2266952591,
        mod_id="382a187f-c8ba-4094-a6a7-0d5315661f33",
        blurb="Exact yield preview on every policy card",
    ),
    PlayerMod(
        name="better-report-screen",
        title="Better Report Screen (UI)",
        short_title="Better Report Screen",
        workshop_id=1312585482,
        mod_id="6f2888d4-79dc-415f-a8ff-f9d81d7afb53",
        blurb="Empire reports (required by Extended Policy Cards)",
    ),
    PlayerMod(
        name="better-trade-screen",
        title="Better Trade Screen",
        short_title="Better Trade Screen",
        workshop_id=873246701,
        mod_id="8d4fa23a-ef43-440c-8422-2bec11f8f5d7",
        blurb="Sortable trade routes and turns remaining",
    ),
    PlayerMod(
        name="better-builder-charges",
        title="Better Builder Charges Tracking",
        short_title="Builder Charges",
        workshop_id=2409116842,
        mod_id="c6477d9f-6bad-4d24-9e76-49cda4f0a966",
        blurb="Builder charges shown on unit flags",
    ),
    PlayerMod(
        name="sukritact-simple-ui",
        title="Sukritact's Simple UI Adjustments",
        short_title="Sukritact's UI",
        workshop_id=939149009,
        mod_id="805cc499-c534-4e0a-bdce-32fb3c53ba38",
        blurb="City yield hover and HUD polish",
    ),
)

BBS_MOD = PlayerMod(
    name="bbs",
    title="Better Balanced Starts (BBS)",
    short_title="Better Balanced Starts",
    workshop_id=2749991372,
    mod_id="c88cba8b-8311-4d35-90c3-51a4a5d66550",
    blurb="Fairer starting locations and map balance",
    kind="map",
)

OPTIONAL_MODS: tuple[PlayerMod, ...] = (BBS_MOD,)
ALL_MODS: tuple[PlayerMod, ...] = (*STANDARD_UI_MODS, *OPTIONAL_MODS)
REGISTRY: dict[str, PlayerMod] = {mod.name: mod for mod in ALL_MODS}
STANDARD_UI_NAMES: tuple[str, ...] = tuple(mod.name for mod in STANDARD_UI_MODS)
BBS_NAME = BBS_MOD.name

_MOD_ID = re.compile(r'<Mod\s+[^>]*\bid="([^"]+)"', re.I)
_PROPERTIES = re.compile(r"<Properties>", re.I)
_ENABLED = re.compile(r"\s*<EnabledByDefault>[^<]*</EnabledByDefault>", re.I)
_INGAME_END = re.compile(r"</InGameActions>", re.I)
_FILES_END = re.compile(r"</Files>", re.I)

#: Sukritact's Simple UI Adjustments replaces `CityBannerManager` and
#: `WonderBuiltPopup` via `<ReplaceUIScript>` without putting those two files in
#: `<ImportFiles>`, so a higher-LoadOrder wrapper (`CivvisHotseatView.lua`,
#: `CivvisControlAutoClose.lua`) cannot chain `include(...)` on them unless our
#: temporary `CivvisMod_SukritactSimpleUi` copy exports them into VFS.
#:
#: The banner script is exported under a name of ours, never its own. The
#: shipped `CityBannerManager.lua` ends with
#: `include("CityBannerManager_", true)`, which loads every exported file whose
#: name begins so, and `CityBannerManager_Suk_UI.lua` itself includes the shipped
#: script: exported as it is named, it loaded twice. Its second load saved its
#: own `CityBanner.Initialize` as the "base" one, so the first city founded
#: called it without end (live 2026-12-16: the Lua stack passed 16 GB on turn 1
#: and took the desktop with it).
SUKRITACT_BANNER = "UI/Common/CityBannerManager_Suk_UI.lua"
SUKRITACT_BANNER_EXPORT = "UI/Common/CivvisSuk_CityBannerManager.lua"
SUKRITACT_VFS_FILES: tuple[str, ...] = (
    SUKRITACT_BANNER_EXPORT,
    "UI/Common/Suk_WonderBuiltPopup.lua",
)
SUKRITACT_IMPORT_ACTION = (
    '    <ImportFiles id="Civvis_Suk_ImportFiles">\n'
    '      <Properties>\n'
    '        <LoadOrder>10</LoadOrder>\n'
    '      </Properties>\n'
    + "".join(f"      <File>{path}</File>\n" for path in SUKRITACT_VFS_FILES)
    + '    </ImportFiles>\n'
)


def parse_names(raw: "str | list[str] | tuple[str, ...] | None") -> list[str]:
    """Validate and preserve order of requested player mod names."""
    if raw is None:
        return []
    parts = raw.split(",") if isinstance(raw, str) else list(raw)
    seen: list[str] = []
    unknown: list[str] = []
    for part in parts:
        name = str(part).strip().lower()
        if not name:
            continue
        if name not in REGISTRY:
            unknown.append(name)
        elif name not in seen:
            seen.append(name)
    if unknown:
        raise ValueError(f"unknown player mod {', '.join(unknown)}; "
                         f"known: {', '.join(REGISTRY)}")
    return seen


def home() -> Path:
    named = os.environ.get(HOME_ENV)
    return Path(named).expanduser() if named else Path.home() / "civvis-civ6-player-mods"


def source_dir(name: str) -> Path:
    return home() / name


def installed_folder(name: str) -> str:
    return INSTALLED_PREFIX + re.sub(r"[^A-Za-z0-9]", "", name.title())


def workshop_content_dirs() -> list[Path]:
    """Every Steam Workshop content folder for Civilization VI on this computer."""
    if env.on_windows():
        dirs: list[Path] = []
        seen: set[str] = set()
        for root in env.windows_steam_roots():
            for library in env.steam_libraries(root):
                candidate = library / "steamapps" / "workshop" / "content" / env.STEAM_APP_ID
                key = str(candidate).lower()
                if key not in seen:
                    seen.add(key)
                    dirs.append(candidate)
        return dirs
    primary = env.macos_workshop_dir()
    dirs = [primary]
    seen = {str(primary)}
    # Scan secondary Steam libraries on macOS (e.g., external drives listed in
    # Steam/steamapps/libraryfolders.vdf) in addition to the default location.
    if len(primary.parents) >= 4:
        steam_root = primary.parents[3]
        for library in env.steam_libraries(steam_root):
            candidate = library / "steamapps" / "workshop" / "content" / env.STEAM_APP_ID
            key = str(candidate)
            if key not in seen:
                seen.add(key)
                dirs.append(candidate)
    return dirs


def find_modinfo(root: Path) -> Path | None:
    """The primary `.modinfo` inside a downloaded mod folder, or None."""
    if not root.is_dir():
        return None
    direct = sorted(p for p in root.iterdir() if p.is_file() and p.suffix.lower() == ".modinfo")
    if direct:
        return direct[0]
    nested = sorted(root.rglob("*.modinfo"))
    return nested[0] if nested else None


def read_mod_id(root: Path) -> str | None:
    modinfo = find_modinfo(root)
    if modinfo is None:
        return None
    try:
        text = modinfo.read_text(encoding="utf-8-sig", errors="replace")
    except OSError:
        return None
    match = _MOD_ID.search(text)
    return match.group(1).strip() if match else None


def enabled_by_default(modinfo: str) -> str:
    """Return `modinfo` with `<EnabledByDefault>1</EnabledByDefault>` in the
    mod's own (first) `<Properties>` block."""
    text = _ENABLED.sub("", modinfo, count=1)
    match = _PROPERTIES.search(text)
    if match is None:
        raise ValueError("the modinfo has no <Properties> block")
    return (text[:match.end()] + "\n\t\t<EnabledByDefault>1</EnabledByDefault>"
            + text[match.end():])


def prepare_modinfo(name: str, modinfo: str) -> str:
    """Prepare a copied companion `.modinfo` for automatic Hot Seat loading.

    Sets `<EnabledByDefault>1</EnabledByDefault>` and, for our temporary copy of
    Sukritact's Simple UI Adjustments, adds VFS `<ImportFiles>` entries for
    its city banner script (as `SUKRITACT_BANNER_EXPORT`, see there) and
    `Suk_WonderBuiltPopup.lua` so `CivvisHotseatView.lua` and
    `CivvisControlAutoClose.lua` can chain them.
    """
    text = enabled_by_default(modinfo)
    if name == "sukritact-simple-ui" and "Civvis_Suk_ImportFiles" not in text:
        match = _INGAME_END.search(text)
        if match is not None:
            text = text[:match.start()] + SUKRITACT_IMPORT_ACTION + text[match.start():]
            listed = list(_FILES_END.finditer(text))
            if listed:
                at = listed[-1].start()
                text = text[:at] + f"  <File>{SUKRITACT_BANNER_EXPORT}</File>\n  " + text[at:]
    return text


def add_exports(name: str, copy: Path) -> None:
    """The files `prepare_modinfo` names that the mod does not ship itself."""
    if name == "sukritact-simple-ui" and (copy / SUKRITACT_BANNER).is_file():
        shutil.copyfile(copy / SUKRITACT_BANNER, copy / SUKRITACT_BANNER_EXPORT)


def content_digest(root: Path) -> str:
    """Stable sha256 over relative path and file digests."""
    digest = hashlib.sha256()
    paths = sorted(path.relative_to(root).as_posix()
                   for path in root.rglob("*") if path.is_file())
    for rel in paths:
        file_hash = hashlib.sha256((root / rel).read_bytes()).hexdigest()
        digest.update(rel.encode() + b"\0" + file_hash.encode() + b"\n")
    return digest.hexdigest()


def _is_civvis_managed_path(path: str) -> bool:
    parts = [part.lower() for part in str(path or "").replace("\\", "/").split("/") if part]
    return any(part.startswith(INSTALLED_PREFIX.lower()) for part in parts)


def subscribed_workshop_mod_ids(mods_db: Path | None = None) -> set[str]:
    """Uppercase ModIds already enabled from Steam Workshop in `Mods.sqlite`.

    Read-only best effort: returns an empty set if `Mods.sqlite` does not exist
    yet or cannot be read. Used so CIVVIS never installs a duplicate ModId
    beside a player's already-active Steam Workshop subscription.

    In Civ VI's `Mods.sqlite`, active mods in a `ModGroup` carry an explicit
    `ModGroupItems` row with `Disabled = 0`; mods absent from `ModGroupItems`
    are NOT loaded in that group, so an INNER JOIN is required.
    """
    db_path = mods_db if mods_db is not None else (env.user_dir() / "Mods.sqlite")
    if not db_path.is_file():
        return set()
    try:
        with contextlib.closing(sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)) as con:
            group = con.execute(
                "SELECT ModGroupRowId FROM ModGroups WHERE Selected = 1 LIMIT 1"
            ).fetchone()
            if group is None:
                group = con.execute(
                    "SELECT ModGroupRowId FROM ModGroups ORDER BY SortIndex, ModGroupRowId LIMIT 1"
                ).fetchone()
            if group is None:
                return set()
            group_id = group[0]
            rows = con.execute(
                """
                SELECT m.ModId, sf.Path
                FROM Mods m
                JOIN ScannedFiles sf ON sf.ScannedFileRowId = m.ScannedFileRowId
                JOIN ModGroupItems mgi
                    ON mgi.ModRowId = m.ModRowId AND mgi.ModGroupRowId = ?
                WHERE COALESCE(mgi.Disabled, 0) = 0
                """,
                (group_id,),
            ).fetchall()
    except sqlite3.Error:
        return set()
    active: set[str] = set()
    for mod_id, path in rows:
        norm = str(path or "").replace("\\", "/").lower()
        if f"/workshop/content/{env.STEAM_APP_ID}/" in norm and mod_id:
            active.add(str(mod_id).upper())
    return active


def manual_installed_mod_ids(parent: Path | None = None,
                             mods_db: Path | None = None) -> set[str]:
    """Uppercase ModIds already present outside CIVVIS-managed `CivvisMod_*` folders.

    Covers mods the player manually extracted into their `Mods` folder (or
    enabled outside Steam Workshop in `Mods.sqlite`) so `sync()` never creates a
    duplicate `ModId` copy beside them.
    """
    found: set[str] = set()
    if parent is not None and parent.is_dir():
        for folder in sorted(parent.iterdir()):
            if not folder.is_dir() or folder.name.startswith(INSTALLED_PREFIX):
                continue
            mod_id = read_mod_id(folder)
            if mod_id:
                found.add(mod_id.upper())
    db_path = mods_db if mods_db is not None else (env.user_dir() / "Mods.sqlite")
    if db_path.is_file():
        try:
            with contextlib.closing(sqlite3.connect(f"file:{db_path}?mode=ro", uri=True)) as con:
                group = con.execute(
                    "SELECT ModGroupRowId FROM ModGroups WHERE Selected = 1 LIMIT 1"
                ).fetchone()
                if group is None:
                    group = con.execute(
                        "SELECT ModGroupRowId FROM ModGroups ORDER BY SortIndex, ModGroupRowId LIMIT 1"
                    ).fetchone()
                if group is not None:
                    rows = con.execute(
                        """
                        SELECT m.ModId, sf.Path
                        FROM Mods m
                        JOIN ScannedFiles sf ON sf.ScannedFileRowId = m.ScannedFileRowId
                        JOIN ModGroupItems mgi
                            ON mgi.ModRowId = m.ModRowId AND mgi.ModGroupRowId = ?
                        WHERE COALESCE(mgi.Disabled, 0) = 0
                        """,
                        (group[0],),
                    ).fetchall()
                    for mod_id, path in rows:
                        if mod_id and not _is_civvis_managed_path(path):
                            found.add(str(mod_id).upper())
        except sqlite3.Error:
            pass
    return found


def find_local_source(name: str, *, workshop_dirs: list[Path] | None = None,
                      active_workshop_ids: set[str] | None = None) -> tuple[str, Path | None]:
    """Locate `name` locally without talking to Steam.

    Returns `(state, path)`:
      * `"subscribed"` — active via Steam Workshop in `Mods.sqlite` (no copy needed)
      * `"cached"`     — cached in `~/civvis-civ6-player-mods/<name>`
      * `"workshop"`   — present in Steam Workshop content folder on disk
      * `"missing"`    — needs to be fetched from Steam Workshop
    """
    mod = REGISTRY[name]
    cached = source_dir(name)
    active = active_workshop_ids if active_workshop_ids is not None else subscribed_workshop_mod_ids()
    if mod.mod_id and mod.mod_id.upper() in active:
        return "subscribed", None
    ws_dirs = workshop_dirs if workshop_dirs is not None else workshop_content_dirs()
    for base in ws_dirs:
        candidate = base / str(mod.workshop_id)
        if find_modinfo(candidate) is not None:
            found_id = read_mod_id(candidate)
            if found_id and found_id.upper() in active:
                return "subscribed", candidate
            return "workshop", candidate
    if find_modinfo(cached) is not None:
        found_id = read_mod_id(cached)
        if found_id and found_id.upper() in active:
            return "subscribed", cached
        return "cached", cached
    return "missing", None


def status_summary(names: list[str] | tuple[str, ...] | None = None, *,
                   workshop_dirs: list[Path] | None = None,
                   mods_db: Path | None = None) -> dict:
    """Fast local status for `names` (default: all registered player mods)."""
    selected = parse_names(list(REGISTRY) if names is None else list(names))
    active = subscribed_workshop_mod_ids(mods_db)
    ws_dirs = workshop_dirs if workshop_dirs is not None else workshop_content_dirs()
    items: dict[str, dict] = {}
    ready_count = 0
    for name in selected:
        state, path = find_local_source(name, workshop_dirs=ws_dirs, active_workshop_ids=active)
        if state != "missing":
            ready_count += 1
        items[name] = {
            "title": REGISTRY[name].title,
            "workshop_id": REGISTRY[name].workshop_id,
            "state": state,
            "path": str(path) if path else None,
        }
    return {
        "total": len(selected),
        "ready": ready_count,
        "missing": len(selected) - ready_count,
        "items": items,
    }


def _copy_payload(source: Path, dest: Path) -> None:
    """Copy a Workshop item folder or legacy zip safely into `dest`."""
    if source.is_file():
        with zipfile.ZipFile(source) as archive:
            for member in archive.namelist():
                parts = Path(member).parts
                if any(part in ("..", "") or part.startswith("/") for part in parts):
                    raise ValueError(f"unsafe path in Workshop archive: {member}")
            archive.extractall(dest)
        return
    if source.is_dir():
        shutil.copytree(source, dest, dirs_exist_ok=True)
        return
    raise RuntimeError(f"Workshop path does not exist: {source}")


def ensure_fetched(names: list[str] | tuple[str, ...], *,
                   downloader=None,
                   lock=None,
                   timeout_s: float | None = None,
                   workshop_dirs: list[Path] | None = None,
                   mods_db: Path | None = None) -> tuple[list[str], dict[str, str]]:
    """Ensure every mod in `names` is available locally (subscribed, cached, or
    downloaded via the local Steam client in one batch).

    Returns `(ready_names, errors_by_name)`. Never raises on Steam/network
    failure so a player can still launch Civ VI even offline.
    """
    selected = parse_names(list(names))
    if not selected:
        return [], {}
    active = subscribed_workshop_mod_ids(mods_db)
    ws_dirs = workshop_dirs if workshop_dirs is not None else workshop_content_dirs()
    ready_names: list[str] = []
    missing: list[PlayerMod] = []
    for name in selected:
        state, _path = find_local_source(name, workshop_dirs=ws_dirs, active_workshop_ids=active)
        if state == "missing":
            missing.append(REGISTRY[name])
        else:
            ready_names.append(name)
    if not missing:
        return ready_names, {}

    from civ6_control import steam_workshop  # noqa: PLC0415

    effective_timeout = timeout_s
    if effective_timeout is None:
        # BBS carries ~200 art/map files and needs a wider window than UI-only
        # downloads on slower connections.
        effective_timeout = 90.0 if any(mod.name == BBS_NAME for mod in missing) else 60.0

    errors: dict[str, str] = {}
    kwargs: dict = {"timeout_s": effective_timeout}
    if lock is not None:
        kwargs["lock"] = lock
    try:
        fetched = (downloader or steam_workshop.download_many)(
            [mod.workshop_id for mod in missing], **kwargs)
    except Exception as error:  # noqa: BLE001
        for mod in missing:
            errors[mod.name] = str(error)
        return ready_names, errors

    for mod in missing:
        result = fetched.get(mod.workshop_id) or fetched.get(str(mod.workshop_id)) or {}
        if not isinstance(result, dict) or result.get("error"):
            errors[mod.name] = str((result or {}).get("error") or "Steam returned no folder")
            continue
        if not result.get("folder"):
            # Path("") is the working directory: copying it would look like a
            # Workshop item with no .modinfo in it.
            errors[mod.name] = "Steam returned no folder"
            continue
        folder = Path(result["folder"])
        staging = Path(tempfile.mkdtemp(prefix=f"civvis-player-mod-{mod.name}-"))
        try:
            unpacked = staging / "unpacked"
            unpacked.mkdir()
            _copy_payload(folder, unpacked)
            modinfo = find_modinfo(unpacked)
            if modinfo is None:
                errors[mod.name] = "downloaded item contains no .modinfo"
                continue
            found_id = read_mod_id(unpacked)
            if mod.mod_id and found_id and found_id.upper() != mod.mod_id.upper():
                errors[mod.name] = f"unexpected ModId {found_id} (expected {mod.mod_id})"
                continue
            target = source_dir(mod.name)
            if target.exists():
                shutil.rmtree(target)
            target.parent.mkdir(parents=True, exist_ok=True)
            shutil.move(str(unpacked), str(target))
            ready_names.append(mod.name)
        except Exception as error:  # noqa: BLE001
            errors[mod.name] = str(error)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    # Preserve original requested order.
    ordered = [name for name in selected if name in set(ready_names)]
    return ordered, errors


def sync(parent: Path, names: list[str] | tuple[str, ...], *,
         skip_subscribed: bool = True,
         workshop_dirs: list[Path] | None = None,
         mods_db: Path | None = None,
         remove_dir=None,
         replace_dir=None) -> tuple[bool, list[str], list[str]]:
    """Make `parent` hold `CivvisMod_*` copies for each available mod in `names`
    that is not already active via Steam Workshop or a manual copy in `parent`.

    Returns `(changed, installed_names, subscribed_names)`.
    """
    selected = parse_names(list(names))
    active = subscribed_workshop_mod_ids(mods_db) if skip_subscribed else set()
    existing = manual_installed_mod_ids(parent, mods_db) if skip_subscribed else set()
    active_or_existing = active | existing
    ws_dirs = workshop_dirs if workshop_dirs is not None else workshop_content_dirs()
    wanted: dict[str, tuple[str, Path]] = {}
    subscribed: list[str] = []
    for name in selected:
        state, path = find_local_source(name, workshop_dirs=ws_dirs,
                                        active_workshop_ids=active_or_existing)
        if state == "subscribed":
            subscribed.append(name)
            continue
        if path is not None:
            wanted[installed_folder(name)] = (name, path)

    do_remove = remove_dir or shutil.rmtree
    changed = False
    if parent.is_dir():
        for folder in sorted(parent.iterdir()):
            if folder.name.startswith(INSTALLED_PREFIX) and folder.name not in wanted:
                do_remove(folder)
                changed = True

    installed: list[str] = []
    for folder_name, (name, src) in wanted.items():
        target = parent / folder_name
        staging = Path(tempfile.mkdtemp(prefix="civvis-pmod-copy-"))
        try:
            copy = staging / folder_name
            shutil.copytree(src, copy)
            modinfo = find_modinfo(copy)
            if modinfo is None:
                continue
            modinfo.write_text(
                prepare_modinfo(name, modinfo.read_text(encoding="utf-8-sig", errors="replace")),
                encoding="utf-8",
            )
            add_exports(name, modinfo.parent)
            if target.is_dir() and content_digest(target) == content_digest(copy):
                installed.append(name)
                continue
            parent.mkdir(parents=True, exist_ok=True)
            if replace_dir is not None:
                replace_dir(copy, target)
            else:
                if target.exists():
                    do_remove(target)
                shutil.copytree(copy, target)
            changed = True
            installed.append(name)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    return changed, installed, subscribed


def uninstall(parent: Path, *, remove_dir=None) -> bool:
    """Remove every `CivvisMod_*` folder from `parent`; True if anything went."""
    changed = False
    if not parent.is_dir():
        return False
    do_remove = remove_dir or shutil.rmtree
    for folder in sorted(parent.iterdir()):
        if folder.name.startswith(INSTALLED_PREFIX):
            do_remove(folder)
            changed = True
    return changed


def installed_names(parent: Path) -> list[str]:
    """The player mods currently installed under `parent`, by registry name."""
    by_folder = {installed_folder(name): name for name in REGISTRY}
    if not parent.is_dir():
        return []
    return [by_folder[folder.name] for folder in sorted(parent.iterdir())
            if folder.name in by_folder]


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="command", required=True)
    sub.add_parser("status", help="show which standard UI mods and BBS are ready locally")
    fetch_p = sub.add_parser("fetch", help="download missing mods through your running Steam client")
    fetch_p.add_argument("names", nargs="*",
                         help="specific mods to fetch (default: --standard); "
                              f"known: {', '.join(sorted(REGISTRY))}")
    fetch_p.add_argument("--standard", action="store_true", help="fetch all 7 standard UI mods")
    fetch_p.add_argument("--bbs", action="store_true", help="fetch Better Balanced Starts (BBS)")
    fetch_p.add_argument("--all", action="store_true", help="fetch all 7 standard UI mods plus BBS")
    args = ap.parse_args(argv)
    if args.command == "status":
        summary = status_summary()
        for name, info in summary["items"].items():
            mod = REGISTRY[name]
            tag = "standard UI" if mod.kind == "ui" else "optional"
            where = f" ({info['path']})" if info["path"] else ""
            print(f"{name:<24} [{tag:<11}] {info['state']:<10} {mod.title}{where}")
        print(f"\nready: {summary['ready']}/{summary['total']}")
        return 0
    wanted: list[str] = list(args.names)
    if args.all:
        wanted = list(REGISTRY)
    else:
        if args.standard or not (wanted or args.bbs):
            wanted.extend(STANDARD_UI_NAMES)
        if args.bbs:
            wanted.append(BBS_NAME)
    try:
        wanted = parse_names(wanted)
    except ValueError as error:
        print(str(error), file=sys.stderr)
        return 2
    ready, errors = ensure_fetched(wanted)
    for name in ready:
        print(f"ready: {REGISTRY[name].title} ({name})")
    for name, err in errors.items():
        print(f"failed: {REGISTRY[name].title} ({name}): {err}", file=sys.stderr)
    return 1 if errors else 0


if __name__ == "__main__":
    raise SystemExit(main())
