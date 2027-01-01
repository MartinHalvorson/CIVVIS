#!/usr/bin/env python3
"""The hotseat companion as one program: the window, the harness, its workers, a doctor, a self-check.

    civvis-hotseat                    the download, opened with no options: the window with
                                      one Play button (tools/civvis_play_app.py)
    civvis-hotseat app [--smoke]      that window, from a terminal or a checkout
    civvis-hotseat [options]          play: tools/civ6_hotseat.py (--help lists every option)
    civvis-hotseat doctor [--json]    what this computer has: the game, its folders, the
                                      control mod, the game process, this bundle
    civvis-hotseat selfcheck          prove the bundle with no game running: install the
                                      mod into a scratch tree, relay a recorded board through
                                      a scratch Automation.log, and have all the Workshop
                                      strategies answer it into SQLite
    civvis-hotseat single-player      play the computer rivals of the ordinary Single Player
                                      games you start in Civ VI (tools/civ6_solo.py)
    civvis-hotseat with-civ [on|off]  on a Mac: do that by itself whenever Civ VI starts
                                      (tools/start_with_civ.py)
    civvis-hotseat mods [status|fetch] show or fetch the 7 standard UI mods and BBS
    civvis-hotseat uninstall          remove the control mod from the game (Civ VI closed)
    civvis-hotseat civ6_brain.py ...  (internal) one CIVVIS seat's decision worker
    civvis-hotseat steam-workshop ... (internal) Steam Workshop download helper

`tools/package_hotseat.py` freezes this file with PyInstaller. From a checkout it
runs the same way: `python3 tools/civvis_hotseat_app.py doctor`.

Why one program. `tools/civ6_hotseat.py` starts one worker per CIVVIS seat as
`sys.executable civ6_brain.py ...`. In a frozen bundle `sys.executable` is this
program and there is no interpreter to hand a script to, so the harness asks for
`<this program> civ6_brain.py ...` instead (`civ6_hotseat.brain_command`) and this
file routes it. The literal `civ6_brain.py` stays in the worker's command line on
purpose: the stale-worker check and the game lock recognise a worker by it.

Where the bundle's files are. A module frozen into the bundle has its `__file__`
under `sys._MEIPASS` at the same relative path it has under `tools/`, so the
bundle carries the mod at `civ6_control/mod/` and every `Path(__file__)` lookup in
the tools resolves to it unchanged. `doctor` prints the resolved paths and
`selfcheck` installs from them.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import time
import traceback
from contextlib import closing
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))

FROZEN = bool(getattr(sys, "frozen", False))
#: Where the bundle's data sits: `sys._MEIPASS` frozen, `tools/` from a checkout.
BUNDLE_ROOT = Path(getattr(sys, "_MEIPASS", HERE))
#: Written by `tools/package_hotseat.py`: what the bundle was built from.
MANIFEST = BUNDLE_ROOT / "bundle.json"
#: A recorded opening board (a real hotseat seat's events up to its first
#: `state`, run tag and orders path scrubbed) for `selfcheck`.
FIXTURE = HERE / "fixtures" / "hotseat_selfcheck_events.jsonl"
#: Must equal `civ6_hotseat.WORKER_COMMAND`; imported lazily there, so a
#: worker start does not pay for the harness (test_civvis_hotseat_app pins it).
WORKER_COMMAND = "civ6_brain.py"
#: The window (`tools/civvis_play_app.py`), by name.
APP_COMMAND = "app"
#: The computer rivals of a Single Player game (`run_single_player`), by name.
SINGLE_PLAYER_COMMAND = "single-player"
SEAT = 1

WINDOWS_WARNING = (
    "WINDOWS: CIVVIS has played the first 11 turns of Civilization VI on one "
    "Windows 11 laptop (2026-12-16: Steam, DirectX 11). Later turns, DirectX 12 and "
    "other computers are unmeasured; docs/CIV6_HOTSEAT_RELEASE.md lists what to "
    "measure.")


def folder_civ_can_open(home: Path, environ: dict, *, windows: bool,
                        shared: Path | None = None) -> Path | None:
    """The folder for this player's games when their own will not do, or None.

    The game drops every apostrophe from the path of the file its orders are
    in, so nothing in the home of an O'Neil can be opened. The folder every
    account may write to stands in, with a folder of the player's own in it.
    None too where somebody else already owns that one: the harness then says
    what is wrong (`civ6_hotseat.orders_db_path_error`).
    """
    if environ.get("CIVVIS_HOTSEAT_RUNS") or "'" not in str(home):
        return None
    shared = shared or (Path(environ.get("ProgramData") or r"C:\ProgramData") if windows
                        else Path("/Users/Shared"))
    folder = shared / ("CIVVIS-" + (re.sub(r"[^A-Za-z0-9]+", "", home.name) or "player"))
    try:
        folder.mkdir(mode=0o700, exist_ok=True)
        # What is in there gets run: the decider is copied into each game's folder.
        if not windows and folder.stat().st_uid != os.getuid():
            return None
    except OSError:
        return None
    return folder


def keep_games_where_civ_can_open_them() -> Path | None:
    """Before anything reads where the games are kept; every program started
    from this one inherits it."""
    folder = folder_civ_can_open(Path.home(), os.environ, windows=os.name == "nt")
    if folder:
        os.environ["CIVVIS_HOTSEAT_RUNS"] = str(folder / "runs")
    return folder


def main(argv: list[str] | None = None) -> int:
    folder = keep_games_where_civ_can_open_them()
    from_command_line = argv is None
    argv = list(sys.argv[1:] if argv is None else argv)
    command = argv[0] if argv else ""
    if command == WORKER_COMMAND:
        return run_worker(argv[1:])
    if command == "steam-workshop":
        return run_workshop(argv[1:])
    if command == "mods":
        return run_mods(argv[1:])
    if command == SINGLE_PLAYER_COMMAND:
        return run_single_player(argv[1:])
    if command == "with-civ":
        import start_with_civ  # noqa: PLC0415
        return start_with_civ.main(argv[1:])
    if opens_the_window(argv, FROZEN):
        return run_window(argv[1:] if command == APP_COMMAND else [])
    if command in ("doctor", "--doctor"):
        return doctor(argv[1:])
    if command == "selfcheck":
        return selfcheck(argv[1:], scratch_in=folder)
    if command == "uninstall":
        return uninstall(argv[1:])
    if command in ("-h", "--help"):
        print(__doc__.split("\n\n")[1] + "\n")
    import civ6_hotseat  # noqa: PLC0415 - only the harness pays for its imports
    # From the command line the harness reads `sys.argv` itself, as it does run
    # as a script: `--manual-lobby` is seen there before `civ6_control` loads
    # (screen-free from the first import), and an abbreviated flag re-executes.
    return civ6_hotseat.main(None if from_command_line else argv)


def opens_the_window(argv: list[str], frozen: bool) -> bool:
    """Whether this start is the window: asked for by name anywhere, and what
    the download does when it is opened with nothing (a double click; old
    macOS versions hand a Finder launch one `-psn_...` argument). From a
    checkout a bare start stays the harness, as it always was."""
    if argv and argv[0] == APP_COMMAND:
        return True
    return frozen and (not argv or (len(argv) == 1 and argv[0].startswith("-psn_")))


def run_window(argv: list[str]) -> int:
    """The player's window: one Play button over `--manual-lobby`."""
    import civvis_play_app  # noqa: PLC0415 - only the window pays for Tk
    return civvis_play_app.main(argv)


def run_worker(argv: list[str]) -> int:
    """`civ6_brain.py`, as the harness started it."""
    import civ6_brain  # noqa: PLC0415
    sys.argv = [WORKER_COMMAND, *argv]
    return civ6_brain.main()


