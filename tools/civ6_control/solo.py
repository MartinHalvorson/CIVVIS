"""The CIVVIS engine in the computer rivals' seats of a game a person sets up.

Two halves that never touch each other's files:

* What the mod carries (`payload`): the script that opens and closes the rivals'
  turns, its interface half, the agent once (`BODY`) and one short script a seat
  that loads it. The same files for everybody, as a Steam Workshop item must be.
* What the CIVVIS program leaves for it (`publish`, `tools/civ6_solo.py --person`):
  each seat's settings, in a small database at a fixed path the scripts read when
  the game loads (`workshop_loader.lua`).

Without a running program the seats' scripts load no agent and mark no seat, so the
game is Civ VI with whatever AI the mod otherwise gives it.

`build` writes the files as a mod of their own, for a computer whose copy of
CIVVIS AI fix does not carry them yet.
"""

from __future__ import annotations

import hashlib
import os
import xml.etree.ElementTree as ET
from pathlib import Path

from civ6_control import install, workshop

#: Every computer player a standard game can have beside the person.
SEATS = tuple(range(1, 12))
#: The settings, one path per system (see `workshop.SHARED_DB`; Hot Seat keeps its own).
SETTINGS = {"darwin": "/Users/Shared/CIVVIS/civvis-single-player.sqlite",
            "win32": "C:/Users/Public/CIVVIS/civvis-single-player.sqlite"}
#: Another place for them, for a check that must leave a player's own alone.
SETTINGS_ENV = "CIVVIS_SOLO_SETTINGS"
#: The agent, once for every seat: Civ VI drops a script much above 1 MB, and eleven
#: whole copies would make every subscriber's download eleven times the size.
BODY = "CivvisSoloBody"
MOD_NAME = "CivvisSinglePlayer"
MOD_ID = "0f5b8a53-6c1e-4d0b-8a77-52f0c1c5e9d4"
MANIFEST = f"{MOD_NAME}.modinfo"
OPTIONS = "CivvisBonusOptions.sql"


def settings_db() -> Path:
    named = os.environ.get(SETTINGS_ENV)
    if named:
        return Path(named)
    return Path(SETTINGS["win32" if workshop.env.on_windows() else "darwin"])


def own_folder() -> Path:
    """Where the files go as a mod of their own: the folder Civ VI reads a player's mods from."""
    env = workshop.env
    return (env.scanned_user_mods_dir() or env.mods_dir()) / MOD_NAME


def _managed(folder: Path) -> set[Path]:
    """Refresh only our own mod. Never replace a link or a player's other files."""
    if not folder.exists() and not folder.is_symlink():
        return set()
    try:
        if folder.is_symlink() or (folder / MANIFEST).is_symlink():
            raise ValueError("a link")
        files = set(folder.iterdir())
        if not files:
            return files
        info = ET.parse(folder / MANIFEST).getroot()
        if info.get("id", "").lower() != MOD_ID:
            raise ValueError("a different mod")
        names = {node.text for node in info.findall("Files/File")} | {MANIFEST}
        for path in files:
            if path.is_symlink() or not path.is_file() or path.name not in names:
                raise ValueError(f"unrecognized file {path.name}")
        return files
    except (OSError, ET.ParseError, ValueError) as error:
        raise SystemExit(f"Cannot refresh {folder} ({error}). Move this folder out of Mods first.") from error


def remove() -> bool:
    """Take that mod away again (Civ VI closed); whether there was one."""
    folder = own_folder()
    if not (folder / MANIFEST).is_file():
        return False
    for path in _managed(folder):
        path.unlink()
    folder.rmdir()
    return True


def _source(name: str) -> str:
    return install.installed_lua((install.MOD_SOURCE / name).read_text(encoding="utf-8"))


def body() -> str:
    return _source("CivvisControlAgent.lua")


def body_sha256() -> str:
    """Names the agent these tools were written with, in every seat's record."""
    return hashlib.sha256(body().encode("utf-8")).hexdigest()


def payload() -> dict[str, str]:
    """The files, by name, exactly as a player gets them."""
    context = (install.MOD_SOURCE / f"{install.SOLO_MARK}.xml").read_text(encoding="utf-8")
    live, adapter = _source(f"{install.SOLO_LIVE}.lua"), _source(f"{install.SOLO_SEAT}.lua")
    files = {f"{install.SOLO_NOTIFICATIONS}.lua": _source(f"{install.SOLO_NOTIFICATIONS}.lua"),
             f"{install.SOLO_TURNS}.lua": _source(f"{install.SOLO_TURNS}.lua"),
             f"{install.SOLO_TURNS}.sql": (install.MOD_SOURCE / f"{install.SOLO_TURNS}.sql").read_text(encoding="utf-8"),
             f"{install.SOLO_MARK}.lua": (workshop.loader(None, SETTINGS) + live
                                          + _source(f"{install.SOLO_MARK}.lua")),
             f"{install.SOLO_MARK}.xml": context,
             f"{BODY}.lua": body()}
    for seat in SEATS:
        name = install.SOLO_AGENT.format(seat=seat)
        files[f"{name}.lua"] = (
            workshop.loader(seat, SETTINGS) + live
            + f"if CivvisControlConfig.HarnessRun ~= nil and CivvisSoloLive() and CivvisSoloSeated({seat}) then\n"
            + adapter + f'include("{BODY}");\nend\n')
        files[f"{name}.xml"] = context
    return files


