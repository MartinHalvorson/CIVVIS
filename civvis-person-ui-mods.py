#!/usr/bin/env python3
"""The person's own interface mods, for a Civ VI game a person plays on this Mac.

Why this exists (measured 2026-12-12): the nine interface mods are subscribed
by Steam account 292380914, and Steam here has been signed in as 806560794
since 2026-09-10, an account with no Civ VI subscriptions. The game therefore
logs `Subscription Service - Detected 0 subscriptions` and loads none of them,
although their files are still in Steam's Workshop folder.

`stage` copies them into the one user `Mods` folder this build scans at launch
(`civ6_env.scanned_user_mods_dir`). None has `EnabledByDefault`, and a mod
without it comes up switched on (Mods.sqlite: every such mod has
`ModGroupItems.Disabled = 0`). All are `AffectsSavedGames 0`, so a game saved
without them loads with them. They are read at the game's NEXT start.

⚠ `unstage` before the unattended lanes play again: every game since
2026-09-10 was played without these mods, and a game started with them staged
loads them too.

    python3 ~/civvis-person-ui-mods.py stage | unstage | status
"""

from __future__ import annotations

import shutil
import sys
from pathlib import Path

SUPPORT = Path.home() / "Library" / "Application Support"
WORKSHOP = SUPPORT / "Steam" / "steamapps" / "workshop" / "content" / "289070"
MODS = SUPPORT / "Sid Meier's Civilization VI" / "Sid Meier's Civilization VI" / "Mods"
PREFIX = "PersonUI_"
#: Workshop item -> folder name. Enhanced Mod Manager (1601259406) is left out:
#: it only changes the main menu's Additional Content screen, and the harness
#: drives the main menu.
ITEMS = {
    "2460661464": "QuickDeals",
    "2428969051": "DetailedMapTacks",
    "2266952591": "ExtendedPolicyCards",   # needs Better Report Screen
    "1312585482": "BetterReportScreen",
    "871712879": "MoreLenses",
    "873246701": "BetterTradeScreen",
    "939149009": "SukritactSimpleUI",
    "1338427539": "WASDCameraPanning",
}


def staged() -> list[Path]:
    return sorted(p for p in MODS.glob(PREFIX + "*") if p.is_dir())


def stage() -> int:
    missing = [item for item in ITEMS if not any((WORKSHOP / item).glob("*.modinfo"))]
    if missing:
        print("not in Steam's Workshop folder: " + ", ".join(missing), file=sys.stderr)
        return 1
    MODS.mkdir(parents=True, exist_ok=True)
    for item, name in ITEMS.items():
        target = MODS / (PREFIX + name)
        if target.exists():
            shutil.rmtree(target)
        shutil.copytree(WORKSHOP / item, target, ignore=shutil.ignore_patterns(".git*"))
        print(f"staged {target.name}")
    return 0


def unstage() -> int:
    for folder in staged():
        shutil.rmtree(folder)
        print(f"removed {folder.name}")
    return 0


def status() -> int:
    found = staged()
    print(f"{len(found)} of {len(ITEMS)} staged in {MODS}")
    for folder in found:
        print(f"  {folder.name}")
    return 0


if __name__ == "__main__":
    action = sys.argv[1] if len(sys.argv) == 2 else ""
    run = {"stage": stage, "unstage": unstage, "status": status}.get(action)
    if run is None:
        print(__doc__.strip().splitlines()[-1].strip(), file=sys.stderr)
        raise SystemExit(2)
    raise SystemExit(run())
