#!/usr/bin/env python3
"""Steam Workshop packages for Civilization VI. The default is CIVVIS AI fix.

CIVVIS AI fix runs entirely inside Civ VI. Its build translates and replays
the deployment planner in Lua. A subscriber needs only the files in content/.

The separate --companion build is for the desktop Hot Seat controller:

`install.py` writes the mod into the game's own `DLC` folder for each run, with
that run's settings at the top of every script. That needs macOS's App
Management permission (the folder is inside the signed `Civ6.app`), breaks the
app's seal until uninstall, and resets the player's mod groups (`Mods.sqlite`).
A subscribed Workshop item needs none of that: Steam puts it in its own folder
and the game loads it from there (`civ6_env.macos_workshop_dir`, measured
2026-11-29). But an item is the same files for everybody and never changes
under a player, so it cannot carry a run's settings.

So this build carries none. Each script starts with `workshop_loader.lua`, which
reads its settings when it loads, from a small database at a fixed path
(`shared_db`) that the harness writes before the game starts (`publish`): one
set of rows per seat, each exactly what `install.py` would have baked into that
seat's script. Everything else is the person-facing install as it stands
(`civ6_hotseat.py --manual-lobby`): an agent context for each of seats 1-5 (and
seat 0 for check games' stand-in), the
cover, the hand-over screen, no FrontEnd block, every script dormant outside a
hot seat game and quiet unless its harness is live.

Not in this build yet: the see-through wait (`--see-through`, a gameplay script
of its own), the Quick Deals wrapper (it names Quick Deals as a dependency) and
the front-lobby hook (#6226). A run that asks for those still installs to DLC.

    python3 tools/civ6_control/workshop.py build OUT_DIR
    python3 tools/civ6_control/workshop.py publish RUN_DIR/config.json
    python3 tools/civ6_control/workshop.py vdf OUT_DIR [--item ID]   # for workshop_upload.py or steamcmd
    python3 tools/civ6_control/workshop.py check-subscription [--item ID]
    python3 tools/civ6_control/workshop.py build OUT_DIR --companion
    python3 tools/civ6_control/workshop.py sideload | unsideload     # companion only
"""

from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import sqlite3
import sys
from contextlib import closing
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ6_env as env  # noqa: E402
from civ6_control import install  # noqa: E402

LOADER = Path(__file__).resolve().parent / "workshop_loader.lua"
#: Not the DLC install's id (4d2c8b16-...): both may sit on one machine, and the
#: game would treat two folders with one id as one mod.
MOD_ID = "97b8710f-3812-446d-b95c-c4dbb8543746"
MOD_TITLE = "CIVVIS"
MOD_TEASER = "Play hot seat against CIVVIS AI players."
MOD_DESCRIPTION = (
    "Adds CIVVIS AI players to Hot Seat games. Needs the free CIVVIS app running "
    "beside the game (civvis.ai): without it this mod does nothing, in any game. "
    "Single player and multiplayer games are left exactly as Civ VI ships them.")
#: Seats with an agent context: the person-facing install's (`MANUAL_SEATS` in
#: tools/civ6_hotseat.py; test_civ6_workshop.py holds the two together).
SEATS = (1, 2, 3, 4, 5)
#: Every seat with an agent context: SEATS, and the person's seat 0 for the
#: project's check games, whose stand-in plays it (`--auto-human gated`,
#: `HotseatStubSeats`). In a person's game no rows are written for seat 0, so
#: that context has no run and stays quiet.
CONTEXT_SEATS = (0,) + SEATS
#: Where the harness leaves the settings, one path per system; the loader tries
#: each in turn and reads the first that has rows. Forward slashes on Windows
#: too: the mod's SQL strips backslashes (`sqlSafe`). The Windows path is
#: UNMEASURED (no Windows machine with the game).
SHARED_DB = {"darwin": "/Users/Shared/CIVVIS/civvis-config.sqlite",
             "win32": "C:/Users/Public/CIVVIS/civvis-config.sqlite"}
