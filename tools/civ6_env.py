#!/usr/bin/env python3
"""Locate a Civilization VI installation and the user directory it actually reads.

Everything that grounds CIVVIS against the real game -- log tailing, option
flipping, mod installation, save inspection -- needs one thing first: the right
directory. On macOS that is not obvious. The game keeps two user directories
with the same name nested inside each other::

    ~/Library/Application Support/Sid Meier's Civilization VI/           <- legacy
    ~/Library/Application Support/Sid Meier's Civilization VI/
        Firaxis Games/Sid Meier's Civilization VI/                       <- live

Both hold an ``AppOptions.txt``, both hold a ``Logs/``. An install that was
played years ago leaves a fully populated legacy directory, so picking the
wrong one looks like it worked -- the file parses, the flag writes, and the
game reads none of it. That failure mode is silent and costs an entire
debugging session, because a tuner that never opens its port is
indistinguishable from a tuner the platform does not support.

This module resolves the live directory by asking which one the game most
recently wrote, and falls back to the nested layout when neither has been
touched.

Windows (Steam only) is resolved by its own functions further down, behind
``on_windows()``, so nothing a macOS host resolves changes. Its user
directories are measured (2026-12-16, see ``windows_live_dir``); what is still
owed is listed in docs/CIV6_HOTSEAT_RELEASE.md. Epic Games and Linux/Proton
installs are out of scope.
"""

from __future__ import annotations

import functools
import os
import re
import signal
import subprocess
import sys
from pathlib import Path

STEAM_APP_ID = "289070"

SUPPORT = Path.home() / "Library/Application Support"
LEGACY_USER_DIR = SUPPORT / "Sid Meier's Civilization VI"
NESTED_USER_DIR = LEGACY_USER_DIR / "Firaxis Games/Sid Meier's Civilization VI"

INSTALL_CANDIDATES = (
    SUPPORT / "Steam/steamapps/common/Sid Meier's Civilization VI",
    Path("/Applications/Sid Meier's Civilization VI"),
    # Windows, where a second Steam library is the common case. Carried here
    # rather than in each tool: `civ6_fidelity.py` shipped a Windows-only list
    # of its own and could not find an install on any machine in this fleet.
    Path(r"C:\Program Files (x86)\Steam\steamapps\common\Sid Meier's Civilization VI"),
    Path(r"C:\Program Files\Steam\steamapps\common\Sid Meier's Civilization VI"),
    Path(r"D:\SteamLibrary\steamapps\common\Sid Meier's Civilization VI"),
    Path(r"E:\SteamLibrary\steamapps\common\Sid Meier's Civilization VI"),
)

#: Environment variables that name an install, most specific first. Two names
#: are honoured because two were already in use -- `civ6_fidelity.py` and
#: `civ6_type_names.py` documented `$CIV6_DIR` while everything else used
#: `$CIV6_INSTALL` -- and silently dropping either would break whatever is
#: already exporting it.
INSTALL_ENV_VARS = ("CIV6_INSTALL", "CIV6_DIR")

# Where the shipped rules database lives inside the macOS app bundle. The
# fidelity audit wants this path, not the bundle root.
ASSETS_SUBPATH = "Civ6.app/Contents/Assets"

#: The directory whose presence proves a path is a gameplay-database root.
GAMEPLAY_DATA = "Base/Assets/Gameplay/Data"


def install_dir(explicit: str | os.PathLike | None = None) -> Path:
    """The installation root (the directory holding ``Civ6.app``)."""
    named = [explicit, *(os.environ.get(name) for name in INSTALL_ENV_VARS)]
    for candidate in filter(None, named):
        path = Path(candidate)
        if path.is_dir():
            return path
    if on_windows():
        # Every Steam library the client knows, before the fixed guesses below.
        for path in windows_install_candidates():
            if path.is_dir():
                return path
    for path in INSTALL_CANDIDATES:
        if path.is_dir():
            return path
    raise SystemExit(
        "Civilization VI install not found; set $"
        + " or $".join(INSTALL_ENV_VARS)
    )


def assets_dir(explicit: str | os.PathLike | None = None) -> Path:
    """The gameplay-database root that ``civ6_fidelity.py`` audits against.

    A path that is *already* the assets root resolves to itself, so ``--civ6``
    keeps working whether it names the install or the bundle interior: an
    explicit directory is what ``install_dir`` returns, and an assets root has
    no ``Civ6.app`` nested inside it to descend into. An earlier draft of this
    added a branch for that case; a planted defect proved the branch changed
    no answer, so it is a comment instead of code.
    """
    root = install_dir(explicit)
    nested = root / ASSETS_SUBPATH
    return nested if (nested / GAMEPLAY_DATA).is_dir() else root


def user_dir() -> Path:
    """The user directory the game actually reads and writes.

    Chosen by recency of ``AppOptions.txt``: the running game rewrites its
    options on launch and on exit, so the live directory is always the freshly
    stamped one. When neither has been written -- a machine where the game has
    never run -- the nested layout is the modern one and wins.
    """
    if override := os.environ.get("CIV6_USER_DIR"):
        return Path(override)
    if on_windows():
        return windows_live_dir()
    stamps = []
    for candidate in (NESTED_USER_DIR, LEGACY_USER_DIR):
        options = candidate / "AppOptions.txt"
        if options.is_file():
            stamps.append((options.stat().st_mtime, candidate))
    if stamps:
        return max(stamps)[1]
    return NESTED_USER_DIR


def logs_dir() -> Path:
    return user_dir() / "Logs"


def mods_dir() -> Path:
    if on_windows() and not os.environ.get("CIV6_USER_DIR"):
        return windows_documents_user_dir() / "Mods"
    return user_dir() / "Mods"


#: Names the user Mods folder outright: a test's scratch folder, or a layout
#: this module does not know. An empty value means "none".
USER_MODS_ENV = "CIV6_USER_MODS"

#: The macOS port's documents directory: the game keeps `Saves`,
#: `HallofFame.sqlite` and `ModUserData` here, and made the `Mods` folder
#: beside them itself. Neither the legacy root nor the live options directory.
MACOS_DOCUMENTS_DIR = LEGACY_USER_DIR / "Sid Meier's Civilization VI"


