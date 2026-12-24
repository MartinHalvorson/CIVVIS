"""Start the CIVVIS engine by itself whenever Civilization VI starts, on a Mac.

On Windows a mod can do that (docs/CIV6_ENGINE_ITEM.md). The Mac build loads no library a
mod names, so here macOS does it: a launch agent of the person's own account that starts
`civvis-hotseat single-player --from-game` when the game makes its log files anew, a second
after it starts. The program ends with the game, and at once if no game runs.

    civvis-hotseat with-civ on | off | status

The switch is in the CIVVIS window too, under Single Player. macOS says that CIVVIS can now
run in the background, and lists it under Login Items, where it can also be turned off."""
from __future__ import annotations

import os
import plistlib
import subprocess
import sys
from pathlib import Path

LABEL = "ai.civvis.with-civ"


class NotHere(Exception):
    """Why it cannot be turned on, for a person."""


def agent() -> Path:
    return Path.home() / "Library/LaunchAgents" / f"{LABEL}.plist"


def available() -> bool:
    return sys.platform == "darwin" and bool(getattr(sys, "frozen", False))


def is_on() -> bool:
    """On for this copy of CIVVIS: one that was moved or thrown away starts nothing."""
    try:
        with agent().open("rb") as file:
            return plistlib.load(file)["ProgramArguments"][0] == sys.executable
    except (OSError, ValueError, KeyError, IndexError):
        return False


def description(program: str, logs: Path) -> dict:
    return {
        "Label": LABEL,
        "ProgramArguments": [program, "single-player", "--from-game"],
        # The game deletes and makes its logs as it starts; launchd sees the folder change.
        "WatchPaths": [str(logs)],
        "LimitLoadToSessionType": "Aqua",
        # As fast as a program the person started: launchd slows any other kind.
        "ProcessType": "Interactive",
        "AssociatedBundleIdentifiers": ["ai.civvis.hotseat"],
    }


def launchctl(*what: str) -> subprocess.CompletedProcess:
    return subprocess.run(["/bin/launchctl", *what], capture_output=True, text=True, timeout=20)


def turn_on(logs: Path, program: str | None = None) -> None:
    program = program or sys.executable
    if "/AppTranslocation/" in program or program.startswith("/Volumes/"):
        # macOS runs a download from a place of its own until it is moved, and forgets it.
        raise NotHere("Move CIVVIS to your Applications folder first, and open it from there.")
    if not logs.is_dir():
        raise NotHere("Start Civilization VI once first: CIVVIS watches the files it makes then.")
    turn_off()
    agent().parent.mkdir(parents=True, exist_ok=True)
    agent().write_bytes(plistlib.dumps(description(program, logs)))
    done = launchctl("bootstrap", f"gui/{os.getuid()}", str(agent()))
    if done.returncode != 0:
        agent().unlink(missing_ok=True)
        raise NotHere(f"macOS did not take it: {(done.stderr or done.stdout).strip() or done.returncode}")


def turn_off() -> None:
    """Also ends an engine it started; Civ VI then plays its computer players itself."""
    if agent().is_file():
        launchctl("bootout", f"gui/{os.getuid()}/{LABEL}")
        agent().unlink(missing_ok=True)


def main(argv: list[str]) -> int:
    what = argv[0] if argv else "status"
    if what not in ("on", "off", "status") or len(argv) > 1:
        print("civvis-hotseat with-civ on | off | status")
        return 2
    if not available():
        print("Only the CIVVIS app for Mac can do this. On Windows, open CIVVIS beside the game.")
        return 2
    try:
        if what == "on":
            os.environ["CIVVIS_SCREEN_FREE"] = "1"  # as `civvis-hotseat single-player`
            import civ6_solo  # noqa: PLC0415 - the window asks this module only `is_on`
            turn_on(civ6_solo.env.logs_dir())
            # The game reads its mods as it starts: in place now, they are there next time.
            civ6_solo.mod_in_place(lambda _line: None)
        elif what == "off":
            turn_off()
    except (NotHere, OSError, subprocess.SubprocessError) as why:
        print(why)
        return 1
    print("CIVVIS starts by itself with Civilization VI." if is_on()
          else "CIVVIS plays when you open it and press Play.")
    return 0