#: Never in this build: the agent's single-seat context. Each seat has its own.
UNSHIPPED = ("CivvisControlAgent.xml", "CivvisControlAgent.lua")
#: The rows for scripts that are not a seat's agent (the HUD, the closer, the cover).
BASE_SEAT = -1

SCHEMA = ("CREATE TABLE IF NOT EXISTS config (seat INTEGER NOT NULL, key TEXT NOT NULL, "
          "ord INTEGER NOT NULL, sub TEXT NOT NULL, subkind TEXT NOT NULL, kind TEXT NOT NULL, "
          "value TEXT NOT NULL)")
META = "CREATE TABLE IF NOT EXISTS meta (key TEXT PRIMARY KEY, value TEXT)"


def shared_db() -> Path:
    return Path(SHARED_DB["win32" if env.on_windows() else "darwin"])


# ------------------------------------------------------------------ settings


def _scalar(value) -> tuple[str, str] | None:
    """(kind, text) as the loader reads it back (`CivvisStatic.scalar`); None
    for nil, which the loader cannot be told apart from a missing key anyway."""
    if value is None:
        return None
    if isinstance(value, bool):
        return "b", "true" if value else "false"
    if isinstance(value, (int, float)):
        return "n", repr(value)
    if isinstance(value, str):
        return "s", value
    raise TypeError(f"not a scalar: {type(value).__name__}")


def rows_for(config: dict, seat: int) -> list[tuple]:
    """The settings as rows (seat, key, ord, sub, subkind, kind, value).

    Tables one level deep, as `install.lua_value` writes them: a list is
    numbered from 1 (`subkind` "i"), a dict keyed by its string keys ("s"). A
    `t` row makes an empty table exist; nil values are left out, as `nil` in
    a Lua table constructor is.
    """
    rows = []
    for key in sorted(config):
        value = config[key]
        if isinstance(value, (list, tuple, dict)):
            rows.append((seat, key, 0, "", "", "t", ""))
            items = (value.items() if isinstance(value, dict)
                     else ((i + 1, v) for i, v in enumerate(value)))
            for ord_, (sub, item) in enumerate(items, start=1):
                if isinstance(item, (list, tuple, dict)):
                    raise TypeError(f"{key}: a table inside a table is not read back")
                if isinstance(sub, bool) or not isinstance(sub, (int, str)):
                    raise TypeError(f"{key}: key {sub!r} is not a string or list index")
                scalar = _scalar(item)
                if scalar is not None:
                    subkind = "i" if isinstance(sub, int) else "s"
                    rows.append((seat, key, ord_, str(sub), subkind) + scalar)
        else:
            scalar = _scalar(value)
            if scalar is not None:
                rows.append((seat, key, 0, "", "") + scalar)
    return rows


def seat_configs(config: dict) -> dict[int, dict]:
    """Each script's settings: the base set, and each agent seat's
    (`install.hotseat_seat_config`), as the DLC install bakes them."""
    sets = {BASE_SEAT: dict(config)}
    for seat in install.hotseat_agent_seats(config):
        if seat in CONTEXT_SEATS:
            sets[seat] = install.hotseat_seat_config(config, seat)
    return sets


def unsupported(config: dict) -> list[str]:
    """What this build cannot play of `config`: such a run installs to DLC."""
    why = []
    if not config.get("RequireHarness"):
        why.append("it plays only a harness's person-facing table (RequireHarness)")
    extra = [s for s in install.hotseat_agent_seats(config) if s not in CONTEXT_SEATS]
    if extra:
        why.append(f"it has agent contexts for seats {list(CONTEXT_SEATS)} only, not {extra}")
    if install.hotseat_see_through_wanted(config):
        why.append("it has no see-through wait")
    return why