def scanned_user_mods_dir() -> Path | None:
    """The user Mods folder this build scans at launch, or None.

    Measured on macOS, 2026-12-04 (Civ VI 1.0.12.54, three launches, Modding.log
    and Mods.sqlite kept in `~/civvis-civ6-runs/hotseat/app-live/mods-probe*`):
    one probe mod in each of the three folders named `Mods` under the game's
    user tree, and the game loaded exactly one, the documents directory's::

        Loading Mod - ~/Library/Application Support/Sid Meier's Civilization VI/
            Sid Meier's Civilization VI/Mods/CivvisModsProbe2/CivvisModsProbe2.modinfo

    Not the legacy root's `Mods` and not `mods_dir()` (the live options
    directory has no such folder and one made there is ignored). With
    `EnabledByDefault` the mod was a target mod at the main menu and its
    FrontEnd action ran, with nothing pressed; rewritten (a new name, one more
    file) it was reloaded by the next launch with `Mods.sqlite` left in place.

    None on Windows (unmeasured: `mods_dir()` is the conventional folder there
    and `mod_install_candidates` lists it), and None when the install or the
    user directory is named by the environment: a caller pointing the tools at
    a tree of its own (the self-check, a test) gets nothing outside that tree.

    Neither the folder nor the documents directory need exist. On a Mac where
    the game has never been started there is no documents directory yet, and a
    mod written there beforehand is loaded by that first start (measured
    2026-12-04 with the game started against an empty scratch home,
    `fresh-home-20261204T1025Z`: with nothing there the first start makes
    `HallofFame.sqlite`, `Mods` and `ModUserData` in it; with only `Mods/<mod>`
    made beforehand it logs `Loading Mod`, lists the mod as a target mod, runs
    its FrontEnd action and makes the rest around it).
    """
    if USER_MODS_ENV in os.environ:
        named = os.environ[USER_MODS_ENV]
        return Path(named) if named else None
    if sys.platform != "darwin" or on_windows():
        return None
    if os.environ.get("CIV6_USER_DIR") or any(os.environ.get(name) for name in INSTALL_ENV_VARS):
        return None
    return MACOS_DOCUMENTS_DIR / "Mods"


def windows_fallback_mods_dir() -> Path | None:
    """User-writable `Mods` folder on Windows for non-admin installs where
    `Program Files (x86)\\...\\DLC` refuses writes without UAC elevation.

    Returns None off Windows, when disabled via `CIV6_USER_MODS=""`, or when a
    caller overrode `CIV6_INSTALL`/`CIV6_DIR` without `CIV6_USER_DIR` (so a
    scratch install test never touches the real Documents folder).
    """
    if not on_windows():
        return None
    if USER_MODS_ENV in os.environ:
        named = os.environ[USER_MODS_ENV]
        return Path(named) if named else None
    if any(os.environ.get(name) for name in INSTALL_ENV_VARS) and not os.environ.get("CIV6_USER_DIR"):
        return None
    return mods_dir()


def saves_dir() -> Path:
    if sys.platform == "darwin" and not on_windows() and not os.environ.get("CIV6_USER_DIR"):
        return MACOS_DOCUMENTS_DIR / "Saves"
    if on_windows() and not os.environ.get("CIV6_USER_DIR"):
        return windows_documents_user_dir() / "Saves"
    return user_dir() / "Saves"


# ------------------------------------------------------------------- options


def read_option(path: Path, key: str) -> str | None:
    """Value of a ``Key Value`` line, or None when the key is absent."""
    if not path.is_file():
        return None
    for line in path.read_text(errors="replace").splitlines():
        parts = line.strip().split(None, 1)
        if parts and parts[0] == key:
            return parts[1].strip() if len(parts) == 2 else ""
    return None


def set_options(path: Path, changes: dict[str, object]) -> dict[str, tuple]:
    """Rewrite ``Key Value`` lines in place. Returns {key: (old, new)} for changes.

    Only keys already present are rewritten -- these files are the game's own,
    and a key it does not define is one this version does not honour, so adding
    it would quietly do nothing while looking like success. Missing keys are
    reported with an ``old`` of None so a caller can complain.
    """
    if not path.is_file():
        raise SystemExit(f"options file not found: {path}")
    text = path.read_text(errors="replace")
    applied: dict[str, tuple] = {}
    for key, value in changes.items():
        pattern = re.compile(rf"(?m)^({re.escape(key)})[ \t]+(\S*)[ \t]*$")
        match = pattern.search(text)
        if not match:
            applied[key] = (None, value)
            continue
        old = match.group(2)
        if old != str(value):
            text = pattern.sub(f"{key} {value}", text, count=1)
            applied[key] = (old, value)
    path.write_text(text)
    return applied


def _game_pids_from_ps(text: str) -> list[int]:
    """Extract real Civ VI executables from ``ps`` output, not argument text."""
    pids = []
    for line in text.splitlines():
        fields = line.strip().split(None, 1)
        if len(fields) != 2 or not fields[0].isdigit():
            continue
        # The application bundle lives below `Application Support`, so command
        # lines cannot be tokenized on whitespace.  Match the executable path
        # component instead; `osascript ... process "Civ6_Exe_Child"` has no
        # slash before the name and is deliberately excluded.
        if re.search(r"/Civ6_Exe(?:_Child)?(?:\s|$)", fields[1]):
            pids.append(int(fields[0]))
    return pids


#: Seconds a `ps` may take before the answer is treated as unknown. A process
#: listing that has not returned in ten seconds is not slow, it is stuck.
GAME_PIDS_TIMEOUT_S = 10.0

#: The last listing that did return, so a stuck `ps` cannot be read as "no
#: game". See `game_pids`.
_LAST_GAME_PIDS: list[int] = []
_REAL_SUBPROCESS_RUN = subprocess.run
_MACOS_LIBPROC = None
_MACOS_GAME_PATH_RE = re.compile(r"/Civ6_Exe(?:_Child)?$")


