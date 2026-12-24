#!/usr/bin/env python3
"""The CIVVIS Engine item: the full engine as a Civ VI mod for Windows, with no app to open
(docs/CIV6_ENGINE_ITEM.md).

    python tools/engine_item.py --bundle <unpacked civvis-hotseat> --out target/engine-item

builds `CivvisEngine/`: the library Civ VI loads as its game core (tools/engine_item/
gamecore.rs, which starts the program and hands everything through to the game's own
library), the row that names it, and the program itself from the companion download.

    ... --rehearse      play it on this Windows computer with a stand-in for the game
    ... --archive       and pack it, to put into a Mods folder

The library is x86-64 because Civ VI for Windows is, on ARM computers too."""
from __future__ import annotations

import argparse
import json
import os
import re
import shutil
import subprocess
import sys
import tempfile
import time
from pathlib import Path

HERE = Path(__file__).resolve().parent
PARTS = HERE / "engine_item"
FOLDER = "CivvisEngine"
LIBRARY = Path("Binaries/Win64/CivvisGameCore_FinalRelease.dll")
PROGRAM = Path("App/civvis-hotseat/civvis-hotseat.exe")
ORIGINAL = Path("DLC/Expansion2/Binaries/Win64/GameCore_XP2_FinalRelease.dll")
GAME = Path("Base/Binaries/Win64Steam/CivilizationVI.exe")
TARGET = "x86_64-pc-windows-msvc"


def rustc(source: str, out: Path, *more: str) -> None:
    out.parent.mkdir(parents=True, exist_ok=True)
    # Its own C runtime inside: a player's computer need not have one installed.
    subprocess.run(["rustc", "--edition", "2021", "-O", "--target", TARGET, "-C", "target-feature=+crt-static",
                    "--check-cfg", "cfg(core)", *more, "-o", str(out), str(PARTS / source)], check=True)


def build(bundle: Path, out: Path) -> Path:
    """The item's folder, from the unpacked companion download."""
    if not (bundle / PROGRAM.name).is_file():
        raise SystemExit(f"{bundle} is not an unpacked Windows bundle: no {PROGRAM.name}")
    item = out / FOLDER
    shutil.rmtree(item, ignore_errors=True)
    item.mkdir(parents=True)
    for name in ("CivvisEngine.modinfo", "CivvisEngine.sql"):
        shutil.copy2(PARTS / name, item / name)
    rustc("gamecore.rs", item / LIBRARY, "--crate-type", "cdylib", "-C", "panic=unwind")
    for beside in (item / LIBRARY).parent.iterdir():
        if beside.name != LIBRARY.name:  # the linker's own notes
            beside.unlink()
    shutil.copytree(bundle, (item / PROGRAM).parent)
    only_one_mod(item)
    missing = [name for name in listed(item) if not (item / name).is_file()]
    if missing:
        raise SystemExit(f"the item lists what it does not have: {', '.join(missing)}")
    return item


def only_one_mod(item: Path) -> None:
    """Civ VI takes a `.modinfo` at any depth of a mod's folder for a mod of its own, and
    loads it. The program carries the Hot Seat one, which Single Player does not use: with
    it Civ VI crashed as the game started (five of five on a Mac, 2026-12-24; none of eleven without)."""
    for inner in item.rglob("*"):
        if inner.suffix.lower() == ".modinfo" and inner.parent != item:
            inner.unlink()


def listed(item: Path) -> list[str]:
    """What the item's `Files` names."""
    text = (item / "CivvisEngine.modinfo").read_text(encoding="utf-8")
    files = text[text.index("<Files>"):text.index("</Files>")]
    return re.findall(r"<File>([^<]+)</File>", files)


def phase(runs: Path) -> str | None:
    """What the program says of itself, from the newest run's folder."""
    for status in sorted(runs.glob("single-*/single-player.json"), reverse=True):
        try:
            return json.loads(status.read_text(encoding="utf-8")).get("phase")
        except (OSError, ValueError):
            return None
    return None