def publish(config: dict, path: Path | None = None) -> Path:
    """Write `config` where the build's scripts read it, replacing any older run's.

    Rewritten in place, never deleted: a game that is up may still hold the
    file attached for a moment (each script DETACHes after reading).
    """
    why = unsupported(config)
    if why:
        raise SystemExit("the Workshop build cannot play this run: " + "; ".join(why))
    path = shared_db() if path is None else Path(path)
    return write_settings(seat_configs(config), config.get("RunTag"), path)


def write_settings(sets: dict[int, dict], run: str | None, path: Path) -> Path:
    """Leave each script its settings (`sets`, by seat) where its loader reads them."""
    path.parent.mkdir(parents=True, exist_ok=True)
    try:
        # Every account on the Mac plays from the same file.
        os.chmod(path.parent, 0o777)
    except OSError:
        pass
    rows = [row for seat, cfg in sorted(sets.items()) for row in rows_for(cfg, seat)]
    with closing(sqlite3.connect(str(path), timeout=5.0)) as db, db:
        db.execute(SCHEMA)
        db.execute(META)
        db.execute("DELETE FROM config")
        db.executemany("INSERT INTO config VALUES (?, ?, ?, ?, ?, ?, ?)", rows)
        db.execute("INSERT OR REPLACE INTO meta VALUES ('run', ?)", (str(run),))
    try:
        os.chmod(path, 0o666)
    except OSError:
        pass
    return path


def withdraw(path: Path | None = None) -> bool:
    """Leave the build nothing to play (a run that installs to DLC instead)."""
    path = shared_db() if path is None else Path(path)
    if not path.is_file():
        return False
    with closing(sqlite3.connect(str(path), timeout=5.0)) as db, db:
        db.execute(SCHEMA)
        db.execute(META)
        db.execute("DELETE FROM config")
        db.execute("DELETE FROM meta")
    return True


# ---------------------------------------------------------------------- build


def loader(seat: int | None, databases: dict[str, str] = SHARED_DB) -> str:
    """The loader as it heads one script: its seat (None: not an agent) and the
    paths it tries."""
    paths = ", ".join(install.lua_value(p) for p in databases.values())
    head = (f"CivvisStatic = {{ seat = {install.lua_value(seat)}, paths = {{ {paths} }} }};\n")
    return head + install.installed_lua(LOADER.read_text(encoding="utf-8"))


def workshop_modinfo(text: str) -> str:
    """The person-facing modinfo (`install.person_facing_modinfo`), seat agents
    1-5 and the cover, under this build's own id and a player's description."""
    text = install.hotseat_modinfo(text, list(CONTEXT_SEATS), cover=True, see_through=False)
    text = install.person_facing_modinfo(text)
    # The single-seat agent is listed (unreferenced) in the DLC install; here it
    # would be a script with no seat, so it is not shipped at all.
    for name in UNSHIPPED:
        text, found = re.subn(rf"\t*<File>{re.escape(name)}</File>\n", "", text)
        if found != 1:
            raise SystemExit(f"CivvisControl.modinfo does not list {name} once")
    text, ids = re.subn(r'<Mod id="[0-9a-fA-F-]+" version="\d+">', f'<Mod id="{MOD_ID}" version="1">',
                        text, count=1)
    if ids != 1:
        raise SystemExit("CivvisControl.modinfo has no Mod id to replace")
    for tag, value in (("Name", MOD_TITLE), ("Teaser", MOD_TEASER), ("Description", MOD_DESCRIPTION)):
        text, found = re.subn(rf"<{tag}>.*?</{tag}>", f"<{tag}>{value}</{tag}>", text, count=1,
                              flags=re.S)
        if found != 1:
            raise SystemExit(f"CivvisControl.modinfo has no <{tag}>")
    return text