def _macos_game_pids_libproc() -> list[int] | None:
    """In-process macOS game PID discovery via `libSystem` (`proc_listpids` +
    `proc_pidpath`). Avoids spawning `/bin/ps` (~25 ms CPU/fork) on every poll.
    Returns None if libproc is unavailable so caller can fall back to `ps`."""
    global _MACOS_LIBPROC
    try:
        import ctypes  # noqa: PLC0415

        if _MACOS_LIBPROC is None:
            lib = ctypes.CDLL("/usr/lib/libSystem.B.dylib")
            lib.proc_listpids.argtypes = [ctypes.c_uint32, ctypes.c_uint32,
                                          ctypes.c_void_p, ctypes.c_int]
            lib.proc_listpids.restype = ctypes.c_int
            lib.proc_pidpath.argtypes = [ctypes.c_int, ctypes.c_void_p, ctypes.c_uint32]
            lib.proc_pidpath.restype = ctypes.c_int
            _MACOS_LIBPROC = lib
        lib = _MACOS_LIBPROC
        nbytes = lib.proc_listpids(1, 0, None, 0)  # PROC_ALL_PIDS = 1
        if nbytes <= 0:
            return None
        count = (nbytes // 4) + 64
        arr = (ctypes.c_int * count)()
        got = lib.proc_listpids(1, 0, arr, ctypes.sizeof(arr))
        if got <= 0:
            return None
        buf = ctypes.create_string_buffer(4096)
        pids: list[int] = []
        for i in range(got // 4):
            pid = arr[i]
            if pid <= 0:
                continue
            plen = lib.proc_pidpath(pid, buf, 4096)
            if plen > 0 and _MACOS_GAME_PATH_RE.search(buf.value.decode("utf-8", "replace")):
                pids.append(pid)
        return sorted(pids)
    except Exception:
        return None


def game_processes(timeout_s: float = GAME_PIDS_TIMEOUT_S) -> list[tuple[int, str]]:
    """`(pid, executable_name)` for each running Civ VI game process.

    On Windows, matches both DirectX 11 (`CivilizationVI.exe`) and DirectX 12
    (`CivilizationVI_DX12.exe`) case-insensitively via the Toolhelp snapshot.
    On macOS/POSIX, matches `Civ6_Exe` / `Civ6_Exe_Child`.
    """
    if on_windows():
        wanted = {exe.lower() for exe in WINDOWS_GAME_EXES}
        try:
            return [(pid, name) for pid, name in windows_processes()
                    if name.lower() in wanted]
        except OSError:
            return []
    return [(pid, "Civ6_Exe_Child") for pid in game_pids(timeout_s=timeout_s)]


def game_pids(timeout_s: float = GAME_PIDS_TIMEOUT_S) -> list[int]:
    """PIDs of the running game (never Steam, a launcher shim, or a query helper).

    `pgrep -f Civ6_Exe` is unsafe here: the popup watchdog periodically asks
    System Events about process ``Civ6_Exe_Child``, and `pgrep` therefore saw its
    own short-lived `osascript` child as a game.  That made a clean restart look
    like a competing live run.  Inspect the executable token instead.

    ⚠⚠⚠ THIS RAN WITH NO TIMEOUT, IN THE LOOP THAT DRIVES THE GAME.
    `watch.follow` calls it on EVERY poll, so an unbounded `ps` is an unbounded
    hang in that loop. The bound is the point of this function's shape.

    ⚠ WHAT IT DID *NOT* DO, CORRECTING #2700's OWN CLAIM. That commit said this
    call hung a game at turn 8 (run `civvis-20260828T160200Z`), on the strength
    of a traceback ending here after the wedge watchdog's SIGINT. That was wrong
    reasoning and the evidence refuted it the same afternoon: run
    `civvis-20260828T165926Z` wedged at turn 74 on a build carrying this
    timeout, its traceback ended HERE AGAIN, and `[env] ps did not answer`
    appears **zero** times in its log. So `ps` never reached ten seconds; the
    interrupt simply lands wherever the process happens to be, and a poll loop
    spends much of its wall time inside `subprocess.run`. A traceback at the
    moment of SIGINT names a location, not a cause.

    Both wedges were the end-turn deadlock instead: a unit CIVVIS did not
    mention, kept off explore automation by the guard, with no disposition at
    all, so Civilization VI would not end the turn (#2702, and #2703 for the
    civilian half). Turn 74's last orders event reads `guarded=1` and the log
    ends `blocked -> dismissed -> blocked` on `ENDTURN_BLOCKING_UNITS`.

    The timeout stays, on its own merits: an unbounded subprocess inside the
    driving loop is a hazard whether or not it has fired yet.

    ⚠⚠ A TIMEOUT MUST NOT RETURN THE EMPTY LIST. `watch.follow` reads
    ``if not env.game_pids()`` as **"game exited"** and ends the attempt, so an
    empty answer to a question we could not ask would throw away a live game —
    trading a hang for a silent loss, which is worse. A timed-out probe is
    UNKNOWN, and the honest answer to unknown is the last listing that did
    return; a game that really has gone is still caught by the next successful
    poll, by the stall timer, and by the wedge watchdog.

    `OSError` keeps returning ``[]``: no `ps` on this host is a real answer,
    not an unanswered question.

    On Windows there is no `ps`; the process table is read in-process
    (`windows_processes`) and matched on the executable names in
    `WINDOWS_GAME_EXES`. A failed or incomplete Toolhelp read leaves the
    last successful listing in place.
    """
    global _LAST_GAME_PIDS
    if on_windows():
        wanted = {exe.lower() for exe in WINDOWS_GAME_EXES}
        try:
            _LAST_GAME_PIDS = [pid for pid, name in windows_processes()
                               if name.lower() in wanted]
        except OSError:
            pass
        return list(_LAST_GAME_PIDS)
    # Use zero-fork libproc on macOS unless a test mocked `subprocess.run`.
    if sys.platform == "darwin" and subprocess.run is _REAL_SUBPROCESS_RUN:
        fast = _macos_game_pids_libproc()
        if fast is not None:
            _LAST_GAME_PIDS = fast
            return list(_LAST_GAME_PIDS)
    try:
        out = subprocess.run(
            ["ps", "-axo", "pid=,command="], capture_output=True, text=True,
            timeout=timeout_s,
        ).stdout
    except subprocess.TimeoutExpired:
        print(f"[env] ps did not answer in {timeout_s:g}s; keeping the last "
              f"known game pids {_LAST_GAME_PIDS} rather than reporting none",
              flush=True)
        return list(_LAST_GAME_PIDS)
    except OSError:
        return []
    _LAST_GAME_PIDS = _game_pids_from_ps(out)
    return list(_LAST_GAME_PIDS)


def request_macos_quit() -> bool:
    """Ask Civ VI's own macOS menu to quit, without escalating a process.

    The direct child executable is not a normal scriptable application, so a
    bare Apple event or Command-Q can be swallowed by its render loop.  Its
    accessibility menu remains available and exposes ``Quit Civilization VI``.
    This is deliberately just a normal UI quit request: callers must still
    verify that the process actually left, and must never turn a refusal into
    SIGKILL.
    """
    if sys.platform != "darwin":
        return False
    script = '''tell application "System Events"
    tell process "Civ6_Exe_Child"
        if exists menu bar item 2 of menu bar 1 then
            click menu item "Quit Civilization VI" of menu 1 of menu bar item 2 of menu bar 1
            return true
        end if
    end tell
end tell
return false'''
    try:
        done = subprocess.run(
            ["osascript", "-e", script], capture_output=True, text=True,
            timeout=5,
        )
    except (OSError, subprocess.SubprocessError):
        return False
    return done.returncode == 0 and done.stdout.strip().lower() == "true"


def confirm_exit_dialog() -> bool:
    """Answer Civilization VI's EXIT TO DESKTOP confirmation. True when clicked.

    ★★★★★ THE POLITE QUIT ASKS A QUESTION AND NOTHING WAS ANSWERING IT.

    `request_macos_quit()` clicks *Quit Civilization VI* in the game's own menu.
    From the main menu that exits. From inside a game -- or the Create Game
    screen -- it raises an in-engine modal instead: **EXIT TO DESKTOP / "Are you
    sure you want to exit the game?" / OK · Cancel**. The SIGTERM that follows
    cannot get through a modal, and `quit_game` rightly refuses to escalate to
    SIGKILL, so the process sits there and the supervisor reports
    `LANE STALLED ... it needs an operator`. Measured 2026-09-10: it needed one
    twice, and both times the entire fix was a single click.

    The reading lives in `civ6_play`, with the other screen readers, and is
    imported HERE at call time: `civ6_play` imports this module, so a top-level
    import would be a cycle -- and this module is the dependency-free one that
    merely locates an installation, which a host with no capture grant must
    still be able to ask.
    """
    try:
        import civ6_play  # noqa: PLC0415 - call-time, to avoid an import cycle
    except ImportError:
        return False
    try:
        return civ6_play.confirm_exit_dialog()
    except Exception as error:  # a quit path must never raise
        print(f"[env] could not answer the exit confirmation: {error}",
              file=sys.stderr, flush=True)
        return False


#: ★ HOW LONG THE MENU QUIT GETS TO CLOSE THE GAME BY ITSELF before the exit
#: confirmation is looked for. From the end-of-game screen, where every live
#: game quits, there is no confirmation: 12 of 12 games on 2026-10-05 exited
#: with it never answered and no SIGTERM refused. But the look came 1 s in, and
#: it is a screenshot plus two OCR passes; while systemstatusd spins a capture
#: times out, and 8 of those 12 spent ~15 s on a failed exit-dialog shot. The
#: 11:16Z game (civvis-20261005T110504Z) exited mid-shot, which then ran on
#: 3.3 s after the process was gone. The pid is polled every 0.2 s meanwhile.
#:
#: ⚠ AND PAST CIV'S OWN EXIT TIME. Civ VI takes 5-8 s to close after the menu
#: quit (5.2, 6.9, 7.3, 7.8 s measured on 2026-10-05), longer after a long game,
#: and the look, once started, holds the loop for its whole failed capture
#: (~15 s while systemstatusd spins). civvis-20261005T130519Z (268 turns) quit
#: from its end screen, looked at 3 s, and stopped at +22.9 s; the game had left
#: underneath the shot. In-game quits no longer raise the modal at all (the
#: control mod answers UserRequestClose), so the look is only for a quit from
#: the front end, and 12 s costs that rare case nothing it can feel.
EXIT_CONFIRM_AFTER_S = 12.0
#: The whole menu-quit window, looks included, before the SIGTERM path, wide
#: enough for several looks after the settle above.
NATIVE_QUIT_WINDOW_S = 20.0


def quit_game(timeout_s: float = 20.0) -> bool:
    """Stop the game if it is running. True when nothing is left running.

    The game rewrites its options files on exit, so any configuration change
    has to happen with the process down or it is overwritten.
    """
    import time

    if not game_pids():
        return True
    if on_windows():
        # ⚠ `os.kill(pid, SIGTERM)` on Windows is TerminateProcess: no quit
        # request, no chance to flush a save, exactly the hard kill the end of
        # this function refuses to escalate to. There is no menu quit here
        # either, so the honest answer is to leave the game to the person.
        print("[env] not stopping Civilization VI on Windows (it would be a hard "
              "kill); quit it from its own menu", file=sys.stderr, flush=True)
        return False
    # Prefer the application's own Quit menu where macOS exposes it.  It gives
    # the game a chance to flush options/save state before the longstanding
    # TERM fallback.  Leave most of the caller's bounded stop window for that
    # fallback; this is not a second, unbounded shutdown attempt.
    deadline = time.time() + timeout_s
    if request_macos_quit():
        quit_at = time.time()
        native_deadline = min(deadline, quit_at + NATIVE_QUIT_WINDOW_S)
        next_look = quit_at + EXIT_CONFIRM_AFTER_S
        asked = False
        looks = 0
        while time.time() < native_deadline:
            if not game_pids():
                print(f"[env] the game exited {time.time() - quit_at:.1f}s after the "
                      f"menu quit ({looks} confirmation look(s))", flush=True)
                return True
            # The menu quit raises a confirmation when it is used from inside a
            # game or the Create Game screen. Answer it once the game has had
            # `EXIT_CONFIRM_AFTER_S` to leave by itself, and again each second
            # while it stays. Without this the loop waits out its whole window for
            # a click nobody sends, the SIGTERM below cannot cross the modal, and
            # the lane stalls for an operator.
            if not asked and time.time() >= next_look:
                looks += 1
                asked = confirm_exit_dialog()
                next_look = time.time() + 1.0
                continue
            time.sleep(0.2)
    for pid in game_pids():
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
    while time.time() < deadline:
        if not game_pids():
            return True
        time.sleep(0.5)
    # A live Civilization VI process owns the player's save files.  Escalating
    # a normal termination request to SIGKILL can leave those files half-written
    # and turns a recoverable wedge into lost progress.  Report the refusal so
    # the caller can leave the game visible or use its normal UI, rather than
    # forcibly tearing down the process behind the operator's back.
    remaining = game_pids()
    if remaining:
        print(f"[env] Civilization VI did not exit after SIGTERM: {remaining}",
              file=sys.stderr, flush=True)
    return not remaining


def launch_game() -> None:
    """Ask Steam to start the game."""
    uri = f"steam://rungameid/{STEAM_APP_ID}"
    if on_windows():
        startfile = getattr(os, "startfile", None)
        if startfile is not None:
            startfile(uri)
            return
        subprocess.run(["cmd", "/c", "start", "", uri], check=False,
                       creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
        return
    subprocess.run(["open", uri], check=False)


# ------------------------------------------------------------------ Windows
#
# Measured against a Windows Civilization VI on 2026-12-16 (Steam, 1.0.12.74,
# DirectX 12, Windows 11 ARM64): the install folder, the two user folders and
# the process name. `tools/civvis_hotseat_app.py doctor` prints what each
# resolves to on a real
# machine, and docs/CIV6_HOTSEAT_RELEASE.md lists the measurements still owed.
# Steam only: an Epic Games install and Linux/Proton are out of scope.


def on_windows() -> bool:
    """The switch for this section. A function so the tests can drive the
    Windows resolution over fake trees on any host."""
    return sys.platform == "win32"


#: The documents directory, below Documents: Saves, Mods, HallofFame.sqlite and
#: ModUserData. Older builds may keep AppOptions.txt and Logs here as well.
WINDOWS_USER_SUBPATH = Path("My Games") / "Sid Meier's Civilization VI"
#: The live directory, below %LOCALAPPDATA%: AppOptions.txt, Logs, Mods.sqlite
#: and Cache. The same split, and the same folder names, as the macOS port's
#: `NESTED_USER_DIR` and `MACOS_DOCUMENTS_DIR`.
WINDOWS_LIVE_SUBPATH = Path("Firaxis Games") / "Sid Meier's Civilization VI"
#: Steam's `installdir` for app 289070, used when no app manifest names one.
STEAM_INSTALL_NAME = "Sid Meier's Civilization VI"
#: `Base\Binaries\Win64Steam\` in the depot: the DirectX 11 and 12 builds.
WINDOWS_GAME_EXES = ("CivilizationVI.exe", "CivilizationVI_DX12.exe")


def windows_documents_dir() -> Path:
    """The user's Documents folder, asked of the shell (CSIDL_PERSONAL).

    Documents is commonly redirected (OneDrive, a second drive), and a fixed
    `%USERPROFILE%\\Documents` would then name a folder the game never writes.
    """
    try:
        import ctypes  # noqa: PLC0415 - Windows only
        buffer = ctypes.create_unicode_buffer(260)
        # SHGetFolderPathW(hwnd, CSIDL_PERSONAL, token, SHGFP_TYPE_CURRENT, out)
        if ctypes.windll.shell32.SHGetFolderPathW(None, 5, None, 0, buffer) == 0 and buffer.value:
            return Path(buffer.value)
    except (AttributeError, OSError, ValueError):
        pass
    return Path(os.environ.get("USERPROFILE") or Path.home()) / "Documents"


def windows_user_dir_candidates(documents: Path | None = None,
                                environ: dict | None = None) -> list[Path]:
    """Every `My Games\\Sid Meier's Civilization VI` the game could be using:
    under the shell's Documents first, then the profile's and OneDrive's."""
    environ = os.environ if environ is None else environ
    roots = [documents if documents is not None else windows_documents_dir()]
    if environ.get("USERPROFILE"):
        roots.append(Path(environ["USERPROFILE"]) / "Documents")
    if environ.get("OneDrive"):
        roots.append(Path(environ["OneDrive"]) / "Documents")
    candidates: list[Path] = []
    for root in roots:
        candidate = root / WINDOWS_USER_SUBPATH
        if str(candidate).lower() not in {str(c).lower() for c in candidates}:
            candidates.append(candidate)
    return candidates


def windows_live_dir(environ: dict | None = None,
                     documents: list[Path] | None = None) -> Path:
    """The Windows folder the running game writes its options and logs in.

    `%LOCALAPPDATA%\\Firaxis Games\\Sid Meier's Civilization VI`, measured
    2026-12-16: AppOptions.txt, Logs\\Automation.log and Mods.sqlite were all
    there, and `Documents\\My Games\\Sid Meier's Civilization VI` held Saves,
    Mods and HallofFame.sqlite with no options file and no logs. Reading the
    logs in Documents left the harness deaf: the game reached turn 1 with the
    mod loaded and not one event was recorded.

    Where more than one could be it, the one holding the newest
    Logs\\Modding.log: the game writes that file at every start and nothing else
    does, while these tools write AppOptions.txt themselves, so a folder chosen
    wrongly once would go on looking like the freshest. With no log anywhere, the
    freshest AppOptions.txt, the rule macOS has; with neither, the live folder.
    """
    environ = os.environ if environ is None else environ
    documents = windows_user_dir_candidates() if documents is None else documents
    local = environ.get("LOCALAPPDATA")
    if not local and environ.get("USERPROFILE"):
        local = str(Path(environ["USERPROFILE"]) / "AppData" / "Local")
    candidates = ([Path(local) / WINDOWS_LIVE_SUBPATH] if local else []) + documents
    return (_freshest(candidates, str(Path("Logs") / "Modding.log"))
            or _freshest(candidates, "AppOptions.txt") or candidates[0])


def windows_documents_user_dir(candidates: list[Path] | None = None) -> Path:
    """The Windows folder that holds `Saves` and `Mods`: the candidate whose
    HallofFame.sqlite the game stamped last, else the shell's Documents one."""
    candidates = windows_user_dir_candidates() if candidates is None else candidates
    return _freshest(candidates, "HallofFame.sqlite") or candidates[0]


def _freshest(candidates: list[Path], name: str) -> Path | None:
    """The candidate holding the newest file `name` (the earlier one wins a
    tie), or None when none of them has it."""
    stamps = []
    for index, candidate in enumerate(candidates):
        held = candidate / name
        if held.is_file():
            stamps.append((held.stat().st_mtime, -index, candidate))
    return max(stamps)[2] if stamps else None


def app_options_path() -> Path:
    """The AppOptions.txt the game reads (both platforms)."""
    return user_dir() / "AppOptions.txt"


_VDF_TOKEN = re.compile(r'"((?:[^"\\]|\\.)*)"|([{}])|//[^\n]*')


def parse_vdf(text: str) -> dict:
    """Valve's KeyValues text, the format of `libraryfolders.vdf` and
    `appmanifest_*.acf`: quoted keys, quoted values or `{ }` blocks, `\\`
    escapes, `//` comments. Platform conditionals (`[$WIN32]`) are ignored."""
    stack: list[dict] = [{}]
    key: str | None = None
    for match in _VDF_TOKEN.finditer(text):
        quoted, brace = match.group(1), match.group(2)
        if brace == "{":
            child: dict = {}
            if key is not None:
                stack[-1][key] = child
            stack.append(child)
            key = None
        elif brace == "}":
            if len(stack) > 1:
                stack.pop()
            key = None
        elif quoted is not None:
            value = re.sub(r"\\(.)", lambda m: {"n": "\n", "t": "\t"}.get(m.group(1), m.group(1)),
                           quoted)
            if key is None:
                key = value
            else:
                stack[-1][key] = value
                key = None
    return stack[0]


def _vdf_get(table: object, name: str):
    """A KeyValues lookup; Valve's keys are case-insensitive."""
    if not isinstance(table, dict):
        return None
    return next((value for key, value in table.items() if key.lower() == name.lower()), None)


def _read_vdf(path: Path) -> dict:
    try:
        return parse_vdf(path.read_text(encoding="utf-8", errors="replace"))
    except OSError:
        return {}


def windows_steam_roots(environ: dict | None = None, read_registry: bool = True) -> list[Path]:
    """Steam installations: what the registry says (per user, then machine),
    then the two Program Files defaults."""
    environ = os.environ if environ is None else environ
    roots: list[Path] = []
    if read_registry:
        roots += _registry_steam_paths()
    for variable in ("ProgramFiles(x86)", "ProgramFiles"):
        if environ.get(variable):
            roots.append(Path(environ[variable]) / "Steam")
    unique: list[Path] = []
    for root in roots:
        if str(root).lower() not in {str(r).lower() for r in unique}:
            unique.append(root)
    return unique


def _registry_steam_paths() -> list[Path]:
    try:
        import winreg  # noqa: PLC0415 - Windows only
    except ImportError:
        return []
    found = []
    for hive, key, value in (
            (winreg.HKEY_CURRENT_USER, r"Software\Valve\Steam", "SteamPath"),
            (winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Valve\Steam", "InstallPath"),
            (winreg.HKEY_LOCAL_MACHINE, r"SOFTWARE\Valve\Steam", "InstallPath")):
        try:
            with winreg.OpenKey(hive, key) as handle:
                path, _ = winreg.QueryValueEx(handle, value)
        except OSError:
            continue
        if isinstance(path, str) and path:
            found.append(Path(path))
    return found


def steam_libraries(steam_root: Path) -> list[Path]:
    """Every Steam library one installation knows: itself, then each library
    in `steamapps/libraryfolders.vdf`, in the current nested layout
    (`"1" { "path" "D:\\SteamLibrary" ... }`) or the older flat one
    (`"1" "D:\\SteamLibrary"`)."""
    libraries = [Path(steam_root)]
    folders = _vdf_get(_read_vdf(Path(steam_root) / "steamapps" / "libraryfolders.vdf"),
                       "libraryfolders")
    for key, value in (folders or {}).items():
        if not key.isdigit():
            continue
        path = _vdf_get(value, "path") if isinstance(value, dict) else value
        if isinstance(path, str) and path:
            library = Path(path)
            if str(library).lower() not in {str(known).lower() for known in libraries}:
                libraries.append(library)
    return libraries


def steam_app_dir(library: Path, app_id: str = STEAM_APP_ID) -> Path:
    """Where one library keeps the game: the `installdir` its app manifest
    names, or the depot's default folder name."""
    manifest = Path(library) / "steamapps" / f"appmanifest_{app_id}.acf"
    name = _vdf_get(_vdf_get(_read_vdf(manifest), "AppState"), "installdir")
    return Path(library) / "steamapps" / "common" / (name or STEAM_INSTALL_NAME)


def windows_install_candidates(steam_roots: list[Path] | None = None) -> list[Path]:
    """The game's folder in every Steam library, libraries holding its app
    manifest first."""
    roots = windows_steam_roots() if steam_roots is None else steam_roots
    manifested, others = [], []
    for root in roots:
        for library in steam_libraries(root):
            candidate = steam_app_dir(library)
            seen = {str(c).lower() for c in manifested + others}
            if str(candidate).lower() in seen:
                continue
            has_manifest = (library / "steamapps" / f"appmanifest_{STEAM_APP_ID}.acf").is_file()
            (manifested if has_manifest else others).append(candidate)
    return manifested + others


#: What Steam's start options for the game open on Windows, in Steam's order
#: (its app data, read 2026-12-25). A choice kept with "always use this option"
#: is stored by its number here; `steam.exe -applaunch` ignores it and opens the first.
WINDOWS_START_OPTIONS = ("CivilizationVI_DX12.exe", "CivilizationVI.exe")


def _kept_start_option(table: object) -> str | None:
    """The number of the start option a player keeps for the game, from anywhere
    in one Steam user's `localconfig.vdf` (the app is named in several places)."""
    if not isinstance(table, dict):
        return None
    kept = _vdf_get(_vdf_get(table, STEAM_APP_ID), "DefaultLaunchOption")
    if isinstance(kept, dict) and kept:
        return next(iter(kept.values()))
    return next((found for child in table.values()
                 if (found := _kept_start_option(child)) is not None), None)


def windows_game_exe(steam_roots: list[Path] | None = None) -> Path | None:
    """The program Steam starts for this game: the DirectX version the player
    keeps in Steam, or Steam's first. None where Steam has not finished
    installing or updating the game, or the program is not there."""
    for root in windows_steam_roots() if steam_roots is None else steam_roots:
        for library in steam_libraries(root):
            manifest = library / "steamapps" / f"appmanifest_{STEAM_APP_ID}.acf"
            state = _vdf_get(_read_vdf(manifest), "AppState")
            if state is None:
                continue
            if _vdf_get(state, "StateFlags") != "4":  # fully installed, nothing under way
                return None
            users = sorted(Path(root).glob("userdata/*/config/localconfig.vdf"),
                           key=lambda path: path.stat().st_mtime, reverse=True)
            kept = next((found for path in users
                         if (found := _kept_start_option(_read_vdf(path))) is not None), "0")
            option = int(kept) if kept in ("0", "1") else 0
            exe = steam_app_dir(library) / "Base" / "Binaries" / "Win64Steam" / WINDOWS_START_OPTIONS[option]
            return exe if exe.is_file() else None
    return None


def start_windows_game(exe: Path) -> None:
    """Start the game's own program, as the Mac's `launcher.launch` does. Steam
    must be running: the game finds it through the two variables."""
    import ctypes  # noqa: PLC0415 - Windows only

    # The packaged program's folder of DLLs would be the game's too: Windows
    # hands a changed DLL directory on to the programs a process starts.
    dlls = ctypes.windll.kernel32
    dlls.SetDllDirectoryW(None)
    try:
        subprocess.Popen([str(exe)], cwd=str(exe.parent), stdin=subprocess.DEVNULL,
                         stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL,
                         env=dict(os.environ, SteamAppId=STEAM_APP_ID, SteamGameId=STEAM_APP_ID))
    finally:
        if getattr(sys, "_MEIPASS", None):
            dlls.SetDllDirectoryW(sys._MEIPASS)


def mod_install_candidates() -> list[tuple[str, Path | None, str]]:
    """(name, folder, evidence) for each place a mod could be installed.

    `tools/civ6_control/install.py` writes the first on both platforms, and on
    macOS the scanned user folder for a game a person plays (`--manual-lobby`).
    """
    try:
        dlc: Path | None = assets_dir() / "DLC"
    except SystemExit:
        dlc = None
    if on_windows():
        return [("install DLC", dlc, "measured on Windows 2026-12-16: scanned; primary "
                 "install.py target"),
                ("user Mods", mods_dir(), "UNMEASURED on Windows; automatic non-admin fallback "
                 "when install DLC refuses writes without UAC elevation")]
    return [("install DLC", dlc, "measured on macOS: scanned; this is where install.py writes "
             "an unattended run's mod (inside the signed app: App Management)"),
            ("documents Mods", scanned_user_mods_dir(),
             "measured on macOS 2026-12-04 (Modding.log): scanned, EnabledByDefault "
             "honoured, a rewritten mod reloaded with Mods.sqlite kept; this is where "
             "install.py writes the mod of a game a person plays (no permission needed)"),
            ("user Mods", mods_dir(), "measured on macOS: never scanned (install.py)"),
            ("Steam Workshop", macos_workshop_dir(),
             "measured on macOS 2026-11-29 (Modding.log): the game loads the items Steam "
             "says are subscribed from here; install.py does not write here (a "
             "subscription is Steam's to make)")]


def macos_workshop_dir() -> Path:
    """Where Steam keeps this game's subscribed Workshop items on macOS.

    Measured from the game's own Logs/Modding.log of 2026-11-29 on a MacBook Air
    (nine subscriptions): `Subscription Service - Detected 9 subscriptions`,
    then nine lines of the form
    `Loading Mod - <this folder>/871712879/MoreLenses.modinfo`, beside the 38
    it loaded from `../../../DLC`. The count matched the subscriptions, so a
    folder dropped here without a subscription is not known to be scanned.
    """
    return SUPPORT / "Steam" / "steamapps" / "workshop" / "content" / STEAM_APP_ID


# ------------------------------------------------- processes, on both systems
#
# ⚠ `os.kill(pid, 0)` IS NOT A LIVENESS PROBE ON WINDOWS. Signal 0 is
# `CTRL_C_EVENT` there, so Python sends a console control event instead of
# asking whether the process exists, and every other signal number is
# TerminateProcess. `pid_alive` asks the system properly on Windows; callers
# keep their own POSIX `os.kill(pid, 0)` and route only Windows here.


def pid_alive(pid: int) -> bool:
    """Whether `pid` names a running process (False for pids <= 0)."""
    try:
        pid = int(pid)
    except (TypeError, ValueError):
        return False
    if pid <= 0:
        return False
    if on_windows():
        return _windows_pid_alive(pid)
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        return True
    except OSError:
        return False
    return True


@functools.cache
def _windows_handle_api():
    import ctypes  # noqa: PLC0415 - Windows only
    from ctypes import wintypes  # noqa: PLC0415

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.OpenProcess.restype = wintypes.HANDLE
    kernel32.OpenProcess.argtypes = [wintypes.DWORD, wintypes.BOOL, wintypes.DWORD]
    kernel32.WaitForSingleObject.restype = wintypes.DWORD
    kernel32.WaitForSingleObject.argtypes = [wintypes.HANDLE, wintypes.DWORD]
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    return kernel32


def _windows_pid_alive(pid: int) -> bool:
    import ctypes  # noqa: PLC0415 - Windows only

    if not 0 < pid <= 0xFFFFFFFF:  # ctypes would truncate it to a different DWORD.
        return False
    kernel32 = _windows_handle_api()
    handle = kernel32.OpenProcess(0x100000, False, pid)  # SYNCHRONIZE
    if not handle:
        # Only ERROR_INVALID_PARAMETER says there is no such process.
        # An unreadable process must keep its lock.
        return ctypes.get_last_error() != 87
    try:
        # Exit code 259 is indistinguishable from STILL_ACTIVE. A signaled
        # handle (WAIT_OBJECT_0) establishes exit even for that code.
        return kernel32.WaitForSingleObject(handle, 0) != 0
    finally:
        kernel32.CloseHandle(handle)


@functools.cache
def _windows_process_api():
    """Bind Toolhelp once. ctypes keeps each POINTER target type alive,
    so declaring a new Entry on every poll leaks memory for the whole game."""
    import ctypes  # noqa: PLC0415 - Windows only
    from ctypes import wintypes  # noqa: PLC0415

    class Entry(ctypes.Structure):  # PROCESSENTRY32W
        _fields_ = [("dwSize", wintypes.DWORD), ("cntUsage", wintypes.DWORD),
                    ("th32ProcessID", wintypes.DWORD), ("th32DefaultHeapID", ctypes.c_size_t),
                    ("th32ModuleID", wintypes.DWORD), ("cntThreads", wintypes.DWORD),
                    ("th32ParentProcessID", wintypes.DWORD), ("pcPriClassBase", ctypes.c_long),
                    ("dwFlags", wintypes.DWORD), ("szExeFile", ctypes.c_wchar * 260)]

    kernel32 = ctypes.WinDLL("kernel32", use_last_error=True)
    kernel32.CreateToolhelp32Snapshot.restype = wintypes.HANDLE
    kernel32.CreateToolhelp32Snapshot.argtypes = [wintypes.DWORD, wintypes.DWORD]
    kernel32.Process32FirstW.argtypes = [wintypes.HANDLE, ctypes.POINTER(Entry)]
    kernel32.Process32NextW.argtypes = [wintypes.HANDLE, ctypes.POINTER(Entry)]
    kernel32.CloseHandle.argtypes = [wintypes.HANDLE]
    return kernel32, Entry


def windows_processes() -> list[tuple[int, str]]:
    """(pid, executable name) for every process, from a Toolhelp snapshot:
    in-process, so `game_pids` can be polled without spawning anything."""
    import ctypes  # noqa: PLC0415 - Windows only

    kernel32, Entry = _windows_process_api()
    snapshot = kernel32.CreateToolhelp32Snapshot(0x2, 0)  # TH32CS_SNAPPROCESS
    if not snapshot or snapshot == ctypes.c_void_p(-1).value:
        raise OSError(ctypes.get_last_error(), "CreateToolhelp32Snapshot failed")
    rows = []
    try:
        entry = Entry()
        entry.dwSize = ctypes.sizeof(Entry)
        more = kernel32.Process32FirstW(snapshot, ctypes.byref(entry))
        while more:
            rows.append((int(entry.th32ProcessID), entry.szExeFile))
            more = kernel32.Process32NextW(snapshot, ctypes.byref(entry))
        error = ctypes.get_last_error()
        if error != 18:  # ERROR_NO_MORE_FILES is the normal end of the snapshot.
            raise OSError(error, "Toolhelp process enumeration failed")
    finally:
        kernel32.CloseHandle(snapshot)
    return rows


def windows_command_lines(pid: int | None = None, timeout_s: float = 30.0) -> list[tuple[int, str]]:
    """(pid, command line) from WMI through PowerShell: one process, or all.

    Slow (a PowerShell start: 1-2 s, and 11 s on a loaded laptop), so only
    for the rare checks that must list every process, and for one process
    the system will not open (`process_command` reads the others directly).
    Empty when PowerShell cannot be run or does not answer in `timeout_s`.
    """
    query = "Get-CimInstance Win32_Process"
    if pid is not None:
        query += f" -Filter 'ProcessId={int(pid)}'"
    # UTF-8 without a byte-order mark: a BOM would glue itself to the first pid.
    script = ("[Console]::OutputEncoding = New-Object System.Text.UTF8Encoding $false; "
              f"{query} | ForEach-Object {{ [Console]::Out.WriteLine("
              "([string]$_.ProcessId) + ' ' + [string]$_.CommandLine) }")
    extra = {}
    if on_windows():
        extra["creationflags"] = getattr(subprocess, "CREATE_NO_WINDOW", 0)
    try:
        out = subprocess.run(["powershell", "-NoProfile", "-NonInteractive", "-Command", script],
                             capture_output=True, text=True, encoding="utf-8", errors="replace",
                             timeout=timeout_s, **extra).stdout
    except (OSError, subprocess.SubprocessError):
        return []
    rows = []
    for line in out.splitlines():
        head, _, command = line.strip().lstrip("\ufeff").partition(" ")
        if head.isdigit():
            rows.append((int(head), command))
    return rows


@functools.cache
def _windows_command_api():
    """Reuse the bindings and record type across processes, never a process's data."""
    import ctypes  # noqa: PLC0415 - Windows only
    from ctypes import wintypes  # noqa: PLC0415

    class UnicodeString(ctypes.Structure):
        _fields_ = [("Length", wintypes.USHORT), ("MaximumLength", wintypes.USHORT),
                    ("Buffer", ctypes.c_void_p)]

    query = ctypes.WinDLL("ntdll").NtQueryInformationProcess
    query.restype = ctypes.c_long
    query.argtypes = [wintypes.HANDLE, ctypes.c_int, ctypes.c_void_p,
                      wintypes.ULONG, ctypes.POINTER(wintypes.ULONG)]
    return query, UnicodeString


def windows_command_line(pid: int) -> str | None:
    """`pid`'s command line read from the process itself, or None when the
    system will not open it ("" for a pid that names no process).

    `NtQueryInformationProcess(ProcessCommandLineInformation)`, the text WMI
    reports, in well under a millisecond: on a Snapdragon X laptop it matched
    `windows_command_lines` for every process of the user's it was tried on
    (2026-12-05), once the trailing blank that one strips is stripped here too.
    """
    import ctypes  # noqa: PLC0415 - Windows only
    from ctypes import wintypes  # noqa: PLC0415

    if not 0 < pid <= 0xFFFFFFFF:
        return ""
    kernel32 = _windows_handle_api()
    query, UnicodeString = _windows_command_api()
    handle = kernel32.OpenProcess(0x1000, False, pid)  # PROCESS_QUERY_LIMITED_INFORMATION
    if not handle:
        # ERROR_INVALID_PARAMETER: no such process. Anything else (access
        # denied) is a process this user may not read: let WMI try.
        return "" if ctypes.get_last_error() == 87 else None
    try:
        size = wintypes.ULONG(0)
        query(handle, 60, None, 0, ctypes.byref(size))
        if size.value:
            buffer = ctypes.create_string_buffer(size.value)
            if query(handle, 60, buffer, size, ctypes.byref(size)) == 0:
                text = UnicodeString.from_buffer(buffer)
                if not text.Buffer or not text.Length:
                    return ""
                return ctypes.wstring_at(text.Buffer, text.Length // 2).rstrip()
        # A finished process can still have an open handle. Skip the
        # PowerShell fallback once Windows confirms it has exited.
        return None if _windows_pid_alive(pid) else ""
    finally:
        kernel32.CloseHandle(handle)


def windows_command_lines_fast() -> list[tuple[int, str]]:
    """Fast in-process `(pid, command_line)` listing on Windows using Toolhelp +
    `NtQueryInformationProcess` (<5 ms, no PowerShell WMI startup stall). Falls
    back to PowerShell WMI only if Toolhelp fails or is unavailable."""
    try:
        procs = windows_processes()
    except (OSError, AttributeError):
        return windows_command_lines()
    rows: list[tuple[int, str]] = []
    for pid, exe in procs:
        cmd = windows_command_line(pid)
        rows.append((pid, cmd if cmd is not None else exe))
    return rows


def process_command(pid: int) -> str:
    """The command line of `pid`, or "" when it cannot be read.

    POSIX asks `ps -o command= -p PID` exactly as the harness always has.
    Windows reads it from the process (`windows_command_line`) and starts
    PowerShell only for a process the system will not open. With PowerShell
    for every read, `--stop` wrote its request 3.7 and 11.0 s after it was
    run, most of it that one read; reading directly, 0.56-0.78 s.
    """
    try:
        pid = int(pid)
    except (TypeError, ValueError):
        return ""
    if on_windows():
        try:
            direct = windows_command_line(pid) if pid > 0 else ""
        except (OSError, AttributeError, ValueError):
            direct = None
        if direct is not None:
            return direct
        return next((command for found, command in windows_command_lines(pid)
                     if found == pid), "")
    try:
        return subprocess.run(["ps", "-o", "command=", "-p", str(pid)],
                              capture_output=True, text=True, timeout=5).stdout
    except (OSError, subprocess.SubprocessError):
        return ""


if __name__ == "__main__":
    print(f"install : {install_dir()}")
    print(f"assets  : {assets_dir()}")
    print(f"user    : {user_dir()}")
    print(f"logs    : {logs_dir()}")
    print(f"mods    : {mods_dir()}   (exists={mods_dir().is_dir()})")
    print(f"saves   : {saves_dir()}  (exists={saves_dir().is_dir()})")
    print(f"running : {game_pids() or 'no'}")