def rehearse(item: Path, seconds: int = 45) -> None:
    """Two games of a stand-in with the item's library, `seconds` each: the calls arrive at
    the game's own library and it is let go of between games, the program starts with the
    first game and is there for the second, and it ends when the game is closed."""
    root = Path(tempfile.mkdtemp(prefix="civvis-engine-item-"))
    game, runs, log = root / "game" / GAME, root / "runs", root / "stand-in.log"
    rustc("stand_in.rs", root / "game" / ORIGINAL, "--cfg", "core", "--crate-type", "cdylib")
    rustc("stand_in.rs", game)
    (root / "user").mkdir()
    # The folders `civvis-hotseat selfcheck` moves, so that nothing of this computer is used.
    surroundings = dict(os.environ, CIVVIS_STAND_IN_LOG=str(log), CIV6_INSTALL=str(root / "game"),
                        CIV6_USER_DIR=str(root / "user"), CIVVIS_GAME_LOCK_DIR=str(root / "game.lock"),
                        CIVVIS_OPERATOR_HALT_FILE=str(root / "operator-halt.json"), CIVVIS_HOTSEAT_RUNS=str(runs),
                        CIVVIS_PLAYER_MODS_DIR=str(root / "player-mods"), LOCALAPPDATA=str(root / "local"),
                        CIVVIS_SOLO_SETTINGS=str(root / "single-player" / "settings.sqlite"))
    surroundings.pop("CIV6_DIR", None)
    began = time.monotonic()
    playing = subprocess.Popen([str(game), str(item / LIBRARY), str(seconds)], env=surroundings)
    seen: list[tuple[float, str | None]] = [(0.0, None)]
    try:
        while time.monotonic() - began < 2 * seconds + 60:
            now = phase(runs)
            if now != seen[-1][1]:
                seen.append((round(time.monotonic() - began, 1), now))
            if playing.poll() is not None and now == "ended":
                break
            time.sleep(0.2)
    finally:
        if playing.poll() is None:
            playing.kill()
    said = log.read_text(encoding="utf-8").splitlines() if log.is_file() else []
    own = root / "local" / "CIVVIS" / "engine-item.log"
    print("the program:", ", ".join(f"{what} at {at} s" for at, what in seen[1:]) or "never came")
    print("the stand-ins:", *said, sep="\n  ")
    print("the library:", own.read_text(encoding="utf-8") if own.is_file() else "said nothing")
    wanted = [line for number in (1, 2) for line in (
        "core: context 1 made", f"game {number}: context 0x1001, session 0x123456789abcdef",
        "core: context 1 given back", "core: let go", f"game {number}: over")]
    problems = [] if said == wanted else ["the calls did not pass through as they should"]
    if playing.returncode != 0:
        problems.append(f"the stand-in game ended with {playing.returncode}")
    phases = [what for _at, what in seen[1:]]
    if not phases or phases[0] not in ("ready", "restart"):
        problems.append("the program did not come")
    elif seen[1][0] > seconds:
        problems.append("the program came after the first game")
    if phases[-1:] != ["ended"]:
        problems.append("the program outlived the game")
    if problems:
        raise SystemExit("REHEARSAL FAILED: " + "; ".join(problems))
    print(f"rehearsal passed: the engine was there {seen[1][0]} s after the game asked for its core")
    shutil.rmtree(root, ignore_errors=True)


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    ap.add_argument("--bundle", type=Path, required=True, help="the unpacked Windows companion download")
    ap.add_argument("--out", type=Path, default=Path("target/engine-item"))
    ap.add_argument("--rehearse", action="store_true")
    ap.add_argument("--archive", action="store_true")
    args = ap.parse_args(argv)
    item = build(args.bundle.resolve(), args.out.resolve())
    size = sum(path.stat().st_size for path in item.rglob("*") if path.is_file())
    print(f"{item}: {size / 1e6:.0f} MB")
    if args.rehearse:
        if sys.platform != "win32":
            raise SystemExit("the rehearsal needs Windows")
        rehearse(item)
    if args.archive:
        print(shutil.make_archive(str(item.parent / "civvis-engine-windows"), "zip", item.parent, FOLDER))
    return 0


if __name__ == "__main__":
    sys.exit(main())