def build(target: Path) -> Path:
    """Write the desktop companion into `target` (emptied first)."""
    target = Path(target)
    if target.exists():
        shutil.rmtree(target)
    target.mkdir(parents=True)
    # The watch (`--watch`) is a harness game's only, never this person-facing build's.
    skip = {install.QUICK_DEALS_COMPAT, install.QUICK_DEALS_TERMS, install.HOTSEAT_OBSERVER,
            install.HOTSEAT_VIEW, install.HOTSEAT_WATCH, install.HOTSEAT_PERSON_BOARD,
            # Single Player's (`civ6_control/solo.py`).
            *install.SOLO_FILES}
    base = loader(None)
    for src in sorted(install.MOD_SOURCE.iterdir()):
        if (src.name.endswith("_test.lua") or src.stem in skip or src.name in UNSHIPPED
                or not src.is_file()):
            continue
        if src.name in install.SCRIPTS or src.name == f"{install.HOTSEAT_COVER}.lua":
            install._write_script(target / src.name,
                                  base + install.installed_lua(src.read_text(encoding="utf-8")))
        else:
            shutil.copy2(src, target / src.name)
    agent = install.installed_lua((install.MOD_SOURCE / "CivvisControlAgent.lua").read_text(encoding="utf-8"))
    context = (install.MOD_SOURCE / "CivvisControlAgent.xml").read_text(encoding="utf-8")
    for seat in CONTEXT_SEATS:
        name = install.HOTSEAT_AGENT.format(seat=seat)
        install._write_script(target / f"{name}.lua", loader(seat) + agent)
        (target / f"{name}.xml").write_text(context, encoding="utf-8")
    modinfo = target / f"{install.MOD_NAME}.modinfo"
    modinfo.write_text(workshop_modinfo((install.MOD_SOURCE / f"{install.MOD_NAME}.modinfo")
                                        .read_text(encoding="utf-8")), encoding="utf-8")
    return target


def subscribed() -> Path | None:
    """The folder of a subscribed copy of this build, if Steam has one here."""
    root = env.macos_workshop_dir() if not env.on_windows() else None
    if root is None or not root.is_dir():
        return None
    for modinfo in root.glob(f"*/{install.MOD_NAME}.modinfo"):
        try:
            if MOD_ID in modinfo.read_text(encoding="utf-8", errors="replace")[:4000]:
                return modinfo.parent
        except OSError:
            continue
    return None


#: The build copied into the game's DLC folder (`sideload`): for a copy of the
#: game that has no Steam Workshop (Epic), and for the project's own check
#: games before an item exists. Its own folder, never the DLC install's.
SIDELOAD_NAME = "CivvisWorkshop"


def sideload_dir() -> Path:
    return env.assets_dir() / "DLC" / SIDELOAD_NAME


def _is_ours(folder: Path) -> bool:
    try:
        text = (folder / f"{install.MOD_NAME}.modinfo").read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    return MOD_ID in text[:4000]


def copy_in_use() -> Path | None:
    """The Workshop build the game will load, if it has one: subscribed, or
    sideloaded into DLC. With one, a person-facing run publishes its settings
    (`publish`) and installs nothing."""
    found = subscribed()
    if found is not None:
        return found
    try:
        folder = sideload_dir()
    except SystemExit:
        return None
    return folder if _is_ours(folder) else None


def sideload() -> Path:
    """Copy the build into the game's DLC folder (macOS's App Management, as
    for the DLC install), and drop the modding index so the next launch sees it."""
    import tempfile  # noqa: PLC0415
    target = sideload_dir()
    staging = Path(tempfile.mkdtemp(prefix="civvis-workshop-"))
    try:
        build(staging / SIDELOAD_NAME)
        try:
            if target.exists():
                shutil.rmtree(target)
            shutil.copytree(staging / SIDELOAD_NAME, target)
        except PermissionError:
            install._finder_replace(staging / SIDELOAD_NAME, target)
    finally:
        shutil.rmtree(staging, ignore_errors=True)
    install._drop_mod_index()
    return target


def unsideload() -> bool:
    target = sideload_dir()
    if not target.is_dir():
        return False
    try:
        shutil.rmtree(target)
    except PermissionError:
        install._finder_delete(target)
    install._drop_mod_index()
    return True


# ------------------------------------------------------------------ publishing