def run_workshop(argv: list[str]) -> int:
    """`civ6_control/steam_workshop.py`, for frozen Workshop downloads."""
    from civ6_control import steam_workshop  # noqa: PLC0415
    return steam_workshop.main(argv)


def run_single_player(argv: list[str]) -> int:
    """CIVVIS plays the computer rivals of the Single Player games you start
    (`civ6_solo.py --person`), until Civ VI is closed or it is told to stop."""
    os.environ["CIVVIS_SCREEN_FREE"] = "1"  # before the harness's first import
    import civ6_solo  # noqa: PLC0415
    return civ6_solo.main(["--person", "--with-game", *argv])


def run_mods(argv: list[str]) -> int:
    """`civ6_control/player_mods.py` (`status` / `fetch`)."""
    from civ6_control import player_mods  # noqa: PLC0415
    return player_mods.main(argv or ["status"])


def uninstall(argv: list[str]) -> int:
    """Take the control mod back out of the game. The harness does this itself
    when it ends with Civ VI closed; this is for when it could not."""
    argparse.ArgumentParser(prog="civvis-hotseat uninstall",
                            description=uninstall.__doc__).parse_args(argv)
    import civ6_env as env  # noqa: PLC0415
    from civ6_control import install as modinstall  # noqa: PLC0415
    from civ6_control import solo  # noqa: PLC0415
    import start_with_civ  # noqa: PLC0415

    if env.game_pids():
        print("Civilization VI is running; quit it first (the mod is in use)", file=sys.stderr)
        return 1
    # Left on, it would put the mod back the next time Civ VI starts.
    start_with_civ.turn_off()
    if solo.remove():
        print(f"removed {solo.own_folder()}")
    target = modinstall.install_dir()
    print(f"removed {target}" if modinstall.uninstall() else f"not installed ({target})")
    return 0


# ------------------------------------------------------------------ doctor

def bundle_contents() -> dict:
    from civ6_control import install as modinstall  # noqa: PLC0415
    import civ6_hotseat  # noqa: PLC0415

    mod = modinstall.MOD_SOURCE
    shipped = sorted(p.name for p in mod.iterdir()) if mod.is_dir() else []
    orders = civ6_hotseat.BUNDLED_BIN
    manifest = None
    if MANIFEST.is_file():
        try:
            manifest = json.loads(MANIFEST.read_text(encoding="utf-8"))
        except ValueError:
            manifest = {"error": "bundle.json does not parse"}
    genes = civ6_hotseat.LIVE_FORCE_FILE
    arms = civ6_hotseat.MOD_ARMS_FILE
    return {
        "frozen": FROZEN,
        "program": sys.executable,
        # The live ladder's lists the seats are armed with (`--genome live`).
        "live_force_on": str(genes),
        "live_genes": (len(civ6_hotseat.force_tags(genes.read_text(encoding="utf-8")))
                       if genes.is_file() else None),
        "hotseat_genes": len(civ6_hotseat.hotseat_treatments()),
        "live_mod_arms": str(arms),
        "mod_arms": civ6_hotseat.play.read_tree_mod_arms(arms) if arms.is_file() else None,
        "root": str(BUNDLE_ROOT),
        "mod_source": str(mod),
        "mod_files": shipped,
        "mod_scripts_present": all(name in shipped for name in modinstall.SCRIPTS),
        "civvis_orders": str(orders) if orders else None,
        "civvis_orders_present": bool(orders and orders.is_file()),
        "selfcheck_fixture": str(FIXTURE) if FIXTURE.is_file() else None,
        "manifest": manifest,
    }