def actions() -> str:
    """The modinfo's in-game actions for `payload`."""
    names = [install.SOLO_MARK] + [install.SOLO_AGENT.format(seat=seat) for seat in SEATS]
    contexts = "".join(f"      <File>{name}.xml</File>\n" for name in names)
    return (f'    <ImportFiles id="CivvisSoloBody">\n      <File>{BODY}.lua</File>\n'
            f'      <File>{install.SOLO_NOTIFICATIONS}.lua</File>\n    </ImportFiles>\n'
            f'    <UpdateDatabase id="CivvisSoloRest">\n      <Properties><LoadOrder>950</LoadOrder></Properties>\n'
            f'      <File>{install.SOLO_TURNS}.sql</File>\n    </UpdateDatabase>\n'
            f'    <AddGameplayScripts id="CivvisSoloTurns">\n      <File>{install.SOLO_TURNS}.lua</File>\n'
            f'    </AddGameplayScripts>\n    <AddUserInterfaces id="CivvisSoloSeats">\n'
            f'      <Properties><Context>InGame</Context></Properties>\n{contexts}    </AddUserInterfaces>\n')


def listed() -> str:
    return "".join(f"    <File>{name}</File>\n" for name in payload())


def modinfo(*, supplement: bool = False) -> str:
    extra = before = after = ""
    description = ("While the CIVVIS program runs beside the game, its engine plays the computer "
                   "players of your Single Player games.")
    if supplement:
        from civ6_control import rivals

        description += (" With CIVVIS AI fix, choose CIVVIS bonuses in Advanced Setup before an "
                        "Ancient Era start. Keep this mod enabled when you load that game.")
        before = f"""  <References>
    <Mod id="{rivals.MOD_ID}" title="CIVVIS AI fix"/>
  </References>
  <ActionCriteria>
{rivals.bonus_criteria()}  </ActionCriteria>
  <FrontEndActions>
    <UpdateDatabase id="CivvisCompanionOptions">
      <Properties><LoadOrder>200000</LoadOrder></Properties>
      <File>{OPTIONS}</File>
    </UpdateDatabase>
  </FrontEndActions>
"""
        after = rivals.BONUS_ACTIONS
        extra = "".join(f"    <File>{name}</File>\n" for name in (OPTIONS, *rivals.bonuses()))
    return f"""<?xml version="1.0" encoding="utf-8"?>
<Mod id="{MOD_ID}" version="1">
  <Properties>
    <Name>CIVVIS Single Player</Name>
    <Teaser>The CIVVIS engine plays your computer rivals.</Teaser>
    <Description>{description}</Description>
    <Authors>CIVVIS</Authors>
    <EnabledByDefault>1</EnabledByDefault>
    <CompatibleVersions>2.0</CompatibleVersions>
    <AffectsSavedGames>0</AffectsSavedGames>
  </Properties>
{before}  <InGameActions>
{after}{actions()}  </InGameActions>
  <Files>
{extra}{listed()}  </Files>
</Mod>
"""


def build(target: Path, *, supplement: bool = False) -> Path:
    """The files as a mod of their own, in `target` (made, or refreshed file by file)."""
    target = Path(target)
    old = _managed(target)
    wanted = payload()
    if supplement:
        from civ6_control import rivals

        wanted[OPTIONS] = (rivals.SOURCE / OPTIONS).read_text(encoding="utf-8")
        wanted.update(rivals.bonuses())
    wanted[MANIFEST] = modinfo(supplement=supplement)
    target.mkdir(parents=True, exist_ok=True)
    for name, text in wanted.items():
        if (target / name) in old and (target / name).read_bytes() == text.encode("utf-8"):
            continue
        if name.endswith(".lua"):
            install._write_script(target / name, text)
        else:
            (target / name).write_text(text, encoding="utf-8")
    for path in old:
        if path.name not in wanted:
            path.unlink()
    return target


def seat_sets(config: dict, settings: dict) -> dict[int, dict]:
    """Every script's settings by seat, `workshop.BASE_SEAT` for the turn scripts."""
    base = {key: config.get(key) for key in ("RunTag", "HarnessRun", "OrdersDb", "HarnessFreshSeconds")}
    sets = {workshop.BASE_SEAT: {**base, "RequireHarness": True}}
    for seat in SEATS:
        own = install.solo_seat_config(dict(config, SoloSeats=list(SEATS)), seat, settings)
        # Lists of one kind of thing are all the loader reads back.
        sets[seat] = {**own, **base, "RequireHarness": True,
                      "RunTag": install.hotseat_seat_tag(config.get("RunTag"), seat)}
    return sets


def publish(config: dict, settings: dict, path: Path | None = None) -> Path:
    return workshop.write_settings(seat_sets(config, settings), config.get("RunTag"),
                                   settings_db() if path is None else Path(path))