def build_item(target: Path, *, companion: bool = False) -> Path:
    """Build what a subscriber receives. Keep the desktop app's build() API."""
    if companion:
        if target.exists() and any(target.iterdir()) and not _is_ours(target):
            raise ValueError(f"Use an empty folder or a CIVVIS companion build: {target}")
        return build(target)
    from civ6_control import rivals
    return rivals.build(target, subscriber=True)


def _check_target(item: str, standalone: bool, public_beta: bool) -> None:
    from civ6_control import rivals
    if not re.fullmatch(r"0|[1-9][0-9]{0,19}", item) or int(item) >= 2**64:
        raise ValueError("--item must be a numeric Workshop id without leading zeroes")
    if public_beta and (item != rivals.PUBLIC_ITEM or not standalone):
        raise ValueError(f"--public-beta requires the standalone AI fix build and --item {rivals.PUBLIC_ITEM}")
    if item == rivals.PUBLIC_ITEM and not public_beta:
        raise ValueError("use --public-beta for the live AI fix item to preserve public visibility")


def vdf(content: Path, item: str = "0", preview: Path | None = None, note: str = "",
        *, public_beta: bool = False) -> str:
    """A `steamcmd +workshop_build_item` description of the build at `content`.

    `item` "0" makes a new Workshop item (Steam prints its id: keep it, and
    pass it next time so the same item is updated). Only an explicit update
    of the existing public beta can set public visibility.
    """
    title, description = MOD_TITLE, MOD_DESCRIPTION
    standalone = (Path(content) / "CivvisRivals.modinfo").is_file()
    _check_target(item, standalone, public_beta)
    if standalone:
        from civ6_control import rivals
        title = rivals.NAME
        description = rivals.PUBLIC_DESCRIPTION if public_beta else rivals.DESCRIPTION

    def q(text: str) -> str:
        return '"' + str(text).replace("\\", "\\\\").replace('"', '\\"') + '"'
    lines = ['"workshopitem"', "{",
             f'\t"appid"\t\t{q(env.STEAM_APP_ID)}',
             f'\t"publishedfileid"\t{q(item)}',
             f'\t"contentfolder"\t{q(Path(content).resolve())}',
             f'\t"visibility"\t{q(0 if public_beta else 2)}',
             f'\t"title"\t\t{q(title)}',
             f'\t"description"\t{q(description)}',
             f'\t"changenote"\t{q(note)}']
    if preview is not None:
        lines.insert(4, f'\t"previewfile"\t{q(Path(preview).resolve())}')
    return "\n".join(lines + ["}", ""])


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    sub = ap.add_subparsers(dest="cmd", required=True)
    b = sub.add_parser("build", help="write the Workshop build into a folder")
    b.add_argument("out", type=Path)
    p = sub.add_parser("publish", help="write a run's config.json where the build reads it")
    p.add_argument("config", type=Path)
    p.add_argument("--db", type=Path, default=None)
    v = sub.add_parser("vdf", help="build into a folder and write the steamcmd item file beside it")
    v.add_argument("out", type=Path)
    v.add_argument("--item", default="0", help="the Workshop item id to update (0: a new item)")
    v.add_argument("--public-beta", action="store_true",
                   help="update the live AI fix item in place, omitting the cover unless --preview is given")
    v.add_argument("--preview", type=Path, default=None)
    v.add_argument("--note", default="")
    for package in (b, v):
        package.add_argument("--companion", action="store_true",
                             help="package the separate desktop Hot Seat bridge instead of AI fix")
    check = sub.add_parser("verify", help="check the AI fix payload and optionally replay SQL or check game logs")
    check.add_argument("content", type=Path)
    check.add_argument("--cache", type=Path, help="Civ VI Cache folder with both debug databases")
    check.add_argument("--logs", type=Path, help="Civ VI Logs folder from a game with this item")
    check.add_argument("--play", action="store_true",
                       help="play the build through whole games of each ruleset outside the game (needs lupa)")
    check.add_argument("--after", type=Path, metavar="BUILD",
                       help="with --play: continue games that were saved with this older build")
    check.add_argument("--same", type=Path, metavar="BUILD",
                       help="play every game with this build too, and stop at an order they do not share (needs lupa)")
    check.add_argument("--jobs", type=int, help="maximum parallel games with --play or --same (default half the CPUs)")
    live = sub.add_parser("check-subscription", help="verify the AI fix item Civ VI loaded from Steam")
    live.add_argument("--logs", type=Path, help="Civ VI Logs folder (default: this game's Logs folder)")
    live.add_argument("--item", help="require this Workshop item ID")
    for checker in (check, live):
        checker.add_argument("--expect-ai", choices=("civvis", "firaxis", "split"), default="civvis",
                             help="check the log for all CIVVIS, all original or alternating opponents")
    sub.add_parser("where", help="the settings file and any copy the game will load")
    sub.add_parser("sideload", help="copy the build into the game's DLC folder (no Workshop)")
    sub.add_parser("unsideload", help="remove a sideloaded copy")
    args = ap.parse_args(argv)
    if args.cmd == "build":
        print(build_item(args.out, companion=args.companion))
    elif args.cmd == "verify":
        from civ6_control.rivals.verify import verify
        if args.expect_ai != "civvis" and not args.logs:
            ap.error("verify --expect-ai needs --logs")
        if args.after and not args.play:
            ap.error("verify --after needs --play")
        if args.jobs is not None and (args.jobs < 1 or not (args.play or args.same)):
            ap.error("verify --jobs needs a positive count and --play or --same")
        print(json.dumps(verify(args.content, args.cache, args.logs, expect_ai=args.expect_ai, play=args.play,
                                after=args.after, same=args.same, workers=args.jobs), indent=2))
    elif args.cmd == "check-subscription":
        from civ6_control.rivals.verify import subscription
        try:
            result = subscription(args.logs or env.logs_dir(), args.item, expect_ai=args.expect_ai)
        except (OSError, ValueError) as error:
            print(f"AI fix subscription unconfirmed. {error}", file=sys.stderr)
            return 1
        print(json.dumps(result, indent=2))
    elif args.cmd == "publish":
        print(publish(json.loads(args.config.read_text(encoding="utf-8")), args.db))
    elif args.cmd == "vdf":
        try:
            _check_target(args.item, not args.companion, args.public_beta)
        except ValueError as error:
            ap.error(str(error))
        if args.preview is None and not args.companion and not args.public_beta:
            from civ6_control import rivals
            args.preview = rivals.SOURCE / "preview.jpg"
        if args.preview and (not args.preview.is_file() or args.preview.stat().st_size >= 1024 * 1024):
            ap.error("preview must be a file smaller than 1 MiB")
        content = build_item(args.out / "content", companion=args.companion)
        if args.preview and not args.companion:
            preview = args.out / ("preview" + args.preview.suffix.lower())
            if preview.is_symlink():
                ap.error("the release preview cannot be a symlink")
            if args.preview.resolve() != preview.resolve():
                shutil.copyfile(args.preview, preview)
            args.preview = preview
        item = args.out / "workshop_item.vdf"
        if item.is_symlink():
            ap.error("the Workshop item file cannot be a symlink")
        item.write_text(vdf(content, args.item, args.preview, args.note, public_beta=args.public_beta),
                        encoding="utf-8")
        print(item)
        if args.public_beta:
            print(f'compare with civvis.ai: python3 tools/civ6_control/workshop_upload.py site "{args.out}"')
            print(f'check Steam: python3 tools/civ6_control/workshop_upload.py check "{args.out}"')
        else:
            print(f'steamcmd +login STEAM_ACCOUNT +workshop_build_item "{item.resolve()}" +quit')
    elif args.cmd == "sideload":
        print(sideload())
    elif args.cmd == "unsideload":
        print("removed" if unsideload() else "none was there")
    else:
        print(json.dumps({"settings": str(shared_db()), "subscribed": str(subscribed() or ""),
                          "in_use": str(copy_in_use() or "")}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