def _file_facts(path: Path) -> dict:
    facts = {"path": str(path), "exists": path.exists()}
    if path.is_file():
        stat = path.stat()
        facts.update(bytes=stat.st_size, modified=datetime.fromtimestamp(
            stat.st_mtime, timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"))
    return facts


def _app_bundle_for(executable: Path) -> Path | None:
    for parent in executable.parents:
        if parent.suffix == ".app":
            return parent
    return None


def _dir_writable(path: Path) -> bool:
    """True when the current user can create/remove a file in `path` (or its
    nearest existing ancestor), without needing UAC elevation."""
    probe = path
    while not probe.exists() and probe.parent != probe:
        probe = probe.parent
    if not probe.is_dir():
        return False
    return os.access(probe, os.W_OK | os.X_OK)


def first_run_guidance(system: str, *, signed: bool | None) -> str:
    """Concise macOS & Windows first-run guidance for signed vs unsigned builds."""
    if system == "darwin":
        if signed is True:
            return ("Signed macOS build: opens directly after download without a Gatekeeper "
                    "malware refusal.")
        return ("Unsigned macOS build: a browser download stops once with Gatekeeper — click "
                "Done, then System Settings -> Privacy & Security -> Open Anyway (or use the "
                "Terminal curl + ditto install command from civvis.ai, which opens immediately).")
    if system == "win32":
        if signed is True:
            return ("Signed Windows build (Authenticode valid): publisher identity verified; "
                    "SmartScreen reputation still builds with downloads.")
        return ("Unsigned Windows build: a browser download may show Windows SmartScreen "
                "(\"Windows protected your PC\") — click More info -> Run anyway (or use the "
                "PowerShell install command from civvis.ai).")
    return "Running from a checkout or unsupported desktop packaging platform."


def signing_status(
    executable: Path | None = None,
    *,
    frozen: bool | None = None,
    system: str | None = None,
    run=subprocess.run,
    which=shutil.which,
) -> dict:
    """Inspect whether this running binary/bundle is publisher-signed or unsigned."""
    is_frozen = FROZEN if frozen is None else frozen
    plat = sys.platform if system is None else system
    exe = Path(sys.executable) if executable is None else Path(executable)
    if not is_frozen:
        return {
            "state": "checkout",
            "signed": None,
            "authority": None,
            "hardened_runtime": None,
            "guidance": first_run_guidance(plat, signed=False),
        }
    if plat == "darwin":
        target = _app_bundle_for(exe) or exe
        try:
            res = run(["codesign", "-dvv", str(target)], capture_output=True, text=True, timeout=10)
        except (OSError, subprocess.SubprocessError) as err:
            return {"state": "unknown", "signed": None, "authority": None,
                    "hardened_runtime": None, "error": str(err),
                    "guidance": first_run_guidance(plat, signed=False)}
        text = (res.stderr or "") + "\n" + (res.stdout or "")
        authority = None
        signature = None
        hardened = False
        for raw in text.splitlines():
            line = raw.strip()
            if line.startswith("Authority=") and authority is None:
                authority = line.split("=", 1)[1].strip()
            elif line.startswith("Signature="):
                signature = line.split("=", 1)[1].strip()
            elif line.startswith("CodeDirectory"):
                match = re.search(r"\bflags=0x([0-9a-fA-F]+)(?:\(([^)]*)\))?", line)
                if match:
                    hardened = bool(int(match.group(1), 16) & 0x10000) or (
                        "runtime" in (match.group(2) or "").lower()
                    )
        is_dev_id = bool(authority and authority.startswith("Developer ID Application:"))
        state = "developer-id" if is_dev_id else ("adhoc" if signature == "adhoc" else "unsigned")
        return {
            "state": state,
            "signed": is_dev_id,
            "authority": authority,
            "hardened_runtime": hardened,
            "guidance": first_run_guidance(plat, signed=is_dev_id),
        }
    if plat == "win32":
        shell = which("pwsh") or which("powershell")
        if not shell:
            return {"state": "unknown", "signed": None, "authority": None,
                    "hardened_runtime": None,
                    "guidance": first_run_guidance(plat, signed=False)}
        escaped = str(exe).replace("'", "''")
        ps = (
            f"$s = Get-AuthenticodeSignature -FilePath '{escaped}'; "
            "@{ status = [string]$s.Status; "
            "subject = if ($s.SignerCertificate) { [string]$s.SignerCertificate.Subject } else { $null } } "
            "| ConvertTo-Json -Compress"
        )
        try:
            res = run([shell, "-NoProfile", "-NonInteractive", "-Command", ps],
                      capture_output=True, text=True, timeout=10)
            data = json.loads((res.stdout or "").strip())
        except (OSError, subprocess.SubprocessError, ValueError):
            data = {}
        status = str(data.get("status") or "Unknown")
        valid = status == "Valid"
        state = "authenticode" if valid else ("unsigned" if status == "NotSigned" else status.lower())
        return {
            "state": state,
            "signed": valid,
            "authority": data.get("subject"),
            "hardened_runtime": None,
            "guidance": first_run_guidance(plat, signed=valid),
        }
    return {"state": "unsigned", "signed": False, "authority": None,
            "hardened_runtime": None, "guidance": first_run_guidance(plat, signed=False)}


def doctor_report() -> dict:
    import civ6_env as env  # noqa: PLC0415
    import civ6_hotseat  # noqa: PLC0415
    from civ6_control import install as modinstall  # noqa: PLC0415

    plat = "win32" if env.on_windows() else sys.platform
    report: dict = {
        "platform": f"{platform.system()} {platform.release()} ({platform.machine()})",
        "python": sys.version.split()[0],
        "utf8_mode": bool(sys.flags.utf8_mode),
        "windows": env.on_windows(),
        "bundle": bundle_contents(),
        "signing": signing_status(system=plat),
        "notes": [],
    }
    try:
        report["install_dir"] = str(env.install_dir())
        report["assets_dir"] = str(env.assets_dir())
    except SystemExit as missing:
        report["install_dir"] = None
        report["install_error"] = str(missing)
    if env.on_windows():
        report["steam_libraries"] = [str(library) for root in env.windows_steam_roots()
                                     for library in env.steam_libraries(root)]
        report["user_dir_candidates"] = [str(c) for c in env.windows_user_dir_candidates()]
        report["game_exes_watched"] = list(env.WINDOWS_GAME_EXES)
    user = env.user_dir()
    report["user_dir"] = _file_facts(user)
    report["app_options"] = _file_facts(env.app_options_path())
    report["log_file"] = _file_facts(env.logs_dir() / "Automation.log")
    report["mods_dir"] = _file_facts(env.mods_dir())
    report["mod_locations"] = [{"name": name, "path": str(path) if path else None,
                                "evidence": evidence}
                               for name, path, evidence in env.mod_install_candidates()]
    try:
        target = modinstall.install_dir()
        installed = modinstall.installed_config()
        dlc_writable = _dir_writable(env.assets_dir() / "DLC") if env.on_windows() else None
        report["mod"] = {"install_dir": str(target), "installed": target.is_dir(),
                         "run_tag": (installed or {}).get("RunTag"),
                         "hotseat": bool((installed or {}).get("Hotseat")),
                         **({"dlc_writable": dlc_writable} if dlc_writable is not None else {})}
    except SystemExit as missing:
        report["mod"] = {"install_dir": None, "installed": False, "error": str(missing)}
    procs = env.game_processes()
    pids = [pid for pid, _exe in procs]
    report["game_running"] = bool(pids)
    report["game_pids"] = pids
    report["game_processes"] = [{"pid": pid, "exe": exe} for pid, exe in procs]
    current = civ6_hotseat.read_current()
    from civ6_control import screen_free  # noqa: PLC0415
    report["screen_free"] = {"engaged": screen_free.engaged(),
                             "loaded_for_real": screen_free.loaded_for_real(),
                             "environment": os.environ.get(screen_free.ENV)}
    orders_example = civ6_hotseat.RUN_ROOT / "orders.sqlite"
    orders_error = civ6_hotseat.orders_db_path_error(orders_example, windows=env.on_windows())
    report["harness"] = {
        "runs": str(civ6_hotseat.RUN_ROOT),
        "orders_db_sql_path": civ6_hotseat.mod_path(orders_example, windows=env.on_windows()),
        "orders_db_path_ok": orders_error is None,
        "current": current,
        "running": bool(current and civ6_hotseat.harness_alive(current.get("pid", -1))),
    }
    if not report["utf8_mode"] and env.on_windows():
        report["notes"].append("Python is not in UTF-8 mode: the mod's sources are UTF-8 "
                               "and will not read under the Windows code page "
                               "(set PYTHONUTF8=1, or use the bundle, which sets it)")
    if not env.on_windows() and sys.platform == "darwin" and not shutil.which("swiftc"):
        report["notes"].append("no swiftc on PATH: the automatic, screen-read game setup "
                               "cannot run here; set the game up by hand (--manual-lobby)")
    if orders_error:
        report["notes"].append(orders_error)
    if env.on_windows() and report["mod"].get("dlc_writable") is False:
        report["notes"].append(
            f"install DLC ({report.get('assets_dir')}\\DLC) is not writable without "
            f"administrator rights; CIVVIS will automatically fall back to user Mods "
            f"({report['mods_dir']['path']}) for Hot Seat games"
        )
    if report["signing"].get("signed") is False:
        report["notes"].append(report["signing"]["guidance"])
    if env.on_windows():
        report["notes"].append(WINDOWS_WARNING)
    return report


def print_report(report: dict) -> None:
    def line(label: str, value: object) -> None:
        print(f"{label:<18} {value}")

    def facts(label: str, entry: dict) -> None:
        detail = "present" if entry.get("exists") else "MISSING"
        if "bytes" in entry:
            detail += f", {entry['bytes']} bytes, modified {entry['modified']}"
        line(label, f"{entry['path']}  ({detail})")

    if report["windows"]:
        print(f"!! {WINDOWS_WARNING}\n")
    line("platform", f"{report['platform']}, Python {report['python']}, "
                     f"UTF-8 mode {'on' if report['utf8_mode'] else 'off'}")
    bundle = report["bundle"]
    line("program", f"{bundle['program']} ({'bundle' if bundle['frozen'] else 'checkout'})")
    signing = report.get("signing") or {}
    if signing:
        sig_desc = str(signing.get("state") or "unknown")
        if signing.get("authority"):
            sig_desc += f" ({signing['authority']})"
        elif signing.get("hardened_runtime"):
            sig_desc += " (hardened runtime)"
        line("signing", sig_desc)
    line("game install", report.get("install_dir") or f"NOT FOUND: {report.get('install_error')}")
    for library in report.get("steam_libraries", []):
        line("  steam library", library)
    facts("user dir", report["user_dir"])
    facts("AppOptions.txt", report["app_options"])
    facts("log file", report["log_file"])
    facts("user Mods", report["mods_dir"])
    mod = report["mod"]
    line("control mod", f"{mod.get('install_dir')}  ("
                        + ("installed" + (f", run {mod['run_tag']}" if mod.get("run_tag") else "")
                           if mod.get("installed") else "not installed") + ")")
    for location in report["mod_locations"]:
        line(f"  {location['name']}", f"{location['path']}: {location['evidence']}")
    if report["game_running"]:
        procs = report.get("game_processes") or []
        names = ", ".join(sorted({p["exe"] for p in procs if p.get("exe")}))
        suffix = f" ({names})" if names else ""
        line("game running", f"yes, pid {report['game_pids']}{suffix}")
    else:
        watched = report.get("game_exes_watched") or []
        suffix = f" (watching {', '.join(watched)})" if watched else ""
        line("game running", f"no{suffix}")
    harness = report["harness"]
    line("harness", ("running: " + str((harness["current"] or {}).get("tag")))
         if harness["running"] else f"not running (runs in {harness['runs']})")
    line("mod source", f"{bundle['mod_source']} ({len(bundle['mod_files'])} files, "
                       f"scripts {'complete' if bundle['mod_scripts_present'] else 'MISSING'})")
    if bundle["frozen"]:
        line("civvis_orders", f"{bundle['civvis_orders']} ("
                              f"{'present' if bundle['civvis_orders_present'] else 'MISSING'})")
    line("live genes", f"{bundle['live_force_on']} ("
                       + (f"{bundle['live_genes']} genes" if bundle["live_genes"] is not None
                          else "MISSING: the seats play the bare genome")
                       + f"; {bundle['hotseat_genes']} hotseat-only on top)")
    line("live mod arms", f"{bundle['live_mod_arms']} ("
                          + (", ".join(bundle["mod_arms"]) or "none listed"
                             if bundle["mod_arms"] is not None else "MISSING") + ")")
    manifest = bundle.get("manifest") or {}
    if manifest:
        line("built", f"{manifest.get('revision')} on {manifest.get('platform')} "
                      f"at {manifest.get('built_utc')} (PyInstaller {manifest.get('pyinstaller')})")
    for note in report["notes"]:
        if note != WINDOWS_WARNING:
            print(f"note: {note}")
    if report["windows"]:
        print(f"\n!! {WINDOWS_WARNING}")


def doctor(argv: list[str]) -> int:
    ap = argparse.ArgumentParser(prog="civvis-hotseat doctor",
                                 description="Print what this computer has for a hotseat game.")
    ap.add_argument("--json", action="store_true", help="machine-readable")
    args = ap.parse_args(argv)
    report = doctor_report()
    if args.json:
        print(json.dumps(report, indent=2, sort_keys=True, default=str))
    else:
        print_report(report)
    return 0


# --------------------------------------------------------------- selfcheck

class Failed(Exception):
    pass


class _Settings(argparse.Namespace):
    """The harness's settings for the self-check's mod config. Anything not set
    here reads as None, so a setting the harness grows later is off, not a crash."""

    def __getattr__(self, name: str):
        if name.startswith("__"):
            raise AttributeError(name)
        return None


def selfcheck(argv: list[str], scratch_in: Path | None = None) -> int:
    ap = argparse.ArgumentParser(
        prog="civvis-hotseat selfcheck",
        description="Prove the bundle end to end without a game: mod install into a "
                    "scratch install tree, the Automation.log relay, a real decision "
                    "worker answering a recorded board into SQLite, worker stop, game "
                    "lock. Touches nothing outside its scratch directory.")
    ap.add_argument("--events", type=Path, default=FIXTURE,
                    help="a seat's events.jsonl from a real game; read up to its newest "
                         "`state` board (default: the recorded fixture)")
    ap.add_argument("--orders-bin", default=None,
                    help="civvis_orders to decide with (default: the bundle's own)")
    ap.add_argument("--dir", type=Path, default=None,
                    help="scratch directory (default: a new temporary one)")
    ap.add_argument("--timeout", type=float, default=180.0,
                    help="seconds the worker gets to answer (default %(default)s)")
    ap.add_argument("--keep", action="store_true", help="keep the scratch directory")
    args = ap.parse_args(argv)

    root = (args.dir or Path(tempfile.mkdtemp(prefix="civvis-selfcheck-", dir=scratch_in))).absolute()
    root.mkdir(parents=True, exist_ok=True)
    # Every location the harness reads or writes moves under `root` BEFORE the
    # modules that read some of them at import time are imported.
    for name in ("install", "user"):
        (root / name).mkdir(exist_ok=True)
    os.environ.update({
        "CIV6_INSTALL": str(root / "install"),
        "CIV6_USER_DIR": str(root / "user"),
        "CIVVIS_GAME_LOCK_DIR": str(root / "game.lock"),
        "CIVVIS_OPERATOR_HALT_FILE": str(root / "operator-halt.json"),
        "CIVVIS_HOTSEAT_RUNS": str(root / "runs"),
        "CIVVIS_PLAYER_MODS_DIR": str(root / "player-mods"),
        "CIVVIS_SOLO_SETTINGS": str(root / "single-player" / "settings.sqlite"),
        # As `--manual-lobby` runs, the mode this bundle is for: screen-free
        # from the first import, here and in every worker started from here.
        "CIVVIS_SCREEN_FREE": "1",
    })
    os.environ.pop("CIV6_DIR", None)
    os.environ.pop("CIV6_USER_MODS", None)
    results: list[tuple[bool, str, str]] = []
    state: dict = {}

    def step(name: str, check) -> None:
        try:
            detail = check() or ""
            results.append((True, name, detail))
            print(f"PASS  {name}: {detail}", flush=True)
        except Exception as error:  # noqa: BLE001 - every step reports, none aborts the rest
            message = f"{type(error).__name__}: {error}"
            results.append((False, name, message))
            print(f"FAIL  {name}: {message}", flush=True)
            if not isinstance(error, Failed):
                traceback.print_exc()

    print(f"selfcheck in {root} ({'bundle' if FROZEN else 'checkout'}, "
          f"{platform.system()} {platform.machine()}, Python {sys.version.split()[0]}, "
          f"UTF-8 mode {'on' if sys.flags.utf8_mode else 'off'})", flush=True)
    step("imports", lambda: _check_imports(state, root))
    step("mod install", lambda: _check_mod_install(state, root))
    step("log relay", lambda: _check_log_relay(state, root, args.events))
    step("decision worker", lambda: _check_worker(state, root, args.orders_bin, args.timeout))
    step("live genome", lambda: _check_live_genome(state, root, args.orders_bin))
    step("worker stop", lambda: _check_worker_stop(state))
    step("game lock", lambda: _check_lock(state, root))
    step("processes", lambda: _check_processes(state))
    step("screen-free child", lambda: _check_screen_free_child(state))
    step("manual lobby", lambda: _check_manual_lobby(state, root, args.orders_bin))
    step("the window's Play", lambda: _check_window_play(state, root, args.orders_bin))
    step("single player", lambda: _check_single_player(state, root, args.orders_bin, args.timeout))
    if "brains" in state:
        state["brains"].stop()
    passed = sum(ok for ok, _, _ in results)
    print(f"selfcheck: {passed} of {len(results)} checks passed", flush=True)
    ok = passed == len(results)
    if ok and not args.keep and args.dir is None:
        shutil.rmtree(root, ignore_errors=True)
    else:
        print(f"scratch directory kept: {root}")
    return 0 if ok else 1


def _need(condition: bool, message: str) -> None:
    if not condition:
        raise Failed(message)


def _check_imports(state: dict, root: Path) -> str:
    import civ6_brain  # noqa: F401, PLC0415 - the worker's closure
    import civ6_env as env  # noqa: PLC0415
    import civ6_hotseat  # noqa: PLC0415
    from civ6_control import gamelock, watch  # noqa: F401, PLC0415
    from civ6_control import install as modinstall  # noqa: PLC0415

    from civ6_control import screen_free  # noqa: PLC0415

    state.update(env=env, hotseat=civ6_hotseat, modinstall=modinstall)
    _need(screen_free.engaged() and not screen_free.loaded_for_real(),
          f"not screen-free: engaged {screen_free.engaged()}, loaded for real "
          f"{screen_free.loaded_for_real()}")
    _need(env.install_dir() == root / "install", f"install resolved to {env.install_dir()}")
    _need(env.user_dir() == root / "user", f"user dir resolved to {env.user_dir()}")
    _need(gamelock.LOCK == root / "game.lock", f"game lock is {gamelock.LOCK}")
    shipped = sorted(p.name for p in modinstall.MOD_SOURCE.glob("*"))
    missing = [name for name in modinstall.SCRIPTS if name not in shipped]
    _need(not missing, f"mod source {modinstall.MOD_SOURCE} lacks {missing}")
    return (f"mod source {modinstall.MOD_SOURCE} ({len(shipped)} files); screen-free, "
            f"{len(screen_free.SCREEN_MODULES)} screen modules stood in, 0 loaded for real")


def _check_mod_install(state: dict, root: Path) -> str:
    """The person-facing install `--manual-lobby` writes, into the scratch tree:
    every seat's agent, the cover context, all gated on a live harness."""
    hotseat, modinstall = state["hotseat"], state["modinstall"]
    tag = "selfcheck"
    run_dir = root / "runs" / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    settings = _Settings(tag=tag, difficulty="DIFFICULTY_PRINCE", map="Pangaea.lua",
                         map_size="MAPSIZE_DUEL", speed="GAMESPEED_ONLINE", max_turns=None,
                         victory="civvis", leader=None, players=2, auto_human=None,
                         save_every=10, play_flags="", victories_off=[], civvis_seats=None,
                         no_cover=False, keep_handover=False, no_cover_queue=False)
    orders_db = run_dir / "orders.sqlite"
    config = hotseat.manual_lobby_config(settings, run_dir, orders_db)
    state.update(tag=tag, run_dir=run_dir, orders_db=orders_db)
    # What the mod's `sqlSafe` makes of the path before it ATTACHes it: every
    # apostrophe and backslash stripped (CivvisControlAgent.lua).
    attached = config["OrdersDb"].replace("'", "").replace("\\", "")
    _need(attached == config["OrdersDb"] and Path(attached) == orders_db,
          f"the mod would attach {attached!r}, not the worker's {str(orders_db)!r}")
    target = modinstall.install(config)
    _need(target.is_relative_to(root), f"installed outside the scratch tree: {target}")
    for seat in hotseat.MANUAL_SEATS:
        agent = target / f"{modinstall.HOTSEAT_AGENT.format(seat=seat)}.lua"
        _need(agent.is_file(), f"no seat agent {agent.name}")
        _need(f"HotseatSeat = {seat}," in agent.read_text(encoding="utf-8"),
              f"{agent.name}'s settings prelude does not name its seat")
    cover = target / f"{modinstall.HOTSEAT_COVER}.lua"
    _need(cover.is_file() and cover.with_suffix(".xml").is_file(), "no cover context")
    for script in (cover, target / f"{modinstall.HOTSEAT_AGENT.format(seat=SEAT)}.lua"):
        prelude = script.read_text(encoding="utf-8")
        _need("RequireHarness = true," in prelude and f'HarnessRun = "{tag}",' in prelude,
              f"{script.name} is not gated on this harness")
    modinfo = (target / "CivvisControl.modinfo").read_text(encoding="utf-8")
    _need(f"{modinstall.HOTSEAT_COVER}.xml" in modinfo, "modinfo does not list the cover")
    _need("<FrontEndActions>" not in modinfo, "modinfo still re-defaults Create Game")
    installed = modinstall.installed_config() or {}
    _need(installed.get("RunTag") == tag and installed.get("RequireHarness") is True,
          f"installed config: run {installed.get('RunTag')!r}, "
          f"RequireHarness {installed.get('RequireHarness')!r}")
    files = len(list(target.iterdir()))
    _need(modinstall.uninstall() and not target.exists(), "uninstall left the mod behind")
    return (f"{files} files at {target}: seats {hotseat.MANUAL_SEATS}, the cover, "
            "RequireHarness in every prelude, no FrontEndActions; removed again")


def _check_log_relay(state: dict, root: Path, events_path: Path) -> str:
    env, hotseat = state["env"], state["hotseat"]
    from civ6_control import install as modinstall  # noqa: PLC0415
    from civ6_control import watch  # noqa: PLC0415

    seat_tag = modinstall.hotseat_seat_tag(state["tag"], SEAT)
    events = [json.loads(line) for line in events_path.read_text(encoding="utf-8").splitlines()
              if line.strip()]
    boards = [index for index, event in enumerate(events) if event.get("kind") == "state"]
    _need(bool(boards), f"{events_path} holds no `state` board")
    # Up to the newest board only: a whole game's journal records that board's
    # turn as played, and a worker rightly answers nothing it has played.
    events = events[:boards[-1] + 1]
    state["events"] = events
    log_path = env.logs_dir() / "Automation.log"
    log_path.parent.mkdir(parents=True, exist_ok=True)
    with log_path.open("w", encoding="utf-8", newline="\n") as log:
        for event in events:
            log.write("CIVVISJSON " + json.dumps(dict(event, run=seat_tag), sort_keys=True) + "\n")
    seat_dir = state["run_dir"] / seat_tag
    bridge = watch.EventLogBridge(seat_dir, tag=seat_tag)
    copied = bridge.pump()
    _need(copied == len(events), f"relayed {copied} of {len(events)} events")
    relayed = (seat_dir / "events.jsonl").read_text(encoding="utf-8").count('"kind":"state"')
    _need(relayed >= 1, "the state board did not reach events.jsonl")
    state.update(seat_dir=seat_dir, seat_tag=seat_tag, log=hotseat.Log(root / "selfcheck.log"))
    return f"{copied} events from {log_path} into {seat_dir / 'events.jsonl'}"


def _check_worker(state: dict, root: Path, orders_bin: str | None, timeout_s: float) -> str:
    hotseat = state["hotseat"]
    from civ6_control.orders import reset_orders_db  # noqa: PLC0415

    binary = hotseat.resolve_orders_bin(orders_bin)
    _need(binary is not None, "no civvis_orders (pass --orders-bin)")
    run_dir, orders_db = state["run_dir"], state["orders_db"]
    pinned = hotseat.freeze_binary(binary, run_dir)
    reset_orders_db(orders_db)
    brains = hotseat.Brains(run_dir, state["tag"], [SEAT], orders_db, pinned, "civvis",
                            state["log"])
    state["brains"] = brains
    started = time.monotonic()
    brains.start_all()
    proc = brains.procs[SEAT]
    state["worker_pid"] = proc.pid
    command = hotseat.brain_command(state["seat_dir"], orders_db, pinned, "civvis")
    ready = None
    while time.monotonic() - started < timeout_s:
        if proc.poll() is not None:
            raise Failed(f"the worker exited {proc.returncode}: {_tail(state['seat_dir'])}")
        with sqlite3.connect(str(orders_db), timeout=10) as db:
            row = db.execute("SELECT turn, count, frame FROM ready WHERE run = ?",
                             (state["seat_tag"],)).fetchone()
            if row is not None:
                ready = row
                orders = db.execute("SELECT kind, verb FROM orders WHERE run = ? AND turn = ?",
                                    (state["seat_tag"], row[0])).fetchall()
                break
        time.sleep(0.5)
    _need(ready is not None,
          f"no `ready` row after {timeout_s:.0f}s: {_tail(state['seat_dir'])}")
    _need(ready[1] == len(orders) and orders,
          f"`ready` says {ready[1]} orders, the table holds {len(orders)}")
    kinds = sorted({kind for kind, _ in orders})
    return (f"turn {ready[0]}: {len(orders)} orders ({', '.join(kinds)}) and a `ready` row in "
            f"{time.monotonic() - started:.1f}s from `{' '.join(command[:2])} ...` "
            f"deciding with {pinned.name}")


def _check_live_genome(state: dict, root: Path, orders_bin: str | None) -> str:
    """The live ladder's two lists as this program ships them
    (`civ6_hotseat.DEPLOY_DIR`: the bundle's own, frozen), and its decider
    taking every gene listed. A gene it refused would be dropped from every
    seat (`armed_treatments`) and be off in a player's game, said only in the
    run's log; an arm the harness does not know would be ignored the same way."""
    hotseat = state["hotseat"]
    genes, arms_file = hotseat.LIVE_FORCE_FILE, hotseat.MOD_ARMS_FILE
    if FROZEN:
        for path in (genes, arms_file, hotseat.LANE_FORCE_DIR):
            _need(path.is_relative_to(BUNDLE_ROOT), f"{path} is not this bundle's own")
    # The shipped list itself: not this computer's override, nor the environment's,
    # and the hotseat-only genes on top as a game arms them (`live_genome`).
    wanted, source = hotseat.live_treatments(environ={}, local_file=root / "no-host-override")
    _need(bool(wanted), f"no live gene list ({source}; looked for {genes})")
    extra = [tag for tag in hotseat.hotseat_treatments() if tag not in wanted]
    wanted = wanted + extra
    # And every lane list's genes, which a seat of that lane adds (`lane_genome`).
    lanes = hotseat.lane_force.lane_files(hotseat.LANE_FORCE_DIR)
    lane_extra = list(dict.fromkeys(tag for lane, path in lanes.items()
                                    for tag in hotseat.lane_force.read(lane, path.parent)
                                    if tag not in wanted))
    listed = len(wanted)
    wanted = wanted + lane_extra
    binary = hotseat.resolve_orders_bin(orders_bin)
    _need(binary is not None, "no civvis_orders (pass --orders-bin)")
    armed = hotseat.armed_treatments(binary, wanted, root)
    _need(not armed["dropped"] and "refused" not in armed["note"]
          and "could not be asked" not in armed["note"],
          f"{binary.name} does not take {len(armed['dropped'])} of the {len(wanted)} listed genes "
          f"({', '.join(armed['dropped'][:8])}): {armed['note'] or 'refused by name'}")
    arms = hotseat.play.read_tree_mod_arms(arms_file)
    unknown = [name for name in arms if name not in hotseat.play.TREE_MOD_ARMS]
    _need(bool(arms) and not unknown,
          f"mod arms {arms_file}: " + (f"unknown {unknown}" if unknown else "none listed"))
    state["live_listed"] = listed
    return (f"{binary.name} takes all {listed} genes of {genes.name} and "
            f"{hotseat.HOTSEAT_FORCE_FILE.name} ({len(extra)} hotseat-only; "
            + (f"{len(lane_extra)} more from lane-force-on/ {', '.join(lanes)}; " if lanes else "")
            + f"{len(armed['forced'])} beyond its deployment genome); mod arms {', '.join(arms)}")


def _tail(seat_dir: Path, lines: int = 12) -> str:
    try:
        return " | ".join((seat_dir / "brain.log").read_text(
            encoding="utf-8", errors="replace").splitlines()[-lines:])
    except OSError:
        return "(no brain.log)"


def _check_worker_stop(state: dict) -> str:
    env, hotseat = state["env"], state["hotseat"]
    brains, pid = state.get("brains"), state.get("worker_pid")
    _need(brains is not None and pid is not None, "no worker was started")
    stopped = hotseat.stop_stale_worker(state["seat_dir"], grace_s=3.0)
    _need(stopped == pid, f"the stale-worker check did not recognise pid {pid} "
                          f"(command line: {env.process_command(pid)!r})")
    brains.procs[SEAT].wait(timeout=15)
    _need(not env.pid_alive(pid), f"pid {pid} still reads as alive after it exited")
    return f"pid {pid} recognised by its command line, stopped, and reads as gone"


def _check_lock(state: dict, root: Path) -> str:
    from civ6_control import gamelock  # noqa: PLC0415

    tag = state.get("tag", "selfcheck")
    _need(gamelock.acquire(tag, require_verification_intent=False,
                           honour_operator_halt=False), "could not take a free lock")
    held = gamelock.describe()
    _need("running" in held, f"our own lock reads {held!r}")
    gamelock.release()
    _need(not gamelock.LOCK.exists(), "release left the lock")
    dead = state.get("worker_pid")
    _need(dead is not None, "no exited pid to plant")
    gamelock.LOCK.mkdir()
    (gamelock.LOCK / "holder.json").write_text(json.dumps({"pid": dead, "tag": "gone"}))
    _need(gamelock.acquire(tag, require_verification_intent=False, honour_operator_halt=False),
          f"a lock held by exited pid {dead} was not taken over")
    gamelock.release()
    return f"free lock taken and released; a stale one (pid {dead}) taken over at {gamelock.LOCK}"


def _check_processes(state: dict) -> str:
    env, hotseat = state["env"], state["hotseat"]
    _need(env.pid_alive(os.getpid()), "this process reads as not alive")
    details = []
    if env.on_windows():
        names = dict(env.windows_processes())
        mine = names.get(os.getpid())
        _need(mine is not None and mine.lower() == Path(sys.executable).name.lower(),
              f"the process table names this process {mine!r}, not {Path(sys.executable).name}")
        details.append(f"process table names this process {mine}")
    if FROZEN:
        command = env.process_command(os.getpid())
        _need(hotseat.harness_alive(os.getpid()),
              f"--status/--stop would not recognise this program: {command!r}")
        details.append("--status/--stop recognise this program as a harness")
    pids = env.game_pids()
    details.append(f"Civilization VI {'running, pid ' + str(pids) if pids else 'not running'}")
    return "; ".join(details)


def _check_screen_free_child(state: dict) -> str:
    """A child of this program inherits screen-free mode, as every decision
    worker does: it engages from the environment, before anything loads."""
    import subprocess  # noqa: PLC0415

    command = _program()
    done = subprocess.run([*command, "doctor", "--json"], capture_output=True, text=True,
                          encoding="utf-8", errors="replace", timeout=120)
    _need(done.returncode == 0, f"doctor exited {done.returncode}: {done.stderr[-300:]}")
    seen = json.loads(done.stdout).get("screen_free") or {}
    _need(seen.get("engaged") is True and seen.get("loaded_for_real") == [],
          f"the child reads {seen}")
    return f"`{' '.join(Path(part).name for part in command)} doctor` engaged it, 0 loaded for real"


def _program() -> list[str]:
    """This program, as a child process is started: frozen it is the program."""
    return [sys.executable] if FROZEN else [sys.executable, str(Path(__file__).resolve())]


def _check_manual_lobby(state: dict, root: Path, orders_bin: str | None) -> str:
    """`civvis-hotseat --manual-lobby` itself, with no game: it installs into
    the scratch tree, `--status` sees it running, and `--stop` ends it.

    The child is started WITHOUT `CIVVIS_SCREEN_FREE`, so the flag alone has
    to make it screen-free, as it does for a player.
    """
    import sqlite3 as sql  # noqa: PLC0415
    import subprocess  # noqa: PLC0415

    env, modinstall = state["env"], state["modinstall"]
    tag = "selfcheck-lobby"
    run_dir = root / "runs" / tag
    clean = {key: value for key, value in os.environ.items() if key != "CIVVIS_SCREEN_FREE"}
    extra = ["--orders-bin", orders_bin] if orders_bin else []
    output = root / "manual-lobby.out"
    with output.open("w", encoding="utf-8") as stream:
        harness = subprocess.Popen([*_program(), "--manual-lobby", "--tag", tag, *extra],
                                   stdout=stream, stderr=subprocess.STDOUT, env=clean)
    started = time.monotonic()
    try:
        log = run_dir / "hotseat.log"
        while True:
            text = log.read_text(encoding="utf-8", errors="replace") if log.is_file() else ""
            if "screen-free:" in text:
                break
            if harness.poll() is not None or time.monotonic() - started > 120:
                raise Failed(f"no install from --manual-lobby (exit {harness.poll()}): "
                             + " | ".join(output.read_text(encoding="utf-8", errors="replace")
                                          .splitlines()[-8:]))
            time.sleep(0.5)
        _need("0 loaded for real" in text, f"not screen-free: {text.splitlines()[-1]}")
        # The harness itself armed the shipped lists, and its decider took them.
        genome = json.loads((run_dir / "genome.json").read_text(encoding="utf-8"))
        _need(genome.get("genome") == "live" and genome.get("listed") and not genome.get("dropped"),
              f"the harness armed {genome.get('listed')} genes from {genome.get('source')}, "
              f"dropped {len(genome.get('dropped') or [])}: {genome.get('note')}")
        installed = json.loads((run_dir / "config.json").read_text(encoding="utf-8"))
        _need(installed.get("StalledOperationRelease") is True
              or "stalled-operation-release" not in state["hotseat"].play.read_tree_mod_arms(
                  state["hotseat"].MOD_ARMS_FILE),
              "the install did not take the live mod arms (StalledOperationRelease is off)")
        target = modinstall.install_dir()
        cover = target / f"{modinstall.HOTSEAT_COVER}.lua"
        _need(target.is_relative_to(root) and cover.is_file()
              and "RequireHarness = true," in cover.read_text(encoding="utf-8"),
              f"the harness's install at {target} has no gated cover")
        status = subprocess.run([*_program(), "--status"], capture_output=True, text=True,
                                encoding="utf-8", errors="replace", env=clean, timeout=120)
        _need('"harness_running": true' in status.stdout,
              f"--status does not see the harness: {status.stdout[-300:]}")
        asked = time.monotonic()
        stop = subprocess.run([*_program(), "--stop"], capture_output=True, text=True,
                              encoding="utf-8", errors="replace", env=clean, timeout=180)
        harness.wait(timeout=60)
        took = time.monotonic() - asked
        _need(stop.returncode == 0, f"--stop exited {stop.returncode}: {stop.stdout[-300:]}")
        with sql.connect(str(run_dir / "orders.sqlite"), timeout=10) as db:
            beats = db.execute("SELECT count(*) FROM harness WHERE run = ?", (tag,)).fetchone()[0]
        _need(beats == 0, "the harness's beat is still in the orders database")
        if env.game_pids():
            # A game is up (not ours): the harness rightly leaves its mod in place.
            removed = "left in place with a game running, removed here"
            modinstall.uninstall()
        else:
            _need(not target.exists(), "the harness ended with Civ VI closed and left its mod")
            removed = "removed by the harness"
        return (f"installed screen-free from the flag alone, with the gated cover and "
                f"{len(genome.get('with') or [])} of {genome.get('listed')} live genes from "
                f"{genome.get('source')}; --status saw it running; --stop ended it in "
                f"{took:.1f}s, beat gone, mod {removed}")
    finally:
        if harness.poll() is None:
            harness.kill()


def _workshop_targets() -> dict[str, str]:
    from civ6_control import solo  # noqa: PLC0415

    # ProdMaxxer chooses its race later. Neither expansion nor industry
    # preassigns a victory, and both must keep their own deployment ID.
    return {**solo.specialist_lanes(), "forward": "civvis", "foundry": "civvis"}


def _workshop_loaded(db: sqlite3.Connection, run: str, load_id: str) -> bool:
    """Version 9 starts without a load table. The new game's acknowledgement
    must come after the old answers have been cleared."""
    if not db.execute("SELECT 1 FROM sqlite_master WHERE name='solo_load'").fetchone():
        return False
    if db.execute("SELECT load_id FROM solo_load WHERE run=?", (run,)).fetchone() != (load_id,):
        return False
    _need(not db.execute("SELECT 1 FROM ready").fetchone(), "answers survived the Workshop reload")
    return True


def _load_workshop(state: dict, run_dir: Path, targets: dict[str, str], timeout_s: float) -> dict[str, str]:
    from civ6_control import solo  # noqa: PLC0415

    env, modinstall = state["env"], state["modinstall"]
    # Load the current Workshop lineup after a version 9 Mixed game.
    # Use the same seats and turn again. Wait for the game's load
    # acknowledgement so a previous answer cannot pass this check.
    _need(len(targets) <= len(solo.SEATS), "not enough seats to exercise the Workshop roster")
    deal = dict(zip(solo.SEATS, targets))
    names = {modinstall.hotseat_seat_tag(run_dir.name, seat): name for seat, name in deal.items()}
    load_id = os.urandom(16).hex().upper()
    with (env.logs_dir() / "Automation.log").open("a", encoding="utf-8", newline="\n") as log:
        for tag in names:
            log.write("CIVVISJSON " + json.dumps({"ctx": "agent", "kind": "loaded", "run": tag}) + "\n")
        log.write("CIVVISJSON " + json.dumps({
            "ctx": "solo", "kind": "solo_game", "run": run_dir.name, "turn": 1,
            "seats": list(deal), "lineup": "site", "person": 0, "max_turns": 500,
            "load_id": load_id, "site_agents": deal}) + "\n")
        log.flush()
        deadline = time.monotonic() + timeout_s
        while True:
            with closing(sqlite3.connect(run_dir / "orders.sqlite", timeout=10)) as db:
                if _workshop_loaded(db, run_dir.name, load_id):
                    break
            _need(time.monotonic() < deadline, "no acknowledgement for the Workshop game")
            time.sleep(0.3)
        for tag in names:
            for event in state["events"]:
                if event.get("kind") != "loaded":
                    log.write("CIVVISJSON " + json.dumps(dict(event, run=tag), sort_keys=True) + "\n")
    return names


def _check_planner(folder: Path, name: str, victory: str, orders: list[tuple]) -> str:
    """Read the worker's own record. An older engine can ignore a new flag
    and return perfectly legal orders from a different strategy."""
    import hashlib  # noqa: PLC0415
    import civ6_solo  # noqa: PLC0415

    path = folder / "planner.log"
    _need(path.is_file(), f"{name} has no planner record in {folder.name}")
    records = [json.loads(line) for line in path.read_text(encoding="utf-8").splitlines()
               if line.startswith("{")]
    genomes = [r for r in records if r.get("kind") == "genome"]
    _need(len(genomes) == 1, f"{name} wrote {len(genomes)} planner records")
    row = genomes[0]
    _need(row.get("source") == "strategies::planner_named" and row.get("strategy") == name
          and row.get("victory") == victory and row.get("forced") == [],
          f"expected {name} ({victory}) in {folder.name}, got {row.get('source')} "
          f"{row.get('strategy')} ({row.get('victory')}), forced {row.get('forced')}")
    tags = sorted(row["treatments"] + row["production_on"])
    _need(len(tags) == len(set(tags)) and set(civ6_solo.ROSTER_GENES).issubset(tags),
          f"{name} has duplicate settings or lacks the shared deployment settings")
    # Same digest as tools/workshop_parity.mjs, so the three platform
    # logs can be compared with the deployed website without a game.
    digest = hashlib.sha256(("\n".join(tags) + "\n").encode()).hexdigest()
    moves = hashlib.sha256(json.dumps(orders, separators=(",", ":")).encode()).hexdigest()
    return (f"Workshop {name} ({victory}): {len(orders)} orders, {len(tags)} settings, sha256 {digest}, "
            f"orders sha256 {moves}")


def _check_single_player(state: dict, root: Path, orders_bin: str | None, timeout_s: float) -> str:
    """The window's Play for a Single Player game, with no game: its program puts the
    rivals' mod in the scratch Mods folder, hears that a game was loaded, starts an
    engine for each rival, then loads a second game with every Workshop planner."""
    import civvis_play_app as window  # noqa: PLC0415
    from civ6_control import solo  # noqa: PLC0415

    env, modinstall, hotseat = state["env"], state["modinstall"], state["hotseat"]
    session = window.Session(root / "runs", window.Options(setup=window.SINGLE_SETUP),
                             start_game=lambda _run_dir: "stand-in",
                             extra_flags=["--bin", orders_bin] if orders_bin else [])
    seen: list[str] = []

    def until(phase: str, seconds: float) -> None:
        deadline = time.monotonic() + seconds
        while True:
            session.take(session.reader.read())
            now = session.view().phase
            if not seen or seen[-1] != now:
                seen.append(now)
            if now == phase:
                return
            if time.monotonic() > deadline or now in ("failed", "permission", "busy", "broken"):
                raise Failed(f"the window went {' -> '.join(seen)}, not to {phase}: "
                             + " | ".join((session.own_output() + session.snapshot.log_tail)[-6:]))
            time.sleep(0.3)

    def answer(tags: list[str]) -> dict[str, list[tuple]]:
        board = state["events"][-1]
        frame = board["turn"], board.get("frame", 0)
        deadline = time.monotonic() + timeout_s
        with closing(sqlite3.connect(run_dir / "orders.sqlite", timeout=10)) as db:
            while True:
                ready = dict(db.execute("SELECT run, count FROM ready WHERE turn=? AND frame=?", frame))
                missing = [tag for tag in tags if tag not in ready]
                if not missing:
                    break
                if time.monotonic() > deadline:
                    raise Failed(f"no orders for {missing}: " + _tail(run_dir / missing[0]))
                time.sleep(0.3)
            replies = {}
            for tag in tags:
                replies[tag] = db.execute("SELECT kind, subject, verb, x, y FROM orders "
                                          "WHERE run=? AND turn=? AND frame=? ORDER BY seq",
                                          (tag, *frame)).fetchall()
                actual = len(replies[tag])
                _need(actual == ready[tag] and actual > 0, f"{tag} reported {ready[tag]} orders and wrote {actual}")
            return replies

    seats = [2, 5]
    try:
        session.reader.game_running = lambda: False
        until("ready", 30)
        session.play()
        until("launching", 120)
        run_dir = session.reader.run_dir
        folder = env.mods_dir() / solo.MOD_NAME
        _need(folder.is_relative_to(root) and (folder / f"{solo.MOD_NAME}.modinfo").is_file(),
              f"no mod at {folder}")
        expected = solo.helper_payload()
        changed = [name for name, text in expected.items()
                   if not (folder / name).is_file() or (folder / name).read_text(encoding="utf-8") != text]
        _need(not changed, f"missing or changed mod files: {changed[:4]}")
        _need({p.name for p in folder.iterdir()} == set(expected), f"unexpected files at {folder}")
        _need(solo.settings_db().is_relative_to(root) and solo.settings_db().is_file(),
              f"no settings at {solo.settings_db()}")
        # The game's side, from its log: a game was loaded, then a rival's board.
        session.reader.game_running = lambda: True
        with (env.logs_dir() / "Automation.log").open("a", encoding="utf-8", newline="\n") as log:
            log.write("CIVVISJSON " + json.dumps({
                "ctx": "solo", "kind": "solo_game", "run": run_dir.name, "turn": 1,
                "seats": seats, "lineup": "mixed", "person": 0, "max_turns": 500}) + "\n")
            log.flush()
            until("single_playing", 60)
            rival = modinstall.hotseat_seat_tag(run_dir.name, seats[0])
            for event in state["events"]:
                log.write("CIVVISJSON " + json.dumps(dict(event, run=rival), sort_keys=True) + "\n")
        count = len(answer([rival])[rival])

        targets = _workshop_targets()
        names = _load_workshop(state, run_dir, targets, timeout_s)
        replies = answer(list(names))
        session.stop()
        until("stopped", 120)
        _need(hotseat.read_current() is None, "the program left its record behind")
        with closing(sqlite3.connect(run_dir / "orders.sqlite", timeout=10)) as db:
            beats = db.execute("SELECT count(*) FROM harness").fetchone()[0]
        _need(beats == 0, "its beat is still there, so the game would wait for it")
        _need(solo.remove() and not folder.exists() and not solo.remove(), f"could not remove {folder}")
        for tag, name in names.items():
            print(_check_planner(run_dir / tag, name, targets[name], replies[tag]), flush=True)
        return (f"{' -> '.join(seen)}; {len(expected)} mod files in {folder.name}, "
                f"{len(seats)} rivals' engines, {count} orders for a recorded board, "
                f"then {len(names)} Workshop planners on reload, "
                "nothing left running, and the mod removed again")
    finally:
        child = session.reader.child
        if child is not None and child.poll() is None:
            child.kill()


def _check_window_play(state: dict, root: Path, orders_bin: str | None) -> str:
    """The window's Play with no display and no game (`civvis_play_app.Session`,
    what the window's buttons drive): Play starts the harness as the window
    does, its install is seen, the game is asked for (a stand-in takes the
    request: nothing is launched), and Stop ends the harness.

    The session is told no game runs, so this passes beside somebody's own
    game; the harness child still reads the real process table, as it must.
    """
    import civvis_play_app as window  # noqa: PLC0415

    env, modinstall, hotseat = state["env"], state["modinstall"], state["hotseat"]
    asked: list = []

    def stand_in(run_dir) -> str:  # noqa: ANN001
        asked.append(run_dir)
        return "stand-in"

    session = window.Session(root / "runs", window.Options(), start_game=stand_in,
                             extra_flags=["--orders-bin", orders_bin] if orders_bin else [])
    session.reader.game_running = lambda: False
    seen: list[str] = []

    def until(phase: str, seconds: float) -> None:
        deadline = time.monotonic() + seconds
        while True:
            session.take(session.reader.read())
            now = session.view().phase
            if not seen or seen[-1] != now:
                seen.append(now)
            if now == phase:
                return
            if time.monotonic() > deadline or now in ("failed", "permission", "busy", "broken"):
                raise Failed(f"the window went {' -> '.join(seen)}, not to {phase}: "
                             + " | ".join((session.own_output() + session.snapshot.log_tail)[-6:]))
            time.sleep(0.3)

    try:
        until("ready", 30)
        session.play()
        until("launching", 120)
        _need(len(asked) == 1 and asked[0] == session.reader.run_dir,
              f"the game was asked for {len(asked)} times")
        run_dir = session.reader.run_dir
        command = " ".join(window.harness_command(session.options, run_dir.name))
        installed = json.loads((run_dir / "config.json").read_text(encoding="utf-8"))
        _need(installed.get("RequireHarness") is True and window.MANUAL_LOBBY in command,
              f"the window's harness is not the person-facing install: {command}")
        current = hotseat.read_current() or {}
        _need(current.get("tag") == run_dir.name and current.get("manual_lobby") is True
              and hotseat.harness_alive(current.get("pid", -1)),
              f"the record does not name the window's harness: {current}")
        target = modinstall.install_dir()
        _need(target.is_relative_to(root) and target.is_dir(), f"no mod at {target}")
        session.stop()
        # Capture the immediate "stopping" phase before polling: a fast clean
        # shutdown can exit before the first `reader.read()` returns.
        stopping_phase = session.view().phase
        if not seen or seen[-1] != stopping_phase:
            seen.append(stopping_phase)
        until("stopped", 120)
        if env.game_pids():
            modinstall.uninstall()  # left in place beside a running game, as it should be
        _need(not target.exists(), "the harness ended with Civ VI closed and left its mod")
        _need(hotseat.read_current() is None, "the harness left its record behind")
        return (f"{' -> '.join(seen)}; the harness ran `{window.MANUAL_LOBBY} "
                f"{' '.join(session.options.flags())}`, the game was asked for once, "
                "Stop ended it and the mod is gone")
    finally:
        child = session.reader.child
        if child is not None and child.poll() is None:
            child.kill()


if __name__ == "__main__":
    raise SystemExit(main())
