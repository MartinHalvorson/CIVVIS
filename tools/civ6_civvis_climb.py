"""Play Civilization VI games back to back with CIVVIS deciding, until one is won.

The retired ladder walker (`civ6_climb.py`, in git history) climbed every rung but
never started a brain, so it could not host a CIVVIS-driven attempt. This does one
rung, repeatedly, with the decision loop attached, and keeps a ledger.

    python3 tools/civ6_civvis_climb.py --attempts 12

⚠ ONE HARNESS AT A TIME. There is one installation, one mod directory, one log and
one run lock. Two harnesses driving it interleave their installs and each reads the
other's events under its own run tag, which looks exactly like a flaky game. This
refuses to start when anything else holds the game, and always tears down its own
game before starting the next attempt — the game outlives the harness and keeps the
lock, so quitting Civ 6 is part of cleanup, not optional.

⚠ A WIN IS ONLY A WIN IF THE SETTINGS WERE WHAT WE ASKED FOR. The ledger records the
`seat` event read back from inside the game beside the outcome, because
`setup: "(absent)"` on this build means several requested settings never applied.

⚠⚠ AN ATTEMPT THAT NEVER STARTED A GAME IS NOT AN ATTEMPT. On 2026-07-31 a login
killed Steam mid-batch; `launcher.launch` then raised "the Steam client is not
running" on every remaining iteration, each one took twelve seconds, and the loop
spent attempts 14 through 24 in two minutes before printing "no win in the attempts
given" — a conclusion drawn from eleven games that were never played. It destroyed
the thirteen-attempt frozen-build batch the whole night's work was to be judged on.

The budget counts MEASUREMENTS, not iterations. A precondition failure waits and
retries; it does not spend a rung. This is the same defect as every instrument this
project has had to repair: a number that reports a result where nothing happened.
"""

from __future__ import annotations

import argparse
import errno
import hashlib
import collections
import json
import math
import os
import random
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from contextlib import ExitStack
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
RUN_ROOT = Path.home() / "civvis-civ6-runs" / "control"
# Where macOS ReportCrash writes `Civ6_Exe_Child-<stamp>.ips`. A native crash's
# stack lives only here, so a crashed segment copies its report beside its run.
CRASH_REPORTS = Path.home() / "Library" / "Logs" / "DiagnosticReports"
# How long a crash recovery waits for ReportCrash to write that report. It
# lands about a second after the process dies; the harness reaches recovery
# several seconds later, so this almost never waits at all.
CRASH_REPORT_WAIT_S = 10.0

# How often the popup backstop looks at the screen, in seconds. Tight because
# the operator watches this window and a leader portrait must not sit over it
# for seconds; safe at this rate because `popup_clear.py` refuses to click
# unless Civilization VI is frontmost AND the map is positively covered AND the
# harness has already recorded a turn. Named so the wiring test reads the value
# rather than repeating the literal — the two drifted apart once already.
POPUP_CLEAR_INTERVAL = "0.25"
LEDGER = Path.home() / "civvis-civ6-runs" / "civvis_ladder.jsonl"
DEFAULT_STRATEGY = ""

# A player process uninstalls the control mod during a signal-driven shutdown.
# Keep the climb's proof of which game it launched outside the game bundle so a
# surviving child can still be cleaned up after that uninstall has erased
# ``config.json`` and its RunTag.
CLEANUP_OWNERSHIP_FILE = "cleanup-ownership.json"

sys.path.insert(0, str(HERE))
from civ6_control import rival_mods  # noqa: E402
from civ6_control import (game_speed, gamelock, host_health, install, launcher,  # noqa: E402
                          live_pause, macos_input, macos_window, popup_clear,
                          restart_handoff)
import civ6_env as env  # noqa: E402
import computer_control as desktop_control  # noqa: E402
# The objective list is not restated here. This launcher's `--victory` is
# forwarded verbatim to `civ6_play.py --civvis-victory`, which forwards it
# verbatim to `civvis_orders --victory`; a second copy of the names is a second
# place for them to go stale, which is exactly how three of the six lanes stayed
# unreachable. `test_civ6_play.py` pins this list against the Rust const.
# The default is imported for the same reason the list is: this launcher used
# to declare its own, and the copies drifted (see `DEFAULT_CIVVIS_VICTORY`).
from civ6_play import DEFAULT_CIVVIS_VICTORY as DEFAULT_VICTORY  # noqa: E402
from civ6_play import ROMAN_LEADER, VICTORY_LANES, resolve_live_leader  # noqa: E402
from civ6_play import LADDER as DIFFICULTIES, RANDOM_LEADER  # noqa: E402
from civ6_play import LEADER_PICKER_LABELS  # noqa: E402
from civ6_play import OPTIONS as SETUP_OPTIONS  # noqa: E402
from civ6_play import read_policy_value  # noqa: E402
from civ6_play import FIRAXIS_SELF_PLAY_PREFIX, FIRAXIS_SELF_PLAY_ROOT  # noqa: E402
from civ6_play import VICTORY_TYPES, victories_off_policy  # noqa: E402
from civ6_difficulty_schedule import DifficultyBlocks, block_weights  # noqa: E402

# The map scripts `civ6_play` can drive the Create Game panel to. Taken from
# that module rather than restated here: a list copied into a second file is
# complete on the day it is written and silently wrong afterwards.
MAP_SCRIPTS = list(SETUP_OPTIONS["map_type"])
# The run's supplied binary can come from another checkout than this bridge.
# Reuse the same provenance and digest helpers the brain writes into
# `runtime_updates.jsonl`, so the human-facing climb log and the durable dossier
# cannot disagree about which program decided the game.
from civ6_brain import binary_provenance, binary_sha256  # noqa: E402
# The settler-capture detector: one module, imported here so the ladder row
# and the per-run dossier count the same captures the CLI does.
import civ6_settler_captures  # noqa: E402
import civ6_native_log_snapshot  # noqa: E402
import civ6_save_snapshot  # noqa: E402
import genes  # noqa: E402
import live_screen  # noqa: E402
import self_play_hour  # noqa: E402

#: Poll interval while waiting for retired helper processes (mirror / popup
#: clearer) to exit after SIGTERM. Tighter than 0.25s so fast exits do not
#: burn a quarter-second dead wait on every game boundary.
RETIRE_POLL_SECONDS = 0.05
#: Poll interval while waiting between attempts for a reserved self-play
#: benchmark hour hold to clear.
RESERVED_HOLD_POLL_SECONDS = 15.0

# Backoff between blocked starts. The first steps are short because the usual cause
# is a Steam client that is coming back up on its own; the last is long because if
# it is still down after four minutes a human has to do something, and a loop
# polling every fifteen seconds for an hour teaches nobody anything.
BLOCKED_BACKOFF_S = (15.0, 30.0, 60.0, 120.0, 240.0)


def start_ladder_backfill(
    logs: Path, worker: subprocess.Popen | None = None,
) -> subprocess.Popen | None:
    """Repair missing ledger rows without holding game startup.

    ★★★★★ RECORDING IS BEST-EFFORT AND NOTHING WAS COMING BACK FOR THE MISSES.
    `civ6_play.py` deliberately swallows a ladder-recording failure — a
    finished game must never be lost to a bookkeeping error, and the summary
    on disk is the evidence. That trade is only sound if something routinely
    replays what was skipped, and until now nothing did: on 2026-08-17 the
    runs directory held **41 summaries the live ledger had never seen**,
    spanning three days, and one of them was the project's first Settler
    victory (`civvis-20260816T054344Z`, turn 251, score 1022).
    `civ6_ladder.py check` had been reporting it the whole time, to nobody.

    The ledger on the verification seat reached 294 MB; reading it and the
    published snapshot took 1.3 s before any repair. The climb does not use
    this repair to decide what it starts. Overlap it with preflight or game
    setup and let the usual ledger lock serialize any writes. A detached
    worker can finish and release that lock even if the batch exits early.
    """
    if worker is not None and worker.poll() is None:
        return worker
    path = logs / "ladder-backfill.log"
    command = [sys.executable, "-u", str(HERE / "civ6_ladder.py"), "--runs",
               str(RUN_ROOT), "sync"]
    try:
        with path.open("ab") as out:
            return subprocess.Popen(command, stdin=subprocess.DEVNULL, stdout=out,
                                    stderr=subprocess.STDOUT, start_new_session=True,
                                    close_fds=True)
    except OSError as exc:
        print(f"ladder backfill could not start ({path}): {exc}", flush=True)
        return None


def stamp() -> str:
    return datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")


#: Host policy key: the prefix of every run tag this loop starts. A tournament
#: is defined by a tag range (`data/tournaments.json`: games from its `start`
#: tag, before its `end`), so a tournament played in single player needs its
#: games tagged into its own range: Tournament 6 runs from `civvis-t6-` to
#: `civvis-t7-`, and a plain `civvis-<stamp>` tag sorts before both, into
#: Tournament 5's range instead (operator 2026-11-22: finish Tournament 6 in
#: single player). Unset is the plain `civvis-` prefix.
TAG_PREFIX_POLICY_KEY = "CIVVIS_TAG_PREFIX"
TAG_PREFIX = re.compile(r"civvis-(?:t\d+-)?")


def run_tag_prefix(read=read_policy_value) -> str:
    """The policy's run-tag prefix: `civvis-`, or `civvis-t<N>-` for Tournament N."""
    value = (read(TAG_PREFIX_POLICY_KEY) or "").strip()
    if not value:
        return "civvis-"
    if TAG_PREFIX.fullmatch(value):
        return value
    print(f"[policy] ignoring {TAG_PREFIX_POLICY_KEY}={value!r}: a run tag starts "
          "civvis- or civvis-t<N>-", flush=True)
    return "civvis-"


def run(cmd: list[str], timeout: float = 60.0) -> str:
    try:
        proc = subprocess.run(cmd, capture_output=True, text=True, timeout=timeout)
        return (proc.stdout or "") + (proc.stderr or "")
    except (subprocess.SubprocessError, OSError) as exc:
        return f"error: {exc}"


def refresh_orders_binary(orders_bin: Path, enabled: bool = True) -> str:
    """Rebuild the decider when it is this checkout's own release build.

    ★★★★ EVERY GAME STARTED ON A STALE PROGRAM. `civ6_play` hands the brain
    `target/release/civvis_orders` from this checkout, and the brain only hot-swaps
    to a published build NEWER than the checkout's HEAD at launch — which first has
    to be compiled, tens of turns into the game. So a checkout that was pulled but
    not rebuilt plays its first turns on whatever `cargo build --release` last
    produced here: on 2026-08-16 that binary was six hours and four merged repairs
    behind HEAD, run civvis-20260816T070212Z was stamped `code=21969cab` yet
    reported `unmapped: schema:state.dvp` and fired a branch two of those repairs
    had removed, until its first handoff at turn 101.

    An incremental release build of an unchanged tree costs a second; a changed one
    costs the minutes the game would otherwise spend on the wrong program. Only the
    default path is rebuilt — a binary the operator supplied is theirs to manage.
    """
    if not enabled:
        return "decider: --no-build, using the binary as it is"
    default = (HERE.parent / "target" / "release" / "civvis_orders").resolve()
    try:
        supplied = orders_bin.resolve()
    except OSError:
        return "decider: unresolvable path; using it as it is"
    if supplied != default:
        return "decider: supplied binary; not rebuilt"
    try:
        proc = subprocess.run(
            ["cargo", "build", "--release", "--locked", "--bin", "civvis_orders"],
            cwd=str(HERE.parent), capture_output=True, text=True, timeout=1800.0,
        )
    except (subprocess.SubprocessError, OSError) as exc:
        return f"decider: rebuild failed to run ({exc}); using the binary as it is"
    if proc.returncode != 0:
        tail = ((proc.stderr or proc.stdout or "").strip().splitlines() or ["no output"])[-1]
        return f"decider: rebuild FAILED ({tail}); using the binary as it is"
    return f"decider: release build current for {code_state()}"


def decider_provenance_line(orders_bin: Path, *, digest: str | None = None) -> str:
    """Describe the executable that the next attempt will actually run.

    ``code_state()`` identifies this Python harness, not a ``--orders-bin``
    supplied from another worktree.  Keep the old line for the harness pin, but
    add the binary's source revision and digest after the last possible rebuild
    so a climb log cannot attribute an experiment to the wrong checkout.
    Accepts an already-computed ``digest`` to avoid re-hashing the ~30 MB
    frozen binary on every attempt start.
    """
    revision, source = binary_provenance(orders_bin)
    resolved_digest = binary_sha256(orders_bin) if digest is None else digest
    return (f"decider binary: revision={revision or 'unknown'} source={source} "
            f"sha256={resolved_digest or 'unknown'} path={orders_bin}")


def _clone_attempt_binary(source: Path, destination: Path) -> bool:
    """On macOS use copy-on-write when both names share a cloneable volume."""
    if sys.platform != "darwin":
        return False
    import ctypes

    try:
        clonefile = ctypes.CDLL(None).clonefile
    except (AttributeError, OSError):
        return False
    clonefile.argtypes = (ctypes.c_char_p, ctypes.c_char_p, ctypes.c_int)
    clonefile.restype = ctypes.c_int
    return clonefile(os.fsencode(source), os.fsencode(destination), 0) == 0


def freeze_attempt_decider(orders_bin: Path, tag: str) -> Path:
    """Keep one executable image across a game and all its autosave reloads.

    A supplied worktree binary can be rebuilt while the match is running.
    Passing that mutable path to each continuation made the same King game use
    three revisions at turn 184. Copy it before launch and bind its provenance
    to the bytes; a changed source cannot rewrite this attempt's decisions.
    """
    source = orders_bin.expanduser().resolve()
    digest = binary_sha256(source)
    if digest is None:
        raise OSError(f"cannot checksum decider {source}")
    revision, source_kind = binary_provenance(source)
    # Keep preflight failures outside `control/<tag>`: that directory denotes
    # a launched game to the status and ledger tools.
    snapshots = RUN_ROOT.parent / "decider-snapshots"
    target = snapshots / tag / "civvis_orders"
    manifest = target.with_name(target.name + ".provenance.json")
    snapshots.mkdir(parents=True, exist_ok=True)

    def reuse_existing() -> Path:
        # A pre-turn failure can retry in the same wall-clock second and reuse
        # the tag. Never overwrite an earlier attempt with different bytes.
        try:
            frozen = json.loads(manifest.read_text())
        except (OSError, ValueError):
            frozen = {}
        if (isinstance(frozen, dict)
                and frozen.get("kind") == "frozen_attempt_decider"
                and frozen.get("sha256") == digest
                and binary_sha256(target) == digest):
            return target
        raise FileExistsError(f"attempt decider already exists: {target}")

    if target.exists():
        return reuse_existing()
    provenance = {
        "schema": 1,
        "kind": "frozen_attempt_decider",
        "revision": revision,
        "sha256": digest,
        "source_kind": source_kind,
        "source_path": str(source),
    }
    # Publish the complete directory on the same volume. An interrupted
    # metadata write must not leave a visible, unreusable executable, and a
    # competing same-tag attempt must not replace a published pair.
    with tempfile.TemporaryDirectory(prefix=".freeze-", dir=snapshots) as temporary:
        staged = Path(temporary) / "attempt"
        staged.mkdir()
        executable = staged / target.name
        if not _clone_attempt_binary(source, executable):
            executable.unlink(missing_ok=True)
            shutil.copy2(source, executable)
        if binary_sha256(executable) != digest:
            raise OSError(f"decider changed while copying {source}")
        (staged / manifest.name).write_text(json.dumps(provenance, sort_keys=True) + "\n")
        try:
            os.rename(staged, target.parent)
        except OSError as exc:
            if exc.errno not in (errno.EEXIST, errno.ENOTEMPTY):
                raise
            return reuse_existing()
    return target


def dismiss_crash_dialogs() -> None:
    """Close the "quit unexpectedly" / "Game configuration unavailable" dialogs.

    ⚠ These are not cosmetic. Civilization VI segfaults (see the governor-appointment
    note) and every teardown `pkill`s it, so Steam and macOS both leave modal
    ⚠⚠ THE PROCESS IS "Problem Reporter", NOT "ReportCrash", AND THAT ONE WORD
    COST A BATCH. `ReportCrash` is the background daemon; it has no windows. The
    dialog a human actually sees — titled "Problem Report for Civilization VI",
    with buttons Hide Details / OK / Reopen — belongs to a process literally named
    `Problem Reporter`. This list named only the daemon, so it walked windows that
    never exist and the real modal was never closed.

    Measured 2026-08-02: four Civ 6 segfaults left a Problem Reporter window up.
    Every later attempt then reported "NO GAME — could not start a game from the
    main menu", because the modal was taking the click the Create Game vision pass
    was about to make. `pgrep -lf "Problem Reporter"` is how to confirm it.

    dialogs behind. A modal left on screen steals the click the NEXT attempt's
    vision pass is about to make on the Create Game screen — and this project has
    already had a stray click land on "Exit to Desktop".

    Best effort by design: it must never raise, and it must never click anything
    that is not a dialog button it can name.
    """
    # Only the owners that run: asking System Events for an absent process
    # costs ~2-3.6 s each (`computer_control.running_process_names`), which
    # was ~12-25 s of this sweep in every teardown with only Steam up.
    owners = ("Steam", "Civilization VI", "Civ6", "ReportCrash", "Problem Reporter")
    try:
        running = desktop_control.running_process_names()
    except Exception:  # noqa: BLE001 — best effort, see above
        running = None
    if running is not None:
        owners = tuple(owner for owner in owners if owner in running)
    script = """
    tell application "System Events"
        repeat with procName in {%s}
            try
                if exists (process procName) then
                    tell process procName
                        repeat with w in windows
                            try
                                repeat with b in {"Close", "OK", "Ignore", "Cancel"}
                                    if exists (button b of w) then
                                        click button b of w
                                    end if
                                end repeat
                            end try
                        end repeat
                    end tell
                end if
            end try
        end repeat
    end tell
    """ % ", ".join(f'"{owner}"' for owner in owners)
    if owners:
        run(["osascript", "-e", script], timeout=25.0)
    # Newer macOS crash alerts belong to UserNotificationCenter. Chrome can
    # leave one over the display too. Its other windows may be permission
    # prompts, so use the text-gated crash-only path.
    try:
        desktop_control.dismiss_modals(crashes_only=True)
    except Exception:
        pass  # Accessibility being unavailable must not prevent recovery.


def _cleanup_ownership_path(tag: str) -> Path:
    return RUN_ROOT / tag / CLEANUP_OWNERSHIP_FILE


def _process_start_stamp(pid: int) -> str | None:
    """Return macOS's stable start stamp for ``pid``, or unknown.

    A PID alone is not an ownership proof: a later manually started game can
    reuse it. ``lstart`` changes with the process, so the cleanup receipt can
    reject that reuse and fail closed.
    """
    output = run(["ps", "-p", str(pid), "-o", "lstart="], timeout=10.0)
    if output.startswith("error:"):
        return None
    lines = [line.strip() for line in output.splitlines() if line.strip()]
    return lines[0] if len(lines) == 1 else None


def _game_process_identities(pids=None) -> list[dict]:
    """Return currently visible Civ VI identities with a usable start stamp."""
    if pids is None:
        pids = env.game_pids()
    identities = []
    for pid in sorted({int(pid) for pid in pids}):
        started = _process_start_stamp(pid)
        if started is not None:
            identities.append({"pid": pid, "started": started})
    return identities


def _write_cleanup_ownership(tag: str, data: dict) -> bool:
    """Atomically write one attempt's cleanup receipt, best effort."""
    path = _cleanup_ownership_path(tag)
    temporary = path.with_name(f".{path.name}.{os.getpid()}.tmp")
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        temporary.write_text(json.dumps(data, indent=2, sort_keys=True) + "\n")
        os.replace(temporary, path)
    except OSError as error:
        print(f"[cleanup] could not write ownership receipt for {tag}: {error}",
              flush=True)
        temporary.unlink(missing_ok=True)
        return False
    return True


def _read_cleanup_ownership(tag: str) -> dict | None:
    """Read a receipt only when its embedded tag matches its path."""
    try:
        data = json.loads(_cleanup_ownership_path(tag).read_text())
    except (OSError, json.JSONDecodeError):
        return None
    if not isinstance(data, dict) or data.get("tag") != tag:
        return None
    if not isinstance(data.get("player_pid"), int):
        return None
    return data


def prepare_cleanup_ownership(tag: str, baseline_pids=()) -> None:
    """Begin a receipt before spawning the player process."""
    data = {
        "tag": tag,
        "player_pid": None,
        "baseline_game_processes": _game_process_identities(baseline_pids),
        "game_processes": [],
        "launch_epoch": time.time(),
        "created_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
    }
    _write_cleanup_ownership(tag, data)


def complete_cleanup_ownership(tag: str, player_pid: int) -> None:
    """Attach the spawned player's PID to its pre-launch receipt."""
    path = _cleanup_ownership_path(tag)
    try:
        data = json.loads(path.read_text())
    except (OSError, json.JSONDecodeError):
        data = {"tag": tag, "baseline_game_processes": [],
                "game_processes": [], "launch_epoch": time.time()}
    if not isinstance(data, dict) or data.get("tag") != tag:
        data = {"tag": tag, "baseline_game_processes": [],
                "game_processes": [], "launch_epoch": time.time()}
    data["player_pid"] = int(player_pid)
    _write_cleanup_ownership(tag, data)


def _process_start_epoch(started: str) -> float | None:
    """Parse the local-time format emitted by ``ps ... lstart``."""
    try:
        value = datetime.strptime(started, "%a %b %d %H:%M:%S %Y")
    except ValueError:
        return None
    local_zone = datetime.now().astimezone().tzinfo
    return value.replace(tzinfo=local_zone).timestamp()


def remember_cleanup_game_processes(tag: str) -> list[dict]:
    """Add newly observed game processes to the attempt's cleanup receipt."""
    data = _read_cleanup_ownership(tag)
    if data is None:
        return []
    baseline_items = data.get("baseline_game_processes", [])
    known_items = data.get("game_processes", [])
    if not isinstance(baseline_items, list) or not isinstance(known_items, list):
        return []
    baseline = {
        int(item["pid"]): item.get("started")
        for item in baseline_items
        if isinstance(item, dict) and isinstance(item.get("pid"), int)
    }
    known = {
        int(item["pid"]): item.get("started")
        for item in known_items
        if isinstance(item, dict) and isinstance(item.get("pid"), int)
    }
    launch_epoch = data.get("launch_epoch")
    if not isinstance(launch_epoch, (int, float)):
        return data.get("game_processes", [])
    changed = False
    for identity in _game_process_identities():
        pid, started = identity["pid"], identity["started"]
        # A process present before this attempt is never ours. If its PID was
        # reused, a different start stamp is safe to admit as a new child.
        if pid in baseline and (baseline[pid] is None or baseline[pid] == started):
            continue
        # The receipt is prepared before the game launch. Strictly reject a
        # process whose second-resolution ``lstart`` does not prove it began
        # after that preparation; losing a recovery is safer than adopting an
        # orphan that was already on the desktop.
        # ⚠⚠ BUT `lstart` IS TRUNCATED TO THE SECOND, and the game starts within
        # milliseconds of this receipt (live G73: receipt 19:07:40.977, Civ VI
        # 19:07:41). A process that began in the receipt's own second reads
        # as that second's :00, i.e. BEFORE the fractional launch epoch, and
        # was rejected: live King civvis-20261004T185259Z (game 72) froze at
        # t126 with an empty `game_processes`, teardown refused "foreign run
        # with no readable tag", and the autosave resume never ran — a game
        # holding two capitals at 698 vs 456 power, thrown away on a coin flip
        # of sub-second timing. Compare against the launch SECOND: the
        # baseline above already excludes every process that predates it.
        started_epoch = _process_start_epoch(started)
        if started_epoch is None or started_epoch < math.floor(launch_epoch):
            continue
        if known.get(pid) != started:
            known[pid] = started
            changed = True
    if changed:
        data["game_processes"] = [
            {"pid": pid, "started": started}
            for pid, started in sorted(known.items())
        ]
        _write_cleanup_ownership(tag, data)
    return data.get("game_processes", [])


def owned_cleanup_game_processes(tag: str) -> list[int]:
    """Return currently running game PIDs proven by the attempt receipt."""
    data = _read_cleanup_ownership(tag)
    if data is None:
        return []
    current = {
        identity["pid"]: identity["started"]
        for identity in _game_process_identities()
    }
    game_processes = data.get("game_processes", [])
    if not isinstance(game_processes, list):
        return []
    owned = []
    for item in game_processes:
        if not isinstance(item, dict):
            continue
        pid, started = item.get("pid"), item.get("started")
        if (isinstance(pid, int) and isinstance(started, str)
                and current.get(pid) == started):
            owned.append(pid)
    return sorted(set(owned))


def _merge_screen_components(components: list[tuple], gap: int = 8) -> list[tuple]:
    """Merge antialiased pieces of one horizontal button."""
    merged = list(components)
    changed = True
    while changed:
        changed = False
        for first in range(len(merged)):
            _, left, top, right, bottom = merged[first]
            for second in range(first + 1, len(merged)):
                _, other_left, other_top, other_right, other_bottom = merged[second]
                x_overlap = min(right, other_right) - max(left, other_left)
                vertical_gap = max(0, max(top, other_top) - min(bottom, other_bottom))
                first_width = right - left
                other_width = other_right - other_left
                similar_width = (max(first_width, other_width)
                                 <= min(first_width, other_width) * 2.0)
                close_vertically = (
                    similar_width and x_overlap >= min(first_width, other_width) * 0.5
                    and vertical_gap <= gap
                )
                if not close_vertically:
                    continue
                merged[first] = (
                    merged[first][0] + merged[second][0],
                    min(left, other_left), min(top, other_top),
                    max(right, other_right), max(bottom, other_bottom),
                )
                del merged[second]
                changed = True
                break
            if changed:
                break
    return merged


def _screen_color_components(image, color: str) -> list[tuple]:
    """Find strong red or blue pixel components without OCR or fixed coords."""
    width, height = image.size
    pixels = image.load()
    step = 2
    selected = set()
    for y in range(0, height, step):
        for x in range(0, width, step):
            red, green, blue = pixels[x, y]
            if color == "red":
                wanted = (red >= 120 and red - green >= 45
                          and red >= green * 1.55 and red >= blue * 1.55)
            else:
                wanted = (blue >= 105 and blue - red >= 30
                          and blue >= red * 1.25 and blue >= green * 1.05)
            if wanted:
                selected.add((x, y))

    components = []
    while selected:
        start = selected.pop()
        frontier = [start]
        points = [start]
        while frontier:
            x, y = frontier.pop()
            for dx in (-step, 0, step):
                for dy in (-step, 0, step):
                    neighbour = (x + dx, y + dy)
                    if neighbour in selected:
                        selected.remove(neighbour)
                        frontier.append(neighbour)
                        points.append(neighbour)
        if len(points) >= 15:
            xs = [point[0] for point in points]
            ys = [point[1] for point in points]
            components.append((len(points), min(xs), min(ys),
                               max(xs) + step, max(ys) + step))
    return _merge_screen_components(components)


def exit_confirmation_ok_pixel(shot: Path) -> tuple[int, int] | None:
    """Find the red OK center only when paired with the blue Cancel button.

    Civ VI renders this confirmation in its own canvas, so System Events sees
    no accessible buttons. A red horizontal control beside a blue horizontal
    control is a stronger identity check than a hard-coded window coordinate;
    anything less is refused because a mistaken click can exit a different app.
    """
    try:
        from PIL import Image
        with Image.open(shot) as opened:
            image = opened.convert("RGB")
            red = _screen_color_components(image, "red")
            blue = _screen_color_components(image, "blue")
            _, height = image.size
    except (OSError, ValueError, ImportError):
        return None

    def button_like(component):
        area, left, top, right, bottom = component
        component_width = right - left
        component_height = bottom - top
        return (
            area >= 30 and component_width >= 60
            and 6 <= component_height <= 100
            and component_width / component_height >= 3.0
            and height * 0.08 < (top + bottom) / 2 < height * 0.90
        )

    red_buttons = [component for component in red if button_like(component)]
    blue_buttons = [component for component in blue if button_like(component)]
    matches = []
    for red_button in red_buttons:
        _, red_left, red_top, red_right, red_bottom = red_button
        red_width = red_right - red_left
        red_height = red_bottom - red_top
        red_center_y = (red_top + red_bottom) / 2
        for blue_button in blue_buttons:
            _, blue_left, blue_top, blue_right, blue_bottom = blue_button
            if blue_left <= red_right:
                continue
            blue_width = blue_right - blue_left
            blue_center_y = (blue_top + blue_bottom) / 2
            if not 0.45 <= blue_width / red_width <= 3.5:
                continue
            if abs(blue_center_y - red_center_y) > max(red_height, 24):
                continue
            if blue_left - red_right > max(120, red_width * 1.5):
                continue
            matches.append((blue_left - red_right, red_button))
    if not matches:
        return None
    _, component = min(matches, key=lambda match: match[0])
    _, left, top, right, bottom = component
    return (round((left + right) / 2), round((top + bottom) / 2))


def _exit_confirmation_ok_point(shot: Path, screen_size: tuple[int, int]):
    """Convert a verified screenshot-pixel center into Quartz screen points."""
    pixel = exit_confirmation_ok_pixel(shot)
    if pixel is None:
        return None
    try:
        from PIL import Image
        with Image.open(shot) as image:
            pixel_width, pixel_height = image.size
    except (OSError, ValueError, ImportError):
        return None
    screen_width, screen_height = screen_size
    if not all(value > 0 for value in (pixel_width, pixel_height,
                                       screen_width, screen_height)):
        return None
    return (round(pixel[0] * screen_width / pixel_width),
            round(pixel[1] * screen_height / pixel_height))


def recover_owned_exit_confirmation(tag: str) -> bool:
    """Click Civ VI's custom OK only after ownership and screen checks pass."""
    if not owned_cleanup_game_processes(tag):
        return False
    try:
        frontmost = popup_clear.frontmost()
    except (OSError, subprocess.SubprocessError):
        return False
    frontmost = str(frontmost or "")
    if not (frontmost.startswith("Civ6") or frontmost.startswith("Civilization")):
        print(f"[teardown] owned game is not frontmost ({frontmost!r}); "
              "leaving its screen untouched", flush=True)
        return False
    screen_size = macos_window.desktop_size()
    if screen_size is None:
        return False
    safe_tag = re.sub(r"[^A-Za-z0-9_-]", "_", tag)
    shot = Path(tempfile.gettempdir()) / f"civvis-exit-confirm-{safe_tag}.png"
    try:
        if not macos_window.screenshot(
                shot, attempts=1, get_desktop_size=lambda: screen_size):
            return False
        point = _exit_confirmation_ok_point(shot, screen_size)
        if point is None:
            return False
        macos_input.click(point[0], point[1], hold_s=0.12, check=True)
        print(f"[teardown] clicked the verified Civ VI exit confirmation at "
              f"Quartz {point[0]},{point[1]}", flush=True)
        return True
    except (OSError, ValueError, subprocess.SubprocessError,
            macos_input.InputUnavailable):
        return False
    finally:
        shot.unlink(missing_ok=True)


def installed_run_tag() -> str | None:
    """Read the installed control mod's tag without changing the installation.

    A tag is the one identity shared by the game, its `civ6_play` controller, and
    the control mod.  Treat an absent or unreadable tag as *not ours*: cleanup is
    allowed to leave an orphan for an operator, but never to stop an unproven game.
    """
    config = install.install_dir() / "config.json"
    if not config.is_file():
        return None
    try:
        tag = json.loads(config.read_text()).get("RunTag")
    except (OSError, json.JSONDecodeError) as exc:
        print(f"[teardown] could not read the installed run tag: {exc}", flush=True)
        return None
    return tag if isinstance(tag, str) and tag else None


def teardown(expected_tag: str | None = None) -> bool:
    """Stop only the completed run named by ``expected_tag``.

    The old no-argument implementation killed every `civ6_play`, `civ6_brain`, and
    Civilization VI process it could find.  An attempt that failed before creating a
    game could therefore race a supervisor's next run and close that foreign game.
    A run tag alone is not enough to establish ownership, so this acquires the shared
    game lock before touching the game and rechecks the installed tag immediately
    before the global stop.
    """
    if expected_tag is None:
        if busy():
            print("[teardown] refusing to stop an unowned running game", flush=True)
        return False

    actual_tag = installed_run_tag()
    if actual_tag != expected_tag and actual_tag is not None:
        found = repr(actual_tag) if actual_tag is not None else "no readable tag"
        print(f"[teardown] refusing to stop foreign run {found}; expected "
              f"{expected_tag!r}", flush=True)
        return False
    # `civ6_play` removes the mod from its atexit handler. A missing tag is
    # therefore recoverable only when this climb recorded a game PID while the
    # attempt was alive, and that PID still has the same OS start stamp. A
    # marker-less or already-reused process remains foreign by definition.
    if actual_tag is None:
        receipt = _read_cleanup_ownership(expected_tag)
        if receipt is None:
            print(f"[teardown] refusing to stop foreign run with no readable tag; "
                  f"expected {expected_tag!r}", flush=True)
            return False
        if not owned_cleanup_game_processes(expected_tag) and busy():
            print(f"[teardown] refusing to stop foreign run with no readable tag; "
                  f"expected {expected_tag!r}", flush=True)
            return False

    # A live `civ6_play` keeps this lock until its own finally block has stopped the
    # game.  If it still holds it, leave that controller to finish rather than
    # terminating it from outside.  If it died, acquire() clears its stale lock and
    # prevents a new controller from starting between our ownership check and stop.
    if not gamelock.acquire(expected_tag):
        print(f"[teardown] {expected_tag!r} still has a live controller; leaving "
              "cleanup to it", flush=True)
        return False

    try:
        actual_tag = installed_run_tag()
        if actual_tag not in (expected_tag, None):
            print(f"[teardown] run tag changed while acquiring cleanup ownership; "
                  f"leaving {expected_tag!r} alone", flush=True)
            return False
        if actual_tag is None and not owned_cleanup_game_processes(expected_tag):
            if busy():
                print(f"[teardown] the missing-tag process is no longer proven to "
                      f"belong to {expected_tag!r}; leaving it alone", flush=True)
                return False

        escaped_tag = re.escape(expected_tag)
        # A dead play process can leave its brain behind, but it is safe to sweep
        # only a process whose command line names this exact run.  Never match all
        # brains/players again: another checkout may be driving the same install.
        for pattern in (rf"civ6_brain\.py.*{escaped_tag}",
                        rf"civ6_play\.py.*--tag {escaped_tag}"):
            run(["pkill", "-f", pattern])
        time.sleep(1)

        # ★ NEW GAME BY RESTART: this run parked the game for the next one
        # (`civ6_control.restart_handoff`), which installs over its mod and
        # restarts the game in place. Its harness and brain are gone; the game
        # and the installed tag are the next run's to take or to stop.
        if restart_handoff.parked_for(expected_tag):
            print(f"[teardown] {expected_tag!r} parked Civilization VI for the next "
                  "run's restart in place; leaving the game up", flush=True)
            _cleanup_ownership_path(expected_tag).unlink(missing_ok=True)
            return True

        # launcher.stop is deliberately global, so put the second ownership check
        # immediately beside it while this harness holds gamelock.  A managed foreign
        # controller cannot start between these lines; an unexpected tag change is a
        # hard refusal, not an excuse to clear or quit somebody else's game.
        if busy():
            actual_tag = installed_run_tag()
            if actual_tag != expected_tag:
                if actual_tag is not None:
                    print(f"[teardown] refusing to stop a run that changed from "
                          f"{expected_tag!r}", flush=True)
                    return False
                if not owned_cleanup_game_processes(expected_tag):
                    print(f"[teardown] refusing to stop an untagged process that "
                          f"cannot be tied to {expected_tag!r}", flush=True)
                    return False
            if not launcher.stop(timeout_s=45.0):
                if not recover_owned_exit_confirmation(expected_tag):
                    print("[teardown] the owned game is STILL running after stop(); "
                          "preserving its run tag", flush=True)
                    return False
                if not launcher.stop(timeout_s=45.0):
                    print("[teardown] the owned game remained after the verified "
                          "exit confirmation; preserving its cleanup receipt", flush=True)
                    return False

        # Do not erase the identity while a process remains.  Besides making the
        # next attempt's diagnostics honest, that keeps a still-running game guarded
        # if stop() ever reports success before a late child exits.
        if busy():
            print("[teardown] an owned process is still running; preserving its "
                  "run tag", flush=True)
            return False
        if installed_run_tag() == expected_tag and install.clear_run_tag():
            print("[teardown] cleared the installed run tag", flush=True)
        _cleanup_ownership_path(expected_tag).unlink(missing_ok=True)
        dismiss_crash_dialogs()
        return True
    finally:
        gamelock.release()


#: What a *running* game and its harness look like on the command line.
#:
#: ★★★ ANCHORED ON A PATH SEPARATOR, BECAUSE `pgrep -f` MATCHES MENTIONS. The
#: pattern was `Civ6_Exe|civ6_play.py|civ6_brain.py`, which matches any process
#: whose command line merely contains those words — and two things on this host
#: routinely do:
#:
#:   * the harness's own window probe,
#:     `osascript -e 'tell ... process "Civ6_Exe_Child" to get position of window 1'`,
#:     which the mirror keeper runs while the lane is idle; and
#:   * any shell command an operator or agent types that names them, including
#:     the `pgrep` that checks whether a game is running.
#:
#: Either one makes `busy()` report a game that does not exist, `start` refuses
#: with "something already holds the game; refusing to stop an unowned run", the
#: batch records PLAYED NO TURNS, and after four of those the supervisor sleeps
#: ten minutes. Measured 2026-08-18: four consecutive failed starts, no game
#: running, nothing wrong but the check.
#:
#: A real game is the binary inside the app bundle and a real harness process is
#: a script invoked by path, so both carry a `/` immediately before the name. A
#: mention in prose, an AppleScript process reference and a `pgrep` pattern do
#: not.
RUNNING_GAME_PATTERN = r"MacOS/Civ6_Exe|/civ6_play\.py|/civ6_brain\.py"


def _is_really_the_game(pid: str) -> bool:
    """Is this pid the game or the harness, or just a shell that names one?

    `pgrep -f` matches the whole command line, so ANY process that merely
    mentions `civ6_play.py` counts — including a diagnostic shell, an editor, a
    `grep`, or another agent session's command. That is not hypothetical: on
    2026-08-19 the lane lost two separate windows to it. A leftover Claude shell
    carrying `civ6_play|civ6_brain` in a `grep` pattern sat for nine minutes and
    every attempt died with "something already holds the game; refusing to stop
    an unowned run" — while the lock file was empty, no harness ran and Civ 6
    was down. It happened again an hour later from a DIFFERENT agent session's
    shell, which this process had no business killing.

    `civvis-game-supervisor.sh` already solved this for its own scan: `ps -o
    comm` is truncated on macOS, so it reads lsof's first `txt` mapping, which
    is the real executable. Same test here. A pid we cannot resolve is treated
    as real — refusing to touch an unproven game is the safe direction, and it
    is what the caller's "refusing to stop an unowned run" already does.
    """
    executable = run(["lsof", "-a", "-p", pid, "-d", "txt", "-Fn"])
    for line in executable.splitlines():
        if not line.startswith("n"):
            continue
        path = line[1:]
        # The game itself, or a Python interpreter running the harness.
        return "Civ6" in path or Path(path).name.lower().startswith("python")
    return True


def busy() -> str | None:
    out = run(["pgrep", "-f", RUNNING_GAME_PATTERN])
    real = [pid for pid in out.split() if _is_really_the_game(pid)]
    return " ".join(real) or None


def parked_for_restart(holder: str) -> bool:
    """Whether everything `busy` found is a game the last run parked for us.

    New game by restart (`civ6_control.restart_handoff`): the previous run left
    Civilization VI up, game parked, with no harness. That is the lane's own
    game waiting for this run, not somebody else's -- `civ6_play` restarts it
    in place or stops it and launches afresh.
    """
    standing = restart_handoff.standing(env.game_pids())
    if standing is None:
        return False
    parked = {str(pid) for pid in standing["civ_pids"]}
    return set(holder.split()) <= parked


def _detach(cmd: list[str], log_path: Path, what: str,
            environment: dict[str, str] | None = None) -> None:
    """Start a helper that must outlive this batch's process group.

    `start_new_session` is the load-bearing argument. Without it the child joins
    this batch's group and dies with it — which is exactly how the fifteen-turn
    mirror hole described in `ensure_mirror` was opened.

    Never fatal. A batch that cannot raise its helpers is still a batch that
    measures play, and refusing to start one because a window is missing would
    trade the measurement for the picture.
    """
    try:
        log_path.parent.mkdir(parents=True, exist_ok=True)
        with log_path.open("a") as handle:
            subprocess.Popen(
                cmd, stdout=handle, stderr=subprocess.STDOUT,
                stdin=subprocess.DEVNULL, start_new_session=True, env=environment,
            )
        print(f"[{what}] started; it logs to {log_path}", flush=True)
    except OSError as exc:
        print(f"[{what}] could not start: {exc}", flush=True)


POPUP_KEEPER_LOCK = Path(os.environ.get(
    "CIVVIS_POPUP_KEEPER_LOCK", str(Path.home() / ".civvis-popup-keeper.lock")))


def popup_clearer_pids() -> list[int]:
    """Return the short-lived clearer children currently visible on this seat."""
    return [int(pid) for pid in run(["pgrep", "-f", "popup_clear.py"]).split()
            if pid.isdecimal()]


def interactive_popup_keeper_pid() -> int | None:
    """Return the interactive host's keeper only when its lock holder is genuine."""
    try:
        raw = (POPUP_KEEPER_LOCK / "pid").read_text().strip()
    except OSError:
        return None
    if not raw.isdecimal():
        return None
    pid = int(raw)
    if not process_running(pid):
        return None
    command = run(["ps", "-p", str(pid), "-o", "command="])
    return pid if "civvis-popup-keeper.sh" in command else None


def popup_clearer_children(pid: int) -> set[int]:
    """Return a keeper's current clearer child, if it has started one yet."""
    return {int(child) for child in run(
        ["pgrep", "-P", str(pid), "-f", "popup_clear.py"]).split()
            if child.isdecimal()}


def retire_popup_clearers(pids: list[int], reason: str) -> None:
    if not pids:
        return
    print(f"[popups] retiring {len(pids)} {reason}", flush=True)
    for pid in pids:
        try:
            os.kill(pid, signal.SIGTERM)
        except (ProcessLookupError, PermissionError):
            pass
    deadline = time.monotonic() + 10.0
    while any(process_running(pid) for pid in pids) and time.monotonic() < deadline:
        time.sleep(RETIRE_POLL_SECONDS)


def retire_stale_wedge_watchdog() -> list[int]:
    """Stop an inherited wedge watchdog so the host restarts it on this build.

    ⚠⚠ EVERY HELPER IS REFRESHED PER BATCH EXCEPT THE ONE THAT KILLS GAMES.
    `retire_popup_clearers` and `retire_mirror` both exist so "this batch gets
    the current build"; the agent wedge watchdog had no equivalent. The
    interactive host starts it once and then only ever ADOPTS it — "adopted
    live agent wedge watchdog pid N" — across supervisor restarts, so a zsh
    script that loads its code at process start keeps running yesterday's copy
    for as long as the host lives.

    Measured on 2026-08-28, and it cost the diagnosis of three wedged games:
    #2698 taught the watchdog to `sample` a wedged Civilization VI before
    killing it, merged at 15:34, and the wedge at 15:58 still captured nothing
    because the watchdog process had started at 14:04. The tracked file had the
    fix; the running process could not have it.

    Retiring at batch start is the safe moment by construction: setup takes
    minutes and no game is playing yet, and the host's own poll restarts the
    watchdog from its tree within seconds. Nothing here starts one — that is
    the host's job, and starting a second would be the duplicate this avoids.
    """
    pids = matching_pids("civvis-agent-wedge-watchdog.sh")
    if not pids:
        return []
    print(f"[wedge] retiring {len(pids)} inherited watchdog(s) so this "
          "verification batch gets the current build", flush=True)
    stopped = []
    for pid in pids:
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            continue
        except PermissionError as exc:
            print(f"[wedge] could not stop stale watchdog {pid}: {exc}",
                  flush=True)
            continue
        stopped.append(pid)
    return stopped


def ensure_popup_clear() -> None:
    """Back the mod's autoclose shim with the out-of-game clearer.

    ⚠ **AUTOCLOSE GIVES UP PERMANENTLY.** The shim calls `ClearUpdate` on its
    twentieth failed attempt at a screen, which kills the CONTEXT — so a screen it
    cannot close stays on the map for the rest of the game and no later turn
    retries it. `popup_clear.py` is the backstop written for precisely that, and
    nothing has ever started it.

    Measured 2026-08-02 on run civvis-20260802T014139Z: the shim closed 167 popups
    across eight screens and reported `autoclose_stuck` twice — `DiplomacyActionView`
    and `WorldCongressPopup`. The Diplomacy one was a Barbarossa leader scene, and it
    sat over the whole game window until this was started by hand, at which point it
    cleared in one held click and caught a second scene fifteen seconds later.

    ⚠ A leader asking a QUESTION ignores every in-Lua rung and ignores Escape too —
    a question needs an ANSWER, so only a held click on the dialogue button resolves
    it. That is the case the mod structurally cannot reach.

    0.25s while a screen covers the map: the operator watches this window, and
    a leader portrait must not sit over it for seconds. The tool's own guards
    make a tight interval safe — it refuses to click unless
    Civilization VI is frontmost AND the map is positively covered AND the harness
    has already recorded a turn, so it cannot touch the setup screens.
    """
    # ⚠ AN INHERITED CLEARER RUNS THE CODE OF WHATEVER BATCH STARTED IT.
    # Measured 2026-08-15: one clearer started 2026-08-14T22:46 guarded twelve
    # later batches with day-old code, so two shipped leader-scene stall fixes
    # (#1595, #1631) never reached a live game and the outer watchdog kept
    # spending attempts on screens the current build already handles. An
    # interactive host, however, owns a keeper for this exact purpose. Killing
    # its child causes the host to revive it while this batch starts another,
    # leaving two clearers to capture and click one UI. Preserve that owned
    # child, retire only unowned batch leftovers, and let the keeper be the one
    # durable owner.
    keeper_pid = interactive_popup_keeper_pid()
    if keeper_pid is not None:
        owned = popup_clearer_children(keeper_pid)
        stale = [pid for pid in popup_clearer_pids() if pid not in owned]
        retire_popup_clearers(stale, "unowned popup clearer(s); the interactive "
                              "keeper already owns this seat")
        # ⚠⚠⚠ AND RETIRE THE OWNED ONE TOO, WHICH THIS BRANCH USED NOT TO DO.
        #
        # The hazard the paragraph above describes — "killing its child causes
        # the host to revive it WHILE THIS BATCH STARTS ANOTHER, leaving two
        # clearers" — belonged to a path that started one. This branch returns
        # without starting any, so killing the keeper's child leaves exactly
        # one clearer: the keeper's own revival, three seconds later, exec'd
        # from the tracked file. Fresh, and still singular.
        #
        # Until now it was never retired at all, so it ran whatever code it
        # started with for the life of the host. Measured 2026-08-28: the
        # clearer had started at 09:03 and `popup_clear.py` was last written at
        # 17:13, so it was eight hours stale and #2711's three-second capture
        # re-check — written that afternoon precisely to stop the popup
        # backstop going blind — was not in effect at all. Across the recent
        # climb logs, "retiring ... inherited clearer" appears ZERO times,
        # because on this host the keeper always owns the seat and this branch
        # always returned first.
        #
        # Same defect as #2699 for the wedge watchdog: a long-lived helper that
        # nothing refreshes silently keeps yesterday's build. Batch start is the
        # safe moment for it — setup takes minutes and no game is playing.
        retire_popup_clearers(sorted(owned), "the keeper's own clearer so this "
                              "batch gets the current build; the keeper revives "
                              "it from the tracked file")
        print(f"[popups] interactive popup keeper pid {keeper_pid} owns this "
              "batch; not starting a duplicate", flush=True)
        return

    retire_popup_clearers(popup_clearer_pids(), "inherited clearer(s) so this "
                          "batch gets the current build")
    clearer = HERE / "civ6_control" / "popup_clear.py"
    if not clearer.exists():
        print(f"[popups] no clearer at {clearer}; stuck screens will sit on the map",
              flush=True)
        return
    _detach(
        [sys.executable, "-u", str(clearer), "--interval", POPUP_CLEAR_INTERVAL,
         "--runs", str(RUN_ROOT), "--log", str(RUN_ROOT.parent / "popup_clear.log")],
        RUN_ROOT.parent / "popup_clear.log", "popups",
    )


MIRROR_HOME = Path.home() / "civvis-civ6-mirror"
MIRROR_FOLLOW_LOG = MIRROR_HOME / "follow.log"
MIRROR_PORT = 8610
MIRROR_RETIRE_SECONDS = 8.0
MIRROR_COMMIT_ENV = "CIVVIS_MIRROR_COMMIT"
MIRROR_COMMIT_TIME_ENV = "CIVVIS_MIRROR_COMMIT_TIME"


def mirror_follower_environment() -> dict[str, str]:
    """Promote the supervisor's selected revision into its replacement follower.

    The supervisor starts a stamped follower before a batch, but this launcher
    correctly retires that helper and its server so every verification batch uses
    the current checkout.  Without this handoff the replacement starts with no
    ``CIVVIS_COMMIT``, native ``/status`` reports ``unknown``, and deployment
    cannot prove that the visible mirror is serving the game just built.

    Keep the handoff under mirror-only names until the detached follower starts:
    Civ VI's harness and decision worker must not inherit a display-server stamp.
    A malformed or absent handoff deliberately clears any ambient runtime stamp
    instead of presenting a stale revision as the fresh mirror's identity.
    """
    environment = os.environ.copy()
    commit = environment.pop(MIRROR_COMMIT_ENV, "")
    commit_time = environment.pop(MIRROR_COMMIT_TIME_ENV, "")
    environment.pop("CIVVIS_COMMIT", None)
    environment.pop("CIVVIS_COMMIT_TIME", None)
    if re.fullmatch(r"[0-9a-f]{40}", commit):
        environment["CIVVIS_COMMIT"] = commit
        if commit_time:
            environment["CIVVIS_COMMIT_TIME"] = commit_time
    return environment


def matching_pids(pattern: str) -> list[int]:
    """Return just the process ids that a narrow mirror pattern found."""
    return [int(pid) for pid in run(["pgrep", "-f", pattern]).split() if pid.isdecimal()]


def follower_output_path(pid: int) -> Path | None:
    """The file a follower owns as stdout, if `lsof` can prove one.

    A process name is deliberately not an ownership boundary: many CIVVIS
    worktrees run ``tools/follow.py``.  The live desktop follower is distinct
    because it writes beneath the one shared ``civvis-civ6-mirror`` runtime.
    """
    out = run(["lsof", "-a", "-p", str(pid), "-d", "1", "-Fn"])
    for line in out.splitlines():
        if line.startswith("n"):
            return Path(line[1:])
    return None


def follower_owns_mirror(pid: int) -> bool:
    """Whether this follower is one of the shared desktop mirror owners."""
    output = follower_output_path(pid)
    if output is None:
        return False
    try:
        output.relative_to(MIRROR_HOME)
    except ValueError:
        return False
    return True


def mirror_listener_pids() -> set[int]:
    """The processes that actually own the dedicated visible mirror port."""
    out = run(["lsof", f"-tiTCP:{MIRROR_PORT}", "-sTCP:LISTEN"])
    return {int(pid) for pid in out.split() if pid.isdecimal()}


def owned_mirror_pids() -> list[int]:
    """Return only helpers that own this machine's shared desktop mirror.

    A fresh batch must retire its old follower and detached server so they do
    not pair a new game with an old protocol or JavaScript build.  The old
    global name match also stopped unrelated worktrees' followers.  Followers
    are scoped by their dedicated runtime output, while servers are scoped by
    the dedicated port, which keeps the fresh-build invariant without crossing
    worktree boundaries.
    """
    pids = [
        pid for pid in matching_pids("tools/follow.py")
        if follower_owns_mirror(pid)
    ]
    listeners = mirror_listener_pids()
    for pid in matching_pids("civvis play --mirror"):
        if pid in listeners and pid not in pids:
            pids.append(pid)
    return pids


def process_running(pid: int) -> bool:
    """Whether a process we previously found has not exited yet."""
    try:
        os.kill(pid, 0)
    except ProcessLookupError:
        return False
    except PermissionError:
        # It is still there; the normal signal path will name the permission
        # problem rather than treating a live stale mirror as gone.
        return True
    return True


def retire_mirror() -> list[int]:
    """Stop the old follower *and* its detached visible server.

    ``follow.py`` and ``civvis play --mirror`` both load their code at process
    start.  Keeping either one through a new verification batch can therefore
    pair today's Civ VI controller with yesterday's JavaScript and mirror
    protocol.  The server is in its own session, so stopping the follower alone
    deliberately does not stop it.
    """
    pids = owned_mirror_pids()
    if not pids:
        return []

    print(f"[mirror] retiring {len(pids)} inherited mirror helper(s) so this "
          "verification batch gets the current build", flush=True)
    for pid in pids:
        try:
            os.kill(pid, signal.SIGTERM)
        except ProcessLookupError:
            pass
        except PermissionError as exc:
            print(f"[mirror] could not stop stale helper {pid}: {exc}", flush=True)

    deadline = time.monotonic() + MIRROR_RETIRE_SECONDS
    remaining = [pid for pid in pids if process_running(pid)]
    while remaining and time.monotonic() < deadline:
        time.sleep(RETIRE_POLL_SECONDS)
        remaining = [pid for pid in remaining if process_running(pid)]
    if remaining:
        print("[mirror] stale helper(s) did not exit before the new follower "
              f"starts: {', '.join(str(pid) for pid in remaining)}", flush=True)
    return pids


def ensure_mirror() -> None:
    """Start the current-build follower before every verification batch.

    ⚠⚠ THE SERVER BEING UP IS NOT THE MIRROR BEING LIVE, and the two failure modes
    look identical from `/status`. `civvis play --serve` on :8610 reads a staged
    board out of `civvis-civ6-mirror/stage`; `tools/follow.py` is what rebuilds that
    stage from the running attempt's `events.jsonl`. The server is long-lived and
    reparented to init, so it answers `/status` cheerfully with LAST NIGHT'S BOARD
    while follow.py is dead — turn, frames_painted and frames_missed all stay frozen
    at whatever they were, which reads as a healthy idle mirror.

    Measured 2026-08-02 on run civvis-20260802T014139Z: follow.py exited, the game
    ran on to turn 97, and :8610 kept reporting `turn 82, frames_painted 82,
    frames_missed 0` — a fifteen-turn hole that no status field named. The operator
    saw a CIVVIS window that had simply stopped agreeing with the game.

    The batch used to accept any already-running `follow.py`. That process can be
    many revisions old: its Python code, its detached `civvis play --mirror`
    process, and Chrome's loaded JavaScript all survive a new build. A fresh
    verification game then visibly couples Firaxis to a blank or stale CIVVIS
    window. Retire that pair before the game begins and start the follower from
    this checkout, so the live mirror is always part of the same verified build.

    Deliberately not fatal. A batch that cannot raise the viewer is still a batch
    that measures play, and refusing to start one because a window is missing would
    trade the measurement for the picture.
    """
    follow = HERE / "follow.py"
    if not follow.exists():
        print(f"[mirror] no stager at {follow}; the window will not track the game",
              flush=True)
        return
    retire_mirror()
    _detach([sys.executable, "-u", str(follow)],
            MIRROR_FOLLOW_LOG, "mirror", mirror_follower_environment())


def commits_behind_main() -> int | None:
    """How many commits this tree is behind `origin/main`, or None if unknown.

    ⚠⚠ WHY THIS EXISTS. On 2026-08-02 the batch tree spent hours at `#868` while
    four merged fixes — including the two the session's whole diagnosis rested on —
    sat unbuilt. It had briefly reached `#880` and was moved BACK. Nothing in the log
    said so: `batch pinned to 1000a13` reads identically whether that commit is main
    or eighteen behind it, and the resulting batch measured an engine nobody meant to
    test.

    Pinning to an old commit is legitimate — it is how a controlled batch stays
    comparable — so this reports and never refuses. What it removes is the case where
    a tree is stale by ACCIDENT and the log looks exactly the same.

    ⚠ Does not fetch. A batch must not depend on the network, and a stale
    `origin/main` ref simply under-reports rather than blocking anything.
    """
    # ⚠ The module's own `run()`, not `subprocess.run` — it merges stdout and stderr
    # and never raises, which is what every other git call here relies on, and what
    # the tests fake.
    out = run(["git", "-C", str(HERE.parent), "rev-list", "--count",
               "HEAD..origin/main"]).strip()
    try:
        return int(out)
    except ValueError:
        # No such ref, not a repository, or git said something else entirely.
        return None


def code_state() -> str:
    """A name for the program this attempt will actually run.

    ⚠ `rev + "+dirty"` DOES NOT IDENTIFY CODE. Most of the ledger's rows are stamped
    `0d6cc28+dirt`, and two rows carrying that string can be two different programs —
    the flag says only that something was uncommitted, never what. Uncommitted work is
    normal here and is not the problem; being unable to tell one uncommitted state
    from the next is.

    So a dirty tree is fingerprinted by its CONTENT, not by a boolean.
    `abc1234+9f2c1e04` changes the moment the working tree does, which is what makes a
    pinned batch enforceable at all.

    `diff HEAD` covers staged and unstaged changes to tracked files; `status
    --porcelain` is folded in because it lists UNTRACKED paths, and a brand new
    `tools/civ6_*.py` is exactly the kind of thing that appears mid-session and
    changes what runs. ⚠ The limit worth knowing: an untracked file's CONTENT is not
    hashed, only its existence, so editing one in place will not break a pin.

    ★★★★★ THE TREE THAT PLAYS THE GAME IS OFTEN NOT A GIT CHECKOUT AT ALL.
    `/Users/civvis/civvis-settler-harness` — the copy most real attempts run from —
    has no `.git`, and `run()` returns stdout+stderr, so `git rev-parse` handed back
    its own failure and the ledger recorded rows stamped:

        "code_rev": "fatal: not a git repository (or any of the parent
                     directories): .git+036c4dc7"

    Worse than ugly: the `+036c4dc7` half is a hash of that same error text, so it is
    IDENTICAL for every non-repo tree and two genuinely different programs pin alike —
    the exact failure this function exists to prevent, wearing a different costume.

    So a revision is accepted only if it LOOKS like one, and a tree with no revision
    is named by hashing what will actually run.
    """
    root = HERE.parent
    rev = run(["git", "-C", str(root), "rev-parse", "--short", "HEAD"]).strip()
    if not re.fullmatch(r"[0-9a-f]{7,40}", rev):
        return f"nogit+{_tree_fingerprint(root)}"
    tree = (run(["git", "-C", str(root), "status", "--porcelain"])
            + run(["git", "-C", str(root), "diff", "HEAD"]))
    if tree.strip():
        return f"{rev}+{hashlib.sha1(tree.encode()).hexdigest()[:8]}"
    return rev


def _tree_fingerprint(root: Path) -> str:
    """Hash what a non-git tree will actually run: the harness and the mod.

    Only the files that decide behaviour, so an unrelated log or screenshot dropped
    beside them does not invent a new program. Read failures are folded in by name
    rather than skipped — a file that cannot be read is itself a difference.
    """
    digest = hashlib.sha1()
    targets = sorted(
        path
        for pattern in ("civ6_*.py", "civ6_control/*.py", "civ6_control/mod/*")
        for path in (root / "tools").glob(pattern)
        if path.is_file()
    )
    for path in targets:
        digest.update(str(path.relative_to(root)).encode())
        try:
            digest.update(path.read_bytes())
        except OSError as exc:
            digest.update(f"unreadable:{exc}".encode())
    return digest.hexdigest()[:8]


def reserved_self_play_hold_description(path: Path | None = None) -> str | None:
    """Human-readable active reserved self-play hour hold, or None when clear."""
    held = self_play_hour.active_hold(path)
    return self_play_hour.describe_hold(held) if held is not None else None


def wait_for_reserved_self_play_hold(
    path: Path | None = None, *, poll_s: float = RESERVED_HOLD_POLL_SECONDS, sleep=time.sleep
) -> int:
    """Wait cleanly between games while a reserved self-play benchmark hour holds the lane.

    Never interrupts a game in play and never spends `blocked_streak`; returns
    the number of poll sleeps performed (0 when no hold is active).
    """
    waits = 0
    while True:
        held = reserved_self_play_hold_description(path)
        if held is None:
            return waits
        if waits == 0 or waits % 20 == 0:
            print(f"[self-play-hour] waiting between games while reserved benchmark hour "
                  f"holds the lane ({held})", flush=True)
        sleep(poll_s)
        waits += 1


def blocked_reason() -> str | None:
    """Why an attempt cannot BEGIN, or None if it can. Checked before spending a rung.

    ⚠ THIS IS A DIFFERENT QUESTION FROM "DID THE ATTEMPT LOSE", and conflating the two
    is what cost the frozen-build batch. A game that starts and is conquered on turn
    240 is evidence. A game that never starts is the absence of evidence, and the two
    were indistinguishable to a loop that counted iterations.

    Deliberately cheap and deliberately narrow: it names only preconditions this
    harness cannot itself supply, so it can be polled every few seconds without
    becoming its own reason for a slow run. The durable operator halt comes first,
    because it is an explicit instruction not to start and must not be hidden by a
    later failed precondition. `launcher` is imported rather than re-implemented so
    there is ONE definition of "Steam is up" — the check here and the `SystemExit`
    inside `launcher.launch` must never be able to disagree.
    """
    halt = gamelock.operator_halt_description()
    if halt is not None:
        return halt
    if not launcher.steam_running():
        return "the Steam client is not running"
    binary = launcher.game_binary()
    if not binary.is_file():
        return f"game binary not found: {binary}"
    return host_health.too_busy()


def wake_steam() -> None:
    """Ask Steam to come back, in the background so it cannot steal the game's focus.

    Best effort. The harness already quits Civ 6, `pkill`s its children and clicks
    modal buttons through System Events, so starting the client it depends on is well
    inside what it already does — and the alternative, discovered the hard way, is a
    machine that sits idle all night because one app exited at a login.
    """
    run(["open", "-ga", "Steam"], timeout=30.0)


def tail_of(path: Path, limit: int = 200) -> str:
    """The last thing a dead attempt said, for the ledger row that records the hole.

    A blocked row whose reason is "no turn observed" tells the next reader nothing
    they could act on. The play log's final line is usually the whole diagnosis —
    "the Steam client is not running; the game cannot initialise" — and it costs one
    read to carry it into the ledger instead of leaving it in a file nobody opens.
    """
    try:
        lines = [ln.strip() for ln in path.read_text(errors="replace").splitlines()]
    except OSError:
        return ""
    for line in reversed(lines):
        if line:
            return line[:limit]
    return ""


def settings_mismatch(asked: dict, dealt: dict) -> dict:
    """Which requested lobby settings the game did NOT deal.

    ⚠⚠ THIS LIVED IN TWO PLACES AND THE TEST OWNED THE SECOND COPY. `main` built the
    comparison inline and `test_civ6_civvis_climb` re-declared it "in the same
    shape" — so adding `leader` to the shipped tuple left the test asserting on the
    old one, green, and blind. Same failure as [[civvis-civ6-one-table-one-formatter]]:
    a rule with two spellings drifts, and the copy that drifts is the one nobody
    runs. One function, called by both.

    `asked` is keyed by ledger field name, `dealt` by the `seat` event's own key,
    because those two vocabularies genuinely differ (`map_size` vs `size`) and
    pretending otherwise is how the wrong field gets compared.
    """
    return {
        field: {"asked": want, "dealt": dealt.get(key)}
        for field, key, want in (
            ("difficulty", "difficulty", asked.get("difficulty")),
            ("map_size", "size", asked.get("map_size")),
            ("speed", "speed", asked.get("speed")),
            # The picker is OCR over a DLC-dependent list and `civ6_play` refuses to
            # start when it cannot verify the pick — but "refused to start" and
            # "started as someone else" are different failures, and only this line
            # can tell them apart after the fact.
            ("leader", "leader", asked.get("leader")),
        )
        # A falsy `want` is a deliberate "deal me anything" (`--leader ""`), or a
        # field this caller did not ask about. Neither can mismatch.
        # ⚠ Absent is not wrong either: an export naming nothing must not be
        # reported as the game having dealt the wrong rung.
        if want and dealt.get(key) is not None and dealt.get(key) != want
    }


def longest_idle_settler(events: Path) -> int:
    """The longest run of turns a settler sat still while it still had movement.

    ⚠⚠⚠ MEASURED ACROSS THE WHOLE ARCHIVE 2026-08-03: 54 of 142 runs of >=50 turns
    (38%) park a settler for >=15 consecutive turns at FULL movement, median streak
    37 turns, worst 143. It is invisible on every instrument the ladder already has.

    The tell is `moves > 0` with an UNCHANGED position. A settler that is BLOCKED
    spends its movement and fails; one that is never asked to move keeps it. So a
    high number here is not "the map was hard", it is "nobody told this unit
    anything" — on run `civvis-20260803T231038Z` the settler's last order was on
    turn 70 and it sat at full movement for the remaining 100+ turns while
    `desired_cities` was 7 and the empire finished with 4.

    ⚠ It also freezes PRODUCTION: `advanced_units` computes
    `decline_settlers = counts.settlers > 0`, so one idle settler stops CIVVIS
    building another. That run ordered no settler between turns 51 and 134.

    ⚠ And the journal reports it as working — "Settler marching to (6, 34) | 1 tiles
    away, the site is worth 152.4" — so `why.log` cannot be used to detect it and
    the applied-order rate never dips, because no order is issued to fail.
    """
    best, current = 0, {}
    previous: dict[int, tuple] = {}
    try:
        stream = events.read_text(errors="replace").splitlines()
    except OSError:
        return 0
    for line in stream:
        if '"state"' not in line:
            continue
        try:
            event = json.loads(line)
        except ValueError:
            continue
        if event.get("kind") != "state":
            continue
        for unit in event.get("units") or []:
            if unit.get("kind") != "UNIT_SETTLER":
                continue
            uid = unit.get("id")
            here = (unit.get("x"), unit.get("y"))
            has_moves = (unit.get("moves") or 0) > 0
            if previous.get(uid) == here and has_moves:
                current[uid] = current.get(uid, 0) + 1
            else:
                current[uid] = 0
            previous[uid] = here
            best = max(best, current[uid])
    return best


def settler_captures_of(run_dir: Path) -> tuple[int | None, list[dict] | None]:
    """How many settlers the run lost to capture, and the turn and mechanism of each.

    ★★★★★ 24 SETTLERS IN TEN RUNS ON 2026-08-28 AND NO COLUMN SHOWED ONE. The
    mod's `unit_lost` fires for a settler that founds a city and for one the
    barbarians take, and the two are byte-identical. The operator's standing
    rule is that every capture is analysed and fixed; a ledger that cannot see
    them cannot enforce it. `civ6_settler_captures` subtracts the `found`
    events (and prefers the mod's `unit_captured` where a run has it), so this
    is the same count the CLI's `--all` census prints.

    Exception-safe: a detector failure must never cost the row.
    """
    if not (run_dir / "events.jsonl").is_file():
        return None, None
    try:
        captures = civ6_settler_captures.detect_captures(run_dir)
    except Exception as exc:  # noqa: BLE001 — the row is worth more than the column
        print(f"  ⚠ settler-capture detector failed on {run_dir.name}: {exc}", flush=True)
        return None, None
    return len(captures), [{"turn": c["turn"], "mechanism": c["mechanism"]} for c in captures]


def write_settler_capture_dossiers(tag: str) -> Path | None:
    """Write `settler_captures.md` beside a finished run when it lost a settler.

    The operator's rule is "deeply analyze what happened" — every time. The
    dossier is the analysis the detector can do on its own: the settler's last
    three frames, the hostiles and guard around it, its orders, the journal
    lines, and the mechanism. Returns the path written, or None when there was
    nothing to write. Never raises: a dossier failure must not break the loop.
    """
    run_dir = RUN_ROOT / tag
    try:
        if not (run_dir / "events.jsonl").is_file():
            return None
        captures = civ6_settler_captures.detect_captures(run_dir)
        if not captures:
            return None
        path = run_dir / "settler_captures.md"
        path.write_text(civ6_settler_captures.render_markdown(tag, captures))
        print(f"  ⚠ {len(captures)} settler(s) captured — dossiers in {path}", flush=True)
        return path
    except Exception as exc:  # noqa: BLE001 — reporting must never end the ladder
        print(f"  ⚠ settler-capture dossier failed on {tag}: {exc}", flush=True)
        return None


def reached_a_turn(record: dict) -> bool:
    """Whether a run's row shows a game turn. `None` (no turn event) and the
    `-1` that `civ6_play` writes for a game refused before its first turn both
    mean no; a bool is not a turn."""
    turn = record.get("last_turn")
    return isinstance(turn, int) and not isinstance(turn, bool) and turn >= 0


def outcome_of(tag: str) -> dict:
    """The run's own summary, MERGED with what its event stream says.

    ⚠ THIS USED TO RETURN THE SUMMARY AND STOP. The summary has no `cities`, so every
    ledger row read `cities: None` — the one column that would have shown the empire
    growing from 1 to 4 was blank for the whole day, and comparisons fell back to
    reading individual runs by hand. Preferring one source over the other loses
    whatever only the other one holds; take both.
    """
    merged: dict = {}
    run_dir = RUN_ROOT / tag
    summary = run_dir / "summary.json"
    if summary.exists():
        try:
            merged = json.loads(summary.read_text())
        except ValueError:
            merged = {}
    # A child can exit after exporting turns but before `civ6_play` reaches its
    # summary writer. The outer climb records that distinct failure in a
    # sidecar, so a later ledger backfill does not turn the row back into an
    # unexplained ordinary exit.
    child_exit = run_dir / "exit.json"
    if child_exit.exists():
        try:
            detail = json.loads(child_exit.read_text())
        except ValueError:
            detail = None
        if isinstance(detail, dict):
            merged["child_exit"] = detail
    events = run_dir / "events.jsonl"
    last_turn, seat, victory, ended_on_screen = None, None, None, None
    if events.exists():
        for line in events.read_text(errors="replace").splitlines():
            try:
                event = json.loads(line)
            except ValueError:
                continue
            kind = event.get("kind")
            if kind == "turn":
                last_turn = event
            elif kind == "seat":
                seat = event
            elif kind in ("victory", "defeat", "gameover"):
                victory = event
                # The mod's terminal event is emitted by the game core BEFORE it
                # halts, so unlike the end-screen autoclose below it actually
                # arrives. See the note under `reached_end_screen`.
                #
                # ⚠⚠⚠ EXCEPT A RIVAL'S DEFEAT, WHICH IS AN ELIMINATION AND NOT AN
                # ENDING. A rival's VICTORY does end the game — that is the
                # deliberate choice explained below — but one civ being knocked
                # out leaves the others playing. Run `civvis-20260830T104408Z`
                # emitted
                #
                #     {"kind":"defeat","ours":false,"player":11,"turn":38}
                #
                # for a seat that was eliminated on turn 38, and then played on
                # to turn 88. The row recorded `end_screen_turn = 38` for a game
                # that ran fifty turns longer, and — because
                # `resume_from_autosave` refuses a run that already reached an
                # end screen — it blocked the reload of the FIRST wedge the
                # handoff ever handed to the climb, with `AutoSave_0088.Civ6Save`
                # sitting on disk.
                #
                # ⚠ Only an explicit `ours: false` is excluded: a `defeat` event
                # from before the flag existed carries no opinion, and treating
                # it as ours is what every older row already assumes.
                if not (kind == "defeat" and event.get("ours") is False):
                    ended_on_screen = event
            # ★★★★ A GAME THAT ENDED IS NOT A GAME THAT HUNG. Civilization VI's
            # end-game screen halts the game core, so the agent stops exporting and
            # the harness times out — and every such run was written down as
            # `stalled: no event for 240s` with a blank outcome. Attempt 2 was
            # photographed on the DEFEAT screen and recorded exactly that way.
            #
            # ⚠ This records that the game ENDED, never who won. `won()` still
            # demands the mod's victory event naming us.
            #
            # ⚠⚠⚠ AND IT WAS KEYED ON AN EVENT THAT HAS NEVER ONCE BEEN EMITTED.
            # Measured across every run on this machine:
            #
            #     250 runs, 145 `autoclose_armed` for EndGameMenu, ZERO `autoclose`
            #
            # `armed` fires when the context registers its handler, which happens at
            # game START — line 19 of a real run's `events.jsonl`. The `autoclose`
            # that this looked for cannot happen at all: Civilization VI halts the
            # Game Core when it shows the end-of-game screen, so the shim is ticking
            # off a frame loop that has stopped.
            #
            # So `reached_end_screen` read `None` on all 250 rows while its name
            # promised the opposite, and the paragraph above — a real finding —
            # described a column that could not deliver it. The evidence that DOES
            # exist is the mod's own terminal event, emitted by the game core before
            # it halts. Take that.
            #
            # ⚠ Deliberately ALSO counts a rival's victory: the question this
            # answers is "did the game reach its end", not "did we win". The
            # terminal event is captured in the `victory` branch above — this is
            # an `elif` chain, so setting it here as well would be unreachable.
            elif kind == "autoclose" and event.get("screen") == "EndGameMenu":
                ended_on_screen = event
    settlers_captured, settler_captures = settler_captures_of(run_dir)
    from_events = {
        "tag": tag,
        "last_turn": (last_turn or {}).get("turn"),
        "last_score": (last_turn or {}).get("score"),
        "rival_best": (last_turn or {}).get("rival_best"),
        "lead": (last_turn or {}).get("lead"),
        "cities": (last_turn or {}).get("cities"),
        "army": (last_turn or {}).get("army"),
        "met": (last_turn or {}).get("met"),
        "seat": seat,
        # A settler nobody ordered. See `longest_idle_settler` — 38% of runs
        # park one, and no other column in this row can show it.
        "idle_settler_turns": longest_idle_settler(events) or None,
        # A settler the barbarians TOOK, counted and named by mechanism. See
        # `settler_captures_of`: `unit_lost` alone cannot tell a capture from a
        # city founded, and the operator's rule is that every one is analysed.
        "settlers_captured": settlers_captured,
        "settler_captures": settler_captures,
        # ⚠ The civ is the largest single covariate on a row and it was only ever
        # reachable by digging into the nested `seat` blob, so no ledger query ever
        # grouped by it. Promote both to columns: `civ`/`leader` are what Civ 6
        # DEALT, and the caller records `leader_asked` beside them, so a row where
        # the picker missed reads as a mismatch instead of as a clean sample.
        "civ": (seat or {}).get("civ"),
        "leader": (seat or {}).get("leader"),
        "victory": victory,
        # True means Civilization VI showed its end-of-game screen: the run
        # FINISHED. It says nothing about who won.
        "reached_end_screen": bool(ended_on_screen) or None,
        "end_screen_turn": (ended_on_screen or {}).get("turn"),
    }
    # The event stream wins where it has an answer; the summary keeps `reason` and
    # anything else only it records.
    for key, value in from_events.items():
        if value is not None or key not in merged:
            merged[key] = value
    return merged


def publish_t9_opening_for_reload(tag: str, record: dict) -> None:
    """Keep the original native opening available after an interrupted T9 run.

    A continuation's seat counts living majors, not the starting roster.
    Interrupted openings used to stay on this host (if saved at all) while
    the final continuation was published. Queue the opening alongside the
    reload, without holding up the game or inventing a terminal result.
    """
    if not re.fullmatch(r"civvis-t9-[0-9]{8}T[0-9]{6}Z", tag):
        return
    seat = record.get("seat")
    turn = record.get("last_turn")
    if (not isinstance(seat, dict) or (seat.get("kind"), seat.get("ctx"), seat.get("run")) != ("seat", "agent", tag)
            or any(type(seat.get(key)) is not int for key in ("players", "map_seed", "game_seed"))
            or type(turn) is not int or turn < 1):
        return
    for event in (record.get("outcome"), record.get("victory")):
        if isinstance(event, dict) and (event.get("kind") in ("victory", "gameover")
                                        or (event.get("kind") == "defeat" and event.get("ours") is not False)):
            return
    run_dir = RUN_ROOT / tag
    path = run_dir / "summary.json"
    temporary = None
    try:
        try:
            partial = json.loads(path.read_bytes())
        except FileNotFoundError:
            # A hard kill can bypass the player's shutdown hook. The native
            # header and turn received by this climb are all we can attest.
            partial = {"tag": tag, "partial": True, "reason": "interrupted before reload",
                       "finished_utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ"),
                       "difficulty": seat.get("difficulty"), "last_turn": turn,
                       "last_score": record.get("last_score"), "outcome": None}
        if (not isinstance(partial, dict) or partial.get("tag") != tag
                or partial.get("partial") is not True or partial.get("outcome") is not None
                or "diagnostic" in partial):
            return
        if partial.get("seat") is None:
            partial["seat"] = seat
            with tempfile.NamedTemporaryFile(mode="w", dir=run_dir,
                                             prefix=".opening-summary-", delete=False) as handle:
                temporary = Path(handle.name)
                json.dump(partial, handle, indent=2, sort_keys=True)
                handle.write("\n")
            os.replace(temporary, path)
        elif partial["seat"] != seat:
            return
        from civ6_play import publish_run_in_background
        publish_run_in_background(run_dir)
    except (OSError, ValueError) as error:
        print(f"[resume] opening receipt for {tag} not published: {error}", flush=True)
    finally:
        if temporary is not None:
            try:
                temporary.unlink(missing_ok=True)
            except OSError:
                pass  # publishing evidence must never prevent reloading


def record_unexplained_child_exit(tag: str, watcher_reason: str | None,
                                  returncode: int | None, outcome: dict) -> dict | None:
    """Persist a child exit which bypassed ``civ6_play``'s summary writer.

    The outer watcher sees a completed child as ``exited`` whether the game
    finished cleanly or the process disappeared mid-turn. A real summary is
    authoritative for the former. For the latter, preserve the actual child
    status and the event stream's last observed state beside the run and in the
    ledger row instead of calling it an undifferentiated attempt exit.
    """
    if watcher_reason != "exited":
        return None
    run_dir = RUN_ROOT / tag
    if (run_dir / "summary.json").exists():
        return None
    detail = {
        "watcher_reason": watcher_reason,
        "returncode": returncode,
        "last_observed": {
            key: outcome.get(key)
            for key in ("last_turn", "last_score", "rival_best", "cities", "army")
        },
    }
    try:
        run_dir.mkdir(parents=True, exist_ok=True)
        (run_dir / "exit.json").write_text(json.dumps(detail, sort_keys=True) + "\n")
    except OSError:
        # Reporting must not turn an already-ended game into a lost ledger row.
        pass
    return detail


def won(record: dict) -> bool:
    """Did WE win, at the difficulty we asked for?

    ⚠⚠ THIS USED TO RETURN TRUE FOR ANY `victory` EVENT. Civilization VI emits one
    when ANY team wins, and the mod faithfully reports whose it was in `won` — so a
    rival's victory would have been recorded in the ladder as ours. That is the worst
    failure this harness could have: a false claim is worse than no win, because it
    stops the search and poisons the record.
    """
    for candidate in (record.get("victory"), record.get("outcome")):
        if not isinstance(candidate, dict):
            continue
        if candidate.get("kind") == "victory" and candidate.get("won") is True:
            # And it only counts at the rung we asked for: `setup: "(absent)"` on this
            # build means several requested settings never applied, so the seat event
            # read back from INSIDE the game is the only trustworthy witness.
            seat = record.get("seat") or {}
            asked = record.get("difficulty_asked")
            got = seat.get("difficulty")
            if asked is not None and got is not None and asked != got:
                print(f"  ⚠ victory at {got}, not the {asked} that was asked for",
                      flush=True)
                return False
            return True
    return False


# How much lock time an attempt may be credited before it is abandoned.
LOCK_CREDIT_CAP_S = 7200.0


def screen_locked() -> bool:
    """Whether the macOS console session is locked.

    Same probe as `civ6_play.screen_locked`, duplicated rather than imported
    because this script runs `civ6_play` as a SUBPROCESS and does not import it.
    """
    try:
        result = subprocess.run(["ioreg", "-n", "Root", "-d1"],
                                capture_output=True, text=True, check=False)
    except OSError:
        return False
    return 'CGSSessionScreenIsLocked"=Yes' in result.stdout


def attempt_ceiling(args) -> float:
    """The hard wall-clock bound the child will actually honour.

    One number, derived once, so the child's ceiling and the outer watchdog
    cannot drift apart. They did: `civ6_play --timeout` stopped being a hard stop
    in #1532 and this watchdog stayed at `--timeout + 600`, which put a 6000 s
    kill underneath 8100 s of legitimate budget. Mirrors `civ6_play`'s own
    default so the two agree when neither is passed.
    """
    if args.timeout_ceiling is not None:
        return float(args.timeout_ceiling)
    return float(args.timeout) * 1.5


def wait_watching_the_turn(play, tag: str, hard_timeout_s: float,
                           frozen_s: float, locked_probe=None,
                           paused_probe=None) -> str:
    """Wait for the attempt, and kill it if its TURN stops advancing.

    ★★★★★ AN IN-LOOP WATCHDOG CANNOT CATCH A BLOCKED HARNESS. `civ6_play` has
    `--frozen-seconds`, which watches the turn from inside its own poll loop —
    and on 2026-08-02 that did not save run civvis-20260802T064240Z. It wedged
    at turn 206 on `WorldCongressBetweenTurns` and sat there for over ten
    minutes with the flag armed: no rescue line, no `summary.json`, so `follow`
    had never returned. Replaying that run's own `events.jsonl` shows the in-loop
    logic would have fired, so the logic was right and simply never ran.

    ⚠ THE MOD APPENDS TO `events.jsonl` FROM INSIDE THE GAME, independently of
    whether the Python harness is executing. A file that keeps growing proves the
    GAME is alive, not the HARNESS. If `civ6_play`'s loop is blocked — in
    `on_event`, in `keep_foreground`, in an AppleScript that never returns — the
    code that would fire its watchdog is not running. Only a watcher in ANOTHER
    process can see that, and the climb is already that process.

    The attempt had to be cleared by hand. `play.wait(timeout=...)` would
    otherwise have burned its full hundred minutes.

    ⚠ Deliberately MORE PATIENT than the in-loop watchdog (480s). This is the
    last resort, it kills a run that may merely be slow, and the cheaper guard
    gets first refusal.

    ⚠ Arms only once a turn has been SEEN — setup emits none, and killing every
    attempt before it starts is the failure mode this guard must not have.
    """
    events = RUN_ROOT / tag / "events.jsonl"
    deadline = time.time() + hard_timeout_s
    last_turn, last_turn_at, offset = None, time.time(), 0
    # ⚠ CAP THE CREDIT. Pausing the clock while locked is right, but an
    # UNBOUNDED pause means a machine left locked overnight holds the game
    # forever and the attempt never resolves — the first version of this fix
    # spun exactly that way in its own test. Past the cap, give up and SAY it
    # was the lock, so the row is not filed as a mysterious timeout.
    locked_total, said_locked = 0.0, False
    lock_credit_cap = LOCK_CREDIT_CAP_S
    # ⚠ INJECTED, not read from the module. Reading the real screen made every
    # OTHER test in this file depend on whether the developer's machine happened
    # to be locked — and on a locked machine they spun forever, because each
    # locked slice extends the deadline it is racing.
    is_locked = locked_probe if locked_probe is not None else screen_locked
    # The operator's Pause (`civ6_control.live_pause`): the mod holds our turn
    # on purpose, so the turn not moving is the point, not a wedge. Injected
    # for the same reason as the lock probe.
    is_paused = paused_probe if paused_probe is not None else live_pause.requested
    said_paused = False
    while time.time() < deadline:
        slice_started = time.time()
        try:
            play.wait(timeout=20.0)
            # The player may have been interrupted after its own atexit
            # shutdown uninstalled the control mod. Capture any still-live
            # child before teardown, but only for a run that actually emitted
            # a turn; a stale game present before this attempt is never adopted.
            if last_turn is not None:
                remember_cleanup_game_processes(tag)
            # ⚠⚠ A PLAYER KILLED FROM OUTSIDE WHILE THE TURN WAS STALE IS A
            # FROZEN ATTEMPT, NOT A FINISHED ONE — and only "frozen" reaches
            # `resume_from_autosave`. The external wedge watchdog signals the
            # player after five minutes of no synchronized progress, long
            # before `frozen_s` (900 s) elapses here, so every wedge it caught
            # was classified "exited" and the autosave on disk was discarded.
            # Seven `-contN` runs exist, all from 08-17..19; NONE since the
            # watchdog began signalling, which is exactly the window in which
            # parked cores became the dominant way a run dies.
            # ⚠⚠ AND THE WATCHDOG SAYS SO IN WRITING, BECAUSE ITS CLOCK IS NOT
            # THIS ONE. The stale-turn test below assumes the handoff arrives
            # after five one-minute no-progress samples. Its OTHER trigger — a
            # unit blocker repeated on one turn — needs no such wait: the mod
            # re-raises the blocker every few seconds, so six sightings arrive
            # inside two minutes. Run `civvis-20260831T085324Z-cont1` reloaded
            # AutoSave_0119, re-wedged at t120 on ENDTURN_BLOCKING_UNITS, and
            # was handed over at 09:44:13 — two minutes after its first turn.
            # The turn was stale for well under 240 s, this read "exited", and
            # the game was filed as killed at t120 with two resumes unspent.
            # The watchdog writes `WEDGE_HANDOFF_MARKER` into the run before it
            # signals the player, whichever trigger fired; that is the signal,
            # and the clock is only the fallback for a watchdog too old to
            # write it.
            handoff = wedge_handoff(tag)
            if handoff is not None:
                # The play harness writes the same marker when it ends a hung
                # rival turn itself (`civ6_control.watch.write_stall_handoff`).
                who = ("the play harness" if handoff.get("by") == "civ6_play"
                       else "the wedge watchdog")
                print(f"[watchdog] {who} handed {tag} over at turn "
                      f"{handoff.get('turn', last_turn)} "
                      f"({handoff.get('reason') or 'no reason recorded'}); "
                      f"treating the attempt as frozen so its autosave can be "
                      f"reloaded", flush=True)
                return "frozen"
            if (last_turn is not None
                    and time.time() - last_turn_at > EXIT_WHILE_STALE_S):
                print(f"[watchdog] the player exited with turn {last_turn} "
                      f"stale for "
                      f"{time.time() - last_turn_at:.0f}s; treating the "
                      f"attempt as frozen so its autosave can be reloaded",
                      flush=True)
                return "frozen"
            return "exited"
        except subprocess.TimeoutExpired:
            pass
        # ⚠⚠ A LOCKED SCREEN IS NOT A STALLED GAME, AND BOTH CLOCKS READ IT AS ONE.
        #
        # `civ6_play` waits at the macOS authentication boundary rather than
        # scripting past it, which is correct — but neither timer here knew that.
        # `deadline` is wall clock, and `last_turn_at` cannot advance while the
        # game is not being driven, so a lock long enough to cross `frozen_s`
        # killed an attempt that was doing nothing wrong.
        #
        # Live: run `civvis-20260804T102440Z` reached **turn 82, 4 cities, score
        # 185** and was stopped by "attempt exceeded its own timeout" after the
        # session locked mid-game. The game was healthy; only the operator's
        # screen was not.
        #
        # So credit the locked interval back to BOTH timers. When the screen is
        # never locked — the normal case — this changes nothing at all.
        #
        # ⚠ `continue`, not merely a credit: while the screen is locked the turn
        # CANNOT advance, so freshness is unjudgeable and the frozen check below
        # must not run at all. Crediting the interval and falling through still
        # killed the attempt — the first version of this fix did exactly that,
        # and `test_a_locked_screen_does_not_kill_a_healthy_attempt` caught it.
        # ⚠ No cap, unlike the lock below: a pause is an explicit operator
        # request that stands until the operator lifts it, and the page that
        # asked for it says so on screen the whole time.
        if is_paused():
            paused_for = time.time() - slice_started
            deadline += paused_for
            last_turn_at += paused_for
            if not said_paused:
                print("[watchdog] the operator paused the game; the attempt "
                      "clock is held until it resumes", flush=True)
                said_paused = True
            continue
        if said_paused:
            print("[watchdog] the operator resumed the game; the attempt "
                  "clock runs again", flush=True)
            said_paused = False
        if is_locked():
            locked_for = time.time() - slice_started
            if locked_total + locked_for > lock_credit_cap:
                print(f"[watchdog] screen has been locked for "
                      f"{locked_total / 60.0:.0f} min, past the "
                      f"{lock_credit_cap / 60.0:.0f} min credit cap; giving up "
                      f"on this attempt", flush=True)
                play.send_signal(signal.SIGTERM)
                try:
                    play.wait(timeout=60.0)
                except subprocess.TimeoutExpired:
                    play.kill()
                return "locked"
            deadline += locked_for
            last_turn_at += locked_for
            locked_total += locked_for
            if not said_locked:
                print("[watchdog] screen is locked; the attempt clock is paused "
                      "until it unlocks", flush=True)
                said_locked = True
            continue
        if said_locked:
            print(f"[watchdog] screen unlocked; {locked_total / 60.0:.1f} min of "
                  f"lock time was credited back to the attempt", flush=True)
            said_locked = False
        # Read only what is new. The file reaches tens of megabytes on a long
        # run and this loop runs every twenty seconds for the whole attempt.
        try:
            with events.open("rb") as handle:
                handle.seek(offset)
                fresh = handle.read()
                offset = handle.tell()
        except OSError:
            continue
        for line in fresh.splitlines():
            try:
                turn = json.loads(line).get("turn")
            except (ValueError, AttributeError):
                continue
            if isinstance(turn, int) and (last_turn is None or turn > last_turn):
                last_turn, last_turn_at = turn, time.time()
        if last_turn is not None and time.time() - last_turn_at > frozen_s:
            print(f"[watchdog] turn {last_turn} has not advanced in "
                  f"{frozen_s:.0f}s and the harness has not noticed; killing the "
                  f"attempt from outside", flush=True)
            play.send_signal(signal.SIGTERM)
            try:
                play.wait(timeout=60.0)
            except subprocess.TimeoutExpired:
                play.kill()
            return "frozen"
    return "timeout"


# How stale the turn must be when the player exits for the attempt to be read
# as frozen rather than finished. The external wedge watchdog confirms a wedge
# over five one-minute samples, so anything past four minutes of no new turn is
# its signal arriving, not a game ending on its own.
EXIT_WHILE_STALE_S = 240.0

#: The file `civvis-agent-wedge-watchdog.sh` writes into a run's directory the
#: moment it hands that run to the climb for an autosave reload — BEFORE it
#: signals the player, so the climb finds it however quickly the player exits.
#: The name is pinned on both sides by `test_ops_wedge_watchdog.py`. The play
#: harness writes it too, when it ends a hung rival turn itself
#: (`civ6_control.watch.STALL_HANDOFF_MARKER`, pinned by `test_civ6_watch.py`).
WEDGE_HANDOFF_MARKER = "wedge-handoff.json"


def wedge_handoff(tag: str) -> dict | None:
    """What the wedge watchdog wrote when it handed this run over, or None.

    Existence is the signal. The body — turn, reason, time — is for the log and
    the forensics; a marker this cannot parse still hands the run over, because
    the watchdog only ever writes it on the reload branch.
    """
    marker = RUN_ROOT / tag / WEDGE_HANDOFF_MARKER
    try:
        raw = marker.read_text()
    except OSError:
        return None
    try:
        detail = json.loads(raw)
    except ValueError:
        return {}
    return detail if isinstance(detail, dict) else {}


# A game frozen before this turn is redone from scratch faster than it is
# reloaded (the load flow itself takes minutes and a fresh map is cheap early).
RESUME_MIN_TURN = 20


def resolvable_win_rate(attempts: int, baseline: float = 0.25,
                        alpha: float = 1.959963984540054,
                        beta: float = 0.8416212335729143) -> float | None:
    """The smallest win rate a batch of this size could tell apart from
    `baseline`, at 5% significance and 80% power, one arm each.

    ⚠⚠ A BATCH THAT REPORTS A RESULT WITHOUT ITS POWER IS HOW AN UNDERPOWERED
    NUMBER GETS QUOTED. The live ladder finishes roughly 24 games a day, and
    separating the measured 25% Settler win rate from 40% needs about 152
    games PER ARM — twelve days of the whole ladder for one paired
    comparison. Eight games settle a MECHANISM (did the treatment fire, did
    the pin hold); they settle no effect at all, and the difference has to be
    printed where the operator reads the batch, not left to be worked out
    later from a table nobody opens.

    Returns None when no rate below certainty is separable at this size.
    """
    if attempts < 1:
        return None
    for step in range(1, 1000):
        rate = baseline + step / 1000.0
        if rate >= 1.0:
            return None
        pooled = (baseline + rate) / 2
        need = ((alpha * math.sqrt(2 * pooled * (1 - pooled))
                 + beta * math.sqrt(baseline * (1 - baseline)
                                    + rate * (1 - rate)))
                / (rate - baseline)) ** 2
        if need <= attempts:
            return rate
    return None


def batch_composition_line(reasons) -> str:
    """What the batch actually measured, by how each attempt ended.

    ⚠⚠ A GAME KILLED BY OUR OWN CLOCK IS NOT A LOSS, AND NOTHING SAID SO.
    An attempt that hits the wall-clock ceiling is written to the ledger with
    `reason` set and `outcome.won` left **None** — so every win-rate that
    counts `won == True` over the rows silently scores it as a non-win. Game
    1 of the first pinned batch (2026-08-17) hit the ceiling at turn 203
    while LEADING by 46, under a machine load of ~55 from un-niced eval
    sweeps: a four-times pace collapse, not a stall and not a defeat.

    A batch that does not say how many of its attempts ended that way reads
    exactly like a batch that completed them all, which is the same silent
    truncation `batch_power_line` exists to prevent. Composition is the other
    half of "what did this batch buy".
    """
    total = sum(reasons.values())
    if total == 0:
        return "no attempts were played, so the batch measured nothing"
    completed = reasons.get("stopped", 0)
    parts = ", ".join(
        f"{reason}={count}" for reason, count in sorted(reasons.items())
    )
    line = f"batch composition: {completed}/{total} played to a finish ({parts})"
    if completed < total:
        line += (
            " — an attempt that did not finish is NOT a loss and NOT a "
            "measurement; count wins over the finished ones"
        )
    return line


def batch_power_line(attempts: int, baseline: float = 0.25) -> str:
    """One line naming what this batch can and cannot settle."""
    if attempts <= 1:
        return ("single attempt: a smoke test — one game distinguishes "
                "nothing (live score stdev ~398 on the current build)")
    resolvable = resolvable_win_rate(attempts, baseline)
    if resolvable is None:
        return (f"batch of {attempts}: too small to separate any win rate "
                f"from {baseline:.0%} — a mechanism check, not a measurement")
    return (f"batch of {attempts}: at 80% power this separates "
            f"{baseline:.0%} from {resolvable:.0%} or better, and nothing "
            f"finer — smaller effects need more games PER ARM")


def batch_refresh_seconds(refresh_seconds: float | None, pinned: str | None,
                          attempts: int) -> float | None:
    """The decider-refresh cadence a batch should play under.

    An operator's explicit choice always stands. Otherwise a pinned batch of
    more than one attempt freezes the decider (0): the batch exists to put N
    games on ONE program, and the brain's turn-boundary self-upgrade would
    re-point every game at whatever origin/main had become — the ledger
    stamped `code=3658227b` on a run whose decider walked through four
    revisions. A single attempt keeps the brain's live-upgrade default: the
    ambient loop's whole design is that a merge reaches the very next game.
    """
    if refresh_seconds is not None:
        return refresh_seconds
    if pinned is not None and attempts > 1:
        return 0.0
    return None


#: The two arms of a live screen. See `screen_arm` and `docs/LIVE_SCREEN.md`.
SCREEN_ARMS = ("on", "off")


def screen_stem(tag: str) -> str:
    """The game's own tag under a `<tag>-contN` continuation: the arm belongs
    to the GAME, so every autosave segment of it hashes to the same arm."""
    return re.sub(r"-cont\d+$", "", tag)


def screen_arm(tag: str, gene: str, difficulty: str, lane: str) -> str:
    """Which arm this run plays for `gene`: `on` or `off`, from the run tag.

    ★★★ THE ARM IS DEALT BY THE TAG, NOT CHOSEN. Fifty-nine ledger rows carry a
    `forced` bundle and not one carries a `withheld` control: every live
    "arm" so far was a batch-wide switch rotated by hand against a moving code
    revision, which is a before/after, not an A/B. Hashing the tag gives every
    game an independent coin the operator cannot lean on, keeps the two arms
    interleaved through the same days, builds and rungs, and lets a screen be
    reconstructed from the ledger alone: the recorded `screen_arm` is a fact
    the tag can re-derive. The difficulty and lane are in the hash so a
    screen re-dealt at the next rung or lane is a fresh draw rather than a
    replay of the same coins.
    """
    key = f"{screen_stem(tag)}|{gene}|{difficulty}|{lane}".encode()
    digest = hashlib.blake2b(key, digest_size=8).digest()
    return "on" if int.from_bytes(digest, "big") % 2 else "off"


def screen_words(args, tag: str) -> list[str]:
    """The `civ6_play` words that realise this run's arm of every rule in
    `args.screen_gene` (tags with commas between them): each gene's one flag
    when its arm differs from its live default (an arm equal to the default is
    unarmed), plus the labels the summary records, and why any other rule in
    the slot is idle. Each rule has its own coin, so the arms are independent."""
    arms = {gene: screen_arm(tag, gene, args.difficulty, args.victory)
            for gene in live_screen.split(getattr(args, "screen_gene", None))}
    words = [word for gene, arm in arms.items() for word in genes.screen_arm_flag(gene, arm)]
    if arms:
        words += ["--screen-gene", ",".join(arms), "--screen-arm", ",".join(arms.values())]
    return words + [word for gene, reason in (getattr(args, "screen_idle", None) or {}).items()
                    for word in ("--screen-idle", f"{gene}={reason}")]


def screen_deal(args) -> tuple[list[str], dict[str, str]]:
    """The rules of `args.screen_gene` this batch's games can carry, and why
    each of the others is dealt to none (`live_screen.deal`).

    ⚠ A refusal here loses the RULE, never the batch. `civvis_orders` exits 2
    on a `--with`/`--without` it cannot seat, and by then the supervisor has
    fetched, built and launched — a bad tag in the screen file would stop the
    ladder exactly as a bad force-on tag does (`~/.civvis-live-force-on`
    refuses the whole batch on purpose; a screen must not). `genes.live_arm`
    answers seatability from the registry and the ledger without a build. But
    a rule nobody deals must be loud: it cost all of 2026-12-22.
    """
    return live_screen.deal(live_screen.split(getattr(args, "screen_gene", None)),
                            getattr(args, "with_", []), getattr(args, "without", []))


def write_diagnostic_marker(tag: str, diagnostic: dict) -> None:
    directory = RUN_ROOT / tag
    directory.mkdir(parents=True, exist_ok=True)
    with (directory / "native-diagnostic.json").open("x") as handle:
        handle.write(json.dumps(diagnostic, indent=2, sort_keys=True) + "\n")
        handle.flush()
        os.fsync(handle.fileno())


def check_diagnostic_pins(diagnostic: dict, orders_bin: Path) -> None:
    if code_state() != diagnostic["code_rev"]:
        raise OSError("diagnostic bridge source changed")
    if binary_sha256(orders_bin) != diagnostic["binary_sha256"]:
        raise OSError("diagnostic decider binary changed")


def prepare_save_diagnostic(args, tag: str, code_rev: str,
                            orders_bin: Path) -> tuple[Path, dict]:
    """Freeze the initial input before the ordinary owned player starts."""
    digest = binary_sha256(orders_bin)
    if digest is None:
        raise OSError("diagnostic decider binary could not be checksummed")
    manifest = civ6_save_snapshot.snapshot(
        Path(args.load_save).expanduser().absolute(),
        RUN_ROOT / tag / "native-diagnostic-input", root_tag=tag,
        frozen_tag=tag, continuation_tag=tag, last_turn=None)
    saved = json.loads(manifest.read_text())
    diagnostic = {
        "schema": 1, "kind": "saved_game", "label": args.diagnostic_label,
        "root_tag": tag, "code_rev": code_rev, "binary_sha256": digest,
        "input_manifest": str(manifest), "input_sha256": saved["sha256"],
        "input_bytes": saved["bytes"],
    }
    check_diagnostic_pins(diagnostic, orders_bin)
    write_diagnostic_marker(tag, diagnostic)
    return manifest.parent / saved["archive"], diagnostic


def write_attempt_record(record: dict, diagnostic: dict | None, tag: str) -> None:
    if diagnostic is not None:
        record["diagnostic"] = diagnostic
        (RUN_ROOT / tag / "diagnostic-result.json").write_text(
            json.dumps(record, indent=2, sort_keys=True) + "\n")
    else:
        with LEDGER.open("a") as handle:
            handle.write(json.dumps(record, sort_keys=True) + "\n")


def play_command(args, tag: str, orders_db: Path, orders_bin: Path,
                 load_save: Path | None = None,
                 quarantine: dict[int, int] | None = None,
                 peace_hold: dict[int, int] | None = None) -> list[str]:
    """The `civ6_play` command line for one attempt — or its continuation.

    One builder for both, so a resumed game is driven by exactly the flags the
    original was: the ONLY differences are the run tag (`<tag>-contN`),
    `--load-save`, which swaps the Create Game flow for the Load Game flow,
    and `--deal-session-quarantine` for a rival whose turn hung this game
    (`hung_rival_quarantine`), with `--deal-session-peace-quarantine` for the
    shorter hold on peace asks to it (`hold_hung_rival`).
    """
    return (
        [sys.executable, "-u", str(HERE / "civ6_play.py"),
         "--tag", tag,
         "--orders-db", str(orders_db),
         "--difficulty", args.difficulty,
         "--map", args.map,
         "--map-size", args.map_size,
         "--speed", args.speed,
         "--leader", resolve_live_leader(getattr(args, "leader", None))]
        + (["--players", str(args.players)] if getattr(args, "players", None) else [])
        + (["--rival-mods", ",".join(args.rival_mods)] if getattr(args, "rival_mods", None) else [])
        # Read once per attempt (main); a reload must not read the NEXT game's.
        + ([f"--victories-off={','.join(args.victories_off)}"]
           if getattr(args, "victories_off", None) is not None else [])
        + (["--load-save", str(load_save)] if load_save is not None else [])
        + [
         "--max-turns", str(args.max_turns),
         "--timeout", str(args.timeout),
         "--timeout-ceiling", str(attempt_ceiling(args)),
         "--lock-wait", "30",
         "--report-every", "10",
         "--export-state"]
        + (["--probe-citizens"] if args.probe_citizens else [])
        + (["--campus-specialist"] if args.campus_specialist else [])
        + (["--envoys"] if args.envoys else [])
        + (["--no-envoy-place"] if args.envoys and not args.envoy_place else [])
        + (["--no-envoy-levy"] if args.envoys and not args.envoy_levy else [])
        + (["--no-envoy-consider"] if args.envoys and not args.envoy_consider else [])
        + [
         "--announcement-seconds", "0.05",
         "--era-announcement-seconds", "0.05",
         "--dialogue-seconds", "0.25",
         "--civvis-decides",
         "--civvis-bin", str(orders_bin),
         "--civvis-victory", args.victory,
         "--civvis-strategy", args.strategy]
        + (["--civvis-capture-inputs"] if getattr(args, "capture_decider_inputs", False) else [])
        + (["--civvis-refresh-seconds", str(args.refresh_seconds)]
           if args.refresh_seconds is not None else [])
        + (["--restart-below-leader-ratio", str(args.restart_below_leader_ratio)]
           if getattr(args, "restart_below_leader_ratio", None) is not None else [])
        + (["--no-peace-deterrence"] if args.no_peace_deterrence else [])
        + DEAL_SESSION_FLAGS.get(getattr(args, "deal_sessions", None) or "off", [])
        + (["--deal-ask-on-tick"] if getattr(args, "deal_ask_on_tick", False) else [])
        + (["--deal-counter-refuse"] if getattr(args, "deal_counter_refuse", False) else [])
        + (["--luxury-quote-proposals"] if getattr(args, "luxury_quote_proposals", False) else [])
        + (["--unanswered-proposal-withdraw"]
           if getattr(args, "unanswered_proposal_withdraw", False) else [])
        + (["--dv-join-winner"] if getattr(args, "dv_join_winner", False) else [])
        + (["--wc-join-plurality"] if getattr(args, "wc_join_plurality", False) else [])
        + (["--wc-join-cast"] if getattr(args, "wc_join_cast", False) else [])
        + (["--dv-join-cast"] if getattr(args, "dv_join_cast", False) else [])
        + (["--wc-carry-tie"] if getattr(args, "wc_carry_tie", False) else [])
        + (["--wc-carry-offered"] if getattr(args, "wc_carry_offered", False) else [])
        + (["--wc-join-competitions"] if getattr(args, "wc_join_competitions", False) else [])
        + (["--dv-claim-cast"] if getattr(args, "dv_claim_cast", False) else [])
        + (["--wc-military-edge"] if getattr(args, "wc_military_edge", False) else [])
        + [word for player, last_turn in sorted((quarantine or {}).items())
           for word in ("--deal-session-quarantine", f"{player}:{last_turn}")]
        + [word for player, last_turn in sorted((peace_hold or {}).items())
           for word in ("--deal-session-peace-quarantine", f"{player}:{last_turn}")]
        + (["--no-counter-resolutions"] if args.no_counter_resolutions else [])
        + [flag for treatment in args.with_
           for flag in ("--civvis-with", treatment)]
        + [flag for treatment in args.without
           for flag in ("--civvis-without", treatment)]
        # The dealt arm of a live screen, from the tag: `<tag>-contN` hashes
        # to the game's own arm, so a continuation inherits it by construction.
        + screen_words(args, tag)
        + (["--civvis-war-from-plan"] if args.war_from_plan else [])
        + (["--settler-escort-cap-sync"] if args.settler_escort_cap_sync
           else ["--no-settler-escort-cap-sync"])
        + [
         "--tile-export-every", str(args.tile_export_every),
         # The mid-turn frames (docs/LIVE_TACTICS.md §8, §11). The combat
         # frame was never forwarded here, so no ladder run has played it.
         "--combat-frames", str(args.combat_frames),
         "--replan-frames", str(args.replan_frames),
         "--window-side", "left",
         "--window-frac", "0.5", "--window-vfrac", "0.5"]
    )


# ★★ ONE FIRAXIS SELF-PLAY GAME, WHEN ASKED FOR. Operator 2026-11-24, for the
# speed timeline: how long one real Civilization VI game takes when Firaxis's
# own AI plays every seat, timed on this machine by the lane itself.
#
# Creating this file asks for one:
#
#     touch ~/.civvis-firaxis-self-play-once
#
# The loop below looks for it before every attempt, the way the supervisor
# reads `~/.civvis-play-pin` at every cycle. When it is there the next game is
# a self-play game instead of an attempt: the lane's map, size, speed and
# leader, at Deity, launched by `civ6_play.py --firaxis-self-play` (which says
# what that does and does not do). Then the loop goes on to the batch's
# ordinary attempt. Nothing else starts one: no flag of this script, no policy
# key, no environment variable.
#
# ★ ONE-SHOT, AND CONSUMED BEFORE THE LAUNCH. The file is removed first and
# the game started only once it is gone, so a game that crashes, a harness
# that is killed and a loop that is restarted all find no marker. A file that
# cannot be removed starts nothing: it would otherwise start one every cycle.
# A seat that is not ready for the game (`firaxis_self_play_blocked`) leaves
# the file alone and says why; the next cycle looks again.
#
# ★ HERE, NOT IN THE SUPERVISOR. The supervisor is one long-lived shell that
# runs the loop it parsed when it started; this script is started afresh from
# the newly checked-out tree at every cycle. So the lane can honour the marker
# from the first cycle after this lands, without anybody restarting the loop
# under a live game.
#
# The file may hold the one word `observe-none`: the game then draws nobody's
# view instead of our seat's (`civ6_play.py --firaxis-self-play-observe`).
FIRAXIS_SELF_PLAY_ONCE = Path(
    os.environ.get("CIVVIS_FIRAXIS_SELF_PLAY_ONCE", "")
    or Path.home() / ".civvis-firaxis-self-play-once")
#: The level the benchmark is played at, whatever the lane's next game is.
FIRAXIS_SELF_PLAY_DIFFICULTY = "DIFFICULTY_DEITY"
FIRAXIS_SELF_PLAY_OBSERVE_NONE = "observe-none"


def popup_clearer_file() -> Path:
    """The popup clearer this seat runs: its keeper's, else this tree's own.

    The interactive host's keeper execs the clearer beside its own script
    (`civvis-popup-keeper.sh`, `${0:A:h:h}/civ6_control/popup_clear.py`), which
    is the host's management checkout and not necessarily the tree this batch
    plays from.
    """
    keeper = interactive_popup_keeper_pid()
    if keeper is not None:
        found = re.search(r"(\S*civvis-popup-keeper\.sh)",
                          run(["ps", "-p", str(keeper), "-o", "command="]))
        if found:
            return (Path(found.group(1)).resolve().parent.parent
                    / "civ6_control" / "popup_clear.py")
    return HERE / "civ6_control" / "popup_clear.py"


def firaxis_self_play_blocked() -> str | None:
    """Why a self-play game must not start on this seat yet, or `None`.

    ⚠ THE POPUP CLEARER CLICKS THE REAL GAME, AND IT CANNOT SEE THIS ONE. It
    decides "a game is being played" from the lane's runs, and a self-play
    run is not among them, so during that game's setup it would read the
    lane's last game, seconds old, as a game in play: the state in which it
    once clicked a Create Game screen. It stands down for a self-play run
    since it learned to read the game lock (`popup_clear.self_play_holds_game`),
    and the clearer a seat runs can be older than this tree: the keeper's copy
    is the management checkout, synced on its own clock. So the clearer that
    will be run is read, and a self-play game waits for one that knows.
    """
    clearer = popup_clearer_file()
    try:
        source = clearer.read_text(encoding="utf-8", errors="replace")
    except OSError as error:
        return f"the popup clearer {clearer} cannot be read ({error})"
    if "def self_play_holds_game(" not in source:
        return (f"the popup clearer {clearer} does not stand down for a "
                "self-play game yet (its tree is behind this one)")
    return None


def take_firaxis_self_play_once(path: Path | None = None) -> dict | None:
    """Consume the one-shot marker: the request it carried, or `None`.

    `None` when there is no marker. `None` as well, said out loud and with the
    marker left where it is, while the seat is not ready for such a game
    (`firaxis_self_play_blocked`): the next cycle asks again. And `None` for a
    marker that could not be removed: it asks for a game it would then ask
    for again at every cycle.
    """
    path = FIRAXIS_SELF_PLAY_ONCE if path is None else path
    if not (path.exists() or path.is_symlink()):
        return None
    blocked = firaxis_self_play_blocked()
    if blocked is not None:
        print(f"[self-play] {path} asks for a Firaxis self-play game, not yet: "
              f"{blocked}. The marker stays for the next cycle.", flush=True)
        return None
    try:
        words = path.read_text(encoding="utf-8", errors="replace").split()
    except OSError:
        words = []
    try:
        path.unlink()
    except OSError as error:
        print(f"[self-play] {path} asks for a Firaxis self-play game and cannot "
              f"be removed ({error}); not starting one, because it would start "
              "again every cycle. Remove it by hand.", flush=True)
        return None
    if path.exists() or path.is_symlink():
        print(f"[self-play] {path} is still there after being removed; not "
              "starting a Firaxis self-play game", flush=True)
        return None
    return {"observe": "none" if FIRAXIS_SELF_PLAY_OBSERVE_NONE in words else "seat"}


def firaxis_self_play_command(args, tag: str, observe: str = "seat") -> list[str]:
    """The `civ6_play` command line for one Firaxis self-play game.

    The lane's own world and time budget. Everything else a lane game is
    launched with is either a setting of our seat's, which this game has none
    of, or one of the values `civ6_play.FIRAXIS_SELF_PLAY_LANE_FLAGS` takes
    from `play_command` above.
    """
    return [sys.executable, "-u", str(HERE / "civ6_play.py"),
            "--firaxis-self-play",
            "--firaxis-self-play-observe", observe,
            "--tag", tag,
            "--difficulty", FIRAXIS_SELF_PLAY_DIFFICULTY,
            "--map", args.map,
            "--map-size", args.map_size,
            "--speed", args.speed,
            "--leader", resolve_live_leader(getattr(args, "leader", None)),
            "--timeout", str(args.timeout),
            "--timeout-ceiling", str(attempt_ceiling(args))]


def play_firaxis_self_play(args, logs: Path, request: dict) -> int | None:
    """Play the one self-play game the marker asked for; its exit status.

    Not an attempt: no decider is built or frozen for it, no ladder row is
    written, and a game that stalls is not reloaded. The record is the run's
    own folder under `FIRAXIS_SELF_PLAY_ROOT`.
    """
    tag = FIRAXIS_SELF_PLAY_PREFIX + stamp()
    command = firaxis_self_play_command(args, tag, request.get("observe", "seat"))
    log_path = logs / f"{tag}-play.log"
    record = FIRAXIS_SELF_PLAY_ROOT / tag / "summary.json"
    print(f"\n=== FIRAXIS SELF-PLAY  {tag}  every seat played by the game's own AI, "
          f"at {FIRAXIS_SELF_PLAY_DIFFICULTY} {args.map}/{args.map_size}/{args.speed}; "
          f"the marker is consumed, and the ordinary attempt follows ===\n"
          f"  log {log_path}\n  record {record}", flush=True)
    # The clearer that was just read, running: the batch's own may have been
    # started from an older copy of that file.
    ensure_popup_clear()
    status = None
    try:
        with log_path.open("w") as play_log:
            play = subprocess.Popen(command, stdout=play_log, stderr=subprocess.STDOUT)
            try:
                status = play.wait(timeout=attempt_ceiling(args) + 600)
            except subprocess.TimeoutExpired:
                # TERM, which `civ6_play` turns into its own shutdown: it stops
                # the game, removes its mod and writes what it had reached.
                print("[self-play] the game ran past its ceiling; stopping it",
                      flush=True)
                play.send_signal(signal.SIGTERM)
                try:
                    status = play.wait(timeout=180)
                except subprocess.TimeoutExpired:
                    print("[self-play] its harness is still running", flush=True)
    except OSError as error:
        print(f"[self-play] could not start the game: {error}", flush=True)
    # `civ6_play` stops the game and removes its mod on the way out. A run that
    # left its own tag installed did not get that far, and is cleaned up the
    # way an attempt is, by its tag.
    if installed_run_tag() == tag:
        teardown(tag)
    # The supervisor's pause between two games, before the attempt that
    # follows in this same batch: Civilization VI out of the process table
    # (bounded), then a moment for Steam to register the exit.
    exit_deadline = time.monotonic() + 10.0
    while env.game_pids() and time.monotonic() < exit_deadline:
        time.sleep(0.25)
    time.sleep(2.0)
    print(f"=== FIRAXIS SELF-PLAY ended (exit {status}); {record} ===", flush=True)
    return status


def attempt_decider_arm(
    args, tag: str, binary: Path,
) -> tuple[tuple[str, ...], tuple[str, ...], str | None, str | None]:
    """Exact `(with_, without, victory, strategy)` arm the player command passes."""
    command = play_command(args, tag, RUN_ROOT / tag / "orders.sqlite", binary)

    def values(flag: str) -> tuple[str, ...]:
        return tuple(command[i + 1] for i, word in enumerate(command) if word == flag)

    return (
        values("--civvis-with"),
        values("--civvis-without"),
        args.victory,
        args.strategy,
    )


def check_attempt_decider(args, tag: str, binary: Path) -> bool:
    """Probe the frozen executable with the arm this attempt will actually play.

    A generic preflight accepted an older supplied binary that rejected four
    requested treatments. The game started, every decision worker exited, and
    no orders were applied. Check after rebuilding/freezing and before launch;
    derive the arm from the player command so dealt screens are covered too.
    """
    import civ6_preflight

    with_, without, victory, strategy = attempt_decider_arm(args, tag, binary)
    report = civ6_preflight.Report()
    civ6_preflight.check_decider(
        report, str(binary), with_=list(with_),
        without=list(without), victory=victory, strategy=strategy)
    return not report.failures


def is_native_crash(why: str | None, record: dict) -> bool:
    """Whether Civ VI itself died under a running game, as opposed to ending it.

    A native Civ VI abort can follow a perfectly fresh turn. On 2026-09-28 the
    core SIGABRTed at t200 with per-turn autosaves enabled. The watcher returned
    "exited" and the supervisor started a new game. Require the harness's
    explicit crash reason and stopped flag; an ordinary exit, operator stop, or
    game-over screen must never read as a crash.
    """
    return (why == "exited" and record.get("reason") == "game exited"
            and record.get("game_stopped") is True)


def preserve_crash_evidence(run_tag: str, segment_started_at: float) -> None:
    """Keep a natively crashed segment's logs and crash report before a relaunch.

    ★★★ THE RELAUNCH OVERWROTE THE ONLY RECORD OF WHAT CRASHED. Live
    civvis-20261104T152818Z SIGSEGVed at t280 on Civ's "Game Core" thread,
    under the dispatcher that logs `GameCore RECV (%i): %s`, 50 ms after our
    t280 orders landed. `net_message_debug.log` names the message that
    dispatcher was handling, and `Automation.log` holds the mod's last lines --
    but only freezes were snapshotted, and the `-cont1` reload truncated every
    file in Logs 20 s later. The same save then played t280 cleanly, so the
    crash is not reproducible on demand: the logs from the crash itself are
    the only evidence there will be. Both copies are read-only and bounded,
    and neither can stop the recovery.
    """
    run_dir = RUN_ROOT / run_tag
    try:
        manifest = civ6_native_log_snapshot.snapshot(
            env.logs_dir(), run_dir / "native-crash-logs")
        print(f"[resume] native crash log snapshot: {manifest}", flush=True)
    except OSError as error:
        print(f"[resume] native crash log snapshot failed: {error}", flush=True)
    try:
        copied = civ6_native_log_snapshot.copy_crash_reports(
            CRASH_REPORTS, run_dir / "native-crash-report",
            since=segment_started_at, wait_s=CRASH_REPORT_WAIT_S, clock=time)
    except OSError as error:
        print(f"[resume] native crash report copy failed: {error}", flush=True)
    else:
        print(f"[resume] native crash report: {', '.join(copied) or 'none found'}",
              flush=True)


#: Game turns past the hung turn during which a continuation opens no deal
#: session with the rival whose turn hung: the rest of the game. A peace ask
#: has its own, shorter hold (`HUNG_RIVAL_PEACE_HOLD_TURNS`).
#:
#: ★★★ A RIVAL THAT HUNG ONCE HANGS AGAIN ON THE NEXT ASK. It was fifteen
#: turns ("long enough to leave the board that hung, short enough that a war
#: is not left without a peace ask"). Live 2026-12-10, after #6905 made the
#: hold fire: 8 of 25 games hung the SAME rival again, and in all 8 the hold
#: was kept (no ask to that rival inside it) and the repeat came on a turn we
#: asked that rival again after it expired — t144 hung, held to t159, asked
#: and hung at t164; T083751Z twice in a row; T110420Z twice. Each repeat is a
#: reload, and a game is killed after six. The peace ask the hold gives up was
#: never answered anyway (0 of 636 peace and alliance proposals, see
#: `CivvisTrade.quarantinedUntil`), nor were 348 of the day's 427 trade asks.
HUNG_RIVAL_QUARANTINE_TURNS = 1000

#: Game turns past the hung turn during which a continuation sends no PEACE
#: ask to the rival whose turn hung, the first time that rival hangs in a
#: game. A second hang of the same rival holds peace for the rest of the game
#: too (`hold_hung_rival`).
#:
#: ★★★ THE GAME-LONG HOLD WAS A WAR TO THE END. The rule above was priced on
#: "0 of 636 peace proposals answered", but an unanswered ask is not an
#: unsigned peace: over the 2026-12-11..13 live games 146 wars with a major
#: ended in peace and 126 of them ended within three turns of a peace ask we
#: submitted. Peace asks are how our wars end. Held for the game, 114 peace
#: asks went unsent in 11 games, and each held rival was still at war with
#: us for many turns after. `civvis-t12-20261213T042944Z` (Deity,
#: Science): our t37 peace ask to the Ottomans hung their turn, the hold ran
#: to turn 1037, and a three-city seat at a fifth of their power asked for
#: peace 13 more times, none of them sent, until it was eliminated at t134.
#: Trade, alliance and friendship asks keep the game-long hold.
HUNG_RIVAL_PEACE_HOLD_TURNS = 10

#: How much of a frozen run's `events.jsonl` is read back for the stall: the
#: stall is the last thing the agent wrote, and one late turn is well under
#: this many bytes.
_STALL_TAIL_BYTES = 4_000_000


def hung_rival_quarantine(run_dir: Path) -> tuple[int, int] | None:
    """The rival a frozen run's continuation must not ask, and the last turn
    of that hold: `(player, turn)`, or None when the freeze names no one.

    ★★ A HUNG RIVAL TURN FOLLOWS A DEAL SESSION WITH THAT RIVAL, AND THE
    RELOAD PLAYS INTO IT AGAIN. Over 105 live games (2026-11-12 18:01Z to
    11-13 18:07Z) 33 of 34 `ai_phase_stall` records named a rival the seat
    held a deal session with that same turn: a refused peace or alliance
    proposal whose counter never came (`counter_not_sent`, 29 closes, 29
    hung) or a trade ask closed unanswered (4 of 5). Eighteen of the 34 were
    the same game hanging again after its reload: `civvis-20261113T012816Z`
    six times at t69-75 on one alliance ask, `022036Z` five, `171033Z` four.
    A different autosave does not help, because the continuation asks the
    same rival the same question a few turns later.

    So the continuation is told who: the one player the stall says was
    active, when the run held a deal session with that player on the stalled
    turn. Anything else (no stall record, several active players, no session
    that turn) returns None and the reload is what it always was.

    ★★★ A SUBMITTED `deal_offer` IS THAT SESSION TOO. `deal_session` rows are
    written only by the opt-in deal-session modes, and the live ladder runs
    with them off, so on 2026-12-10 this rule saw none: 27 `ai_phase_stall`
    records across eight games, every one with a submitted `deal_offer` from
    our seat to the hung rival on the stalled turn (a Great Work sale, an
    EQUALIZE Open Borders buy), and not one quarantine. 15 of the 27 were the
    reload hanging again on the same rival and turn —
    `civvis-t11-20261210T062025Z` four times at t129 until it was killed,
    `T065830Z` four times at t197 on the same Liszt sale to player 2. The
    quarantine blocks exactly those asks (`CivvisTrade.ask`).
    """
    events = run_dir / "events.jsonl"
    try:
        with events.open("rb") as handle:
            handle.seek(0, os.SEEK_END)
            handle.seek(max(0, handle.tell() - _STALL_TAIL_BYTES))
            tail = handle.read().decode("utf-8", "replace").splitlines()
    except OSError:
        return None
    stall = None
    sessions: set[tuple[int, int]] = set()
    for line in tail:
        if ('"ai_phase_stall"' not in line and '"deal_session"' not in line
                and '"deal_offer"' not in line):
            continue
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if not isinstance(row, dict):
            continue
        if row.get("kind") == "ai_phase_stall":
            stall = row
        elif row.get("kind") == "deal_session" or (
                row.get("kind") == "deal_offer" and row.get("submitted") is True):
            turn, target = row.get("turn"), row.get("target")
            if isinstance(turn, int) and isinstance(target, int):
                sessions.add((turn, target))
    if stall is None:
        return None
    turn, active = stall.get("turn"), stall.get("active_players")
    if (not isinstance(turn, int) or isinstance(turn, bool)
            or not isinstance(active, list) or len(active) != 1
            or not isinstance(active[0], int) or isinstance(active[0], bool)
            or active[0] < 0):
        return None
    if (turn, active[0]) not in sessions:
        return None
    return active[0], turn + HUNG_RIVAL_QUARANTINE_TURNS


def hold_hung_rival(quarantine: dict[int, int], peace_hold: dict[int, int],
                    hangs: dict[int, int], player: int, last_turn: int) -> None:
    """Record one hung turn of `player` (`hung_rival_quarantine`'s answer).

    Every ask to that rival is held through `last_turn` (`quarantine`); a
    peace ask only through `HUNG_RIVAL_PEACE_HOLD_TURNS` past the hung turn
    the first time it hangs, and through `last_turn` once it has hung twice
    (`peace_hold`). Earlier holds of this game stand until their own last
    turn. `hangs` counts each rival's hung turns this game.
    """
    hangs[player] = hangs.get(player, 0) + 1
    quarantine[player] = max(quarantine.get(player, 0), last_turn)
    hung_turn = last_turn - HUNG_RIVAL_QUARANTINE_TURNS
    peace_last = (last_turn if hangs[player] > 1
                  else hung_turn + HUNG_RIVAL_PEACE_HOLD_TURNS)
    peace_hold[player] = max(peace_hold.get(player, 0), peace_last)


def resume_from_autosave(record: dict, why: str | None, resumes_so_far: int, args,
                         started_at: float, latest=None, recent=None,
                         used_saves=None, stride_index: int | None = None) -> Path | None:
    """The autosave a frozen or natively crashed attempt should reload, or None.

    ★★★★★ A FROZEN GAME WAS SCORED AS A LOSS WITH ITS SAVE ON DISK. Three
    leading games died on the 900 s watchdog on 2026-08-16 alone:
    `civvis-20260816T115139Z` at t178 (804 vs 715, leading), `T175306Z` at
    t207 (731 vs 958) and `T192522Z` at t102 (340 vs 324, leading, the lane's
    first-ever capture) — a late first-contact scene, then the same, then a
    plain map reading "PLEASE WAIT" with the game core spinning on the other
    players' turns. Each was killed from outside and written into the ledger
    with its last score, and each had `AutoSave_NNNN.Civ6Save`, one per turn,
    sitting in Firaxis's autosave folder — the exact turn it froze on. The
    engine-side hang is not ours to fix; the reload is. `civ6_play
    --load-save` already drives the Load Game screen (and since this change
    ticks the Autosaves filter the list hides them behind).

    Resumes only what is worth resuming: the attempt was killed as `frozen`
    or Civ VI itself exited without an ending, reached
    `--resume-min-turn`, did not already reach an end screen, the resume
    budget is not spent, and an autosave written since the attempt began
    exists (never one from an earlier game). The live caller also supplies the
    saves already tried by this attempt; a short rolling-autosave list must not
    make a later stride clamp back onto the same board. Everything else falls
    through to the ledger exactly as before.
    """
    if (why != "frozen" and not is_native_crash(why, record)) \
            or resumes_so_far >= args.max_resumes:
        return None
    # ⚠ A historical score-retired game must stay retired.  Current
    # verification policy never makes that automatic score call, but old rows
    # still exist and a retirement leaves the turn stale while the end screens
    # settle — which now reads as "frozen". Reloading it would restart the
    # very game that was deliberately ended.
    if record.get("retire_requested"):
        return None
    turn = record.get("last_turn")
    if not isinstance(turn, int) or turn < args.resume_min_turn:
        return None
    if record.get("end_screen_turn") is not None:
        return None
    # A direct ``latest`` injection keeps the small policy unit tests and any
    # external caller compatible.  The live path needs the ordered rotation:
    # reloading the exact same t181 save twice reproduced the same engine-side
    # PLEASE WAIT spin twice on 2026-08-24.  Each successive recovery therefore
    # walks one autosave farther back, preserving the match while giving the
    # engine a different turn boundary to simulate.
    used = {Path(save).name for save in (used_saves or ())}
    if latest is not None:
        save = latest(newer_than=started_at)
        if save is None or save.name in used:
            return None
        return save
    finder = recent if recent is not None else _recent_autosaves
    saves = finder(newer_than=started_at)
    # ⚠⚠ NEVER RELOAD THE NEWEST SAVE AFTER THE TURN THAT JUST PARKED. `saves`
    # is newest first, so `saves[0]` is the autosave written at the end of the
    # stalled board — the very state that deadlocked. Reloading it replays the
    # same turn from the same start and parks again, which is measured, twice.
    #
    # The numeric suffix is a Civ VI save counter, not the game's turn number.
    # On the live run at game t52 the newest file was AutoSave_0066, and the
    # t184 freeze successively exposed AutoSave_0175, _0176, and _0177 while
    # every loaded game still restored t184. Filtering by `_autosave_turn(save)`
    # therefore failed open and reloaded the parked board on every continuation.
    # Use the mtime order returned by `recent_autosaves`, which is the only
    # host-side fact that identifies the just-written save.
    #
    # The observed repeated parks:
    #
    #   2026-08-24: "reloading the exact same t181 save twice reproduced the
    #               same engine-side PLEASE WAIT spin twice" — the observation
    #               this rotation was built for.
    #   2026-08-30: run civvis-20260830T131438Z parked at t44 on
    #               ENDTURN_BLOCKING_GIVE_INFLUENCE_TOKEN; `-cont1` reloaded
    #               AutoSave_0044 and parked AT THE SAME TURN ON THE SAME
    #               BLOCKER; `-cont2` reloaded AutoSave_0043 and played on to
    #               turn 112 with 8 cities.
    #
    # The rotation already walks one save farther back per attempt; it simply
    # started one step too late, so the FIRST attempt was always spent on the
    # board known to fail. That is half of a two-resume budget: the same game
    # then parked again at t112 and had nothing left to recover with.
    # With one candidate there is no second board to prove is older. Preserve
    # the long-standing single-save fallback; the live rolling list has several
    # files, so the ambiguous case cannot make it spend a continuation on the
    # parked board there.
    if len(saves) > 1:
        saves = saves[1:]
    # The total count still enforces the batch's recovery budget. A new freeze
    # turn at least two turns later starts a new rollback episode: after
    # escaping t88 and reaching t112, going 25 saves back re-enters the t88
    # deadlock instead of testing t111. An adjacent freeze keeps stepping back;
    # one-back from t89 would land on the board that froze at t88.
    # Callers that do not track episodes keep the historical stride sequence.
    episode_index = resumes_so_far if stride_index is None else max(0, stride_index)
    # ⚠ ONE HANG IS RELOADED AT MOST `RESUME_EPISODE_MAX` TIMES. Live
    # civvis-20261112T112009Z hung in the same rival's turn at t90, then at
    # t89 after reloading one save back, then at t88 after three back: 40
    # minutes for one game, with three more strides (8, 15, 24 saves back)
    # still in the budget. A hang that survives three different turn
    # boundaries is in the game, not in the boundary; the next game is worth
    # more than a fourth reload. A freeze two or more turns later is a new
    # episode (`resume_stride_index`) and gets its own reloads.
    if stride_index is not None and episode_index >= RESUME_EPISODE_MAX:
        return None
    step = RESUME_STEPS[min(episode_index, len(RESUME_STEPS) - 1)]
    index = min(step, len(saves) - 1)
    if not 0 <= index < len(saves):
        return None
    # Keep the established one/four/nine-back choice whenever possible. If a
    # short rolling list made that choice clamp onto a save already tried by
    # this attempt, search farther back first, then wrap toward newer unused
    # saves. This preserves the stride sequence while guaranteeing progress.
    for candidate_index in list(range(index, len(saves))) + list(range(index - 1, -1, -1)):
        if saves[candidate_index].name not in used:
            return saves[candidate_index]
    return None


# How far back each consecutive resume of the same or adjacent freeze turn
# reaches, as an index into the autosaves (newest first, with the parked save
# already removed). A new freeze after real progress restarts at one back;
# the total six-resume budget and used-save exclusion still apply.
#
# ⚠⚠ ADJACENT BOUNDARIES REPLAY INTO THE SAME DEADLOCK. Walking back one save at
# a time samples a board that is nearly identical, and the park is deterministic
# enough to survive that. Measured over three parks on 2026-08-30:
#
#     t44   -> t43 ESCAPED, played on to t112 with 8 cities
#     t62   -> t61 parked again at t62
#     t136  -> t135 parked again at t136, then t134 parked again at t136
#
# One escape in three, and the t136 game spent BOTH attempts on boards one turn
# apart. A wider second step costs only the few turns it replays and samples a
# genuinely different trajectory — different unit positions, different decisions
# — which is the only thing that has ever broken a park.
#
# ⚠ n=3. If a later run escapes at two-back this stride is wrong; the number to
# watch is which index the escaping resume used.
#
# The third step (nine back) exists because the same deadlock can survive both
# earlier strides. A game that escapes and later freezes at another turn starts
# a new stride sequence once it has advanced at least two turns, because its
# nearby saves represent a new board.
#
# ⚠⚠ AND THE STRIDES PAST THE THIRD MUST KEEP WALKING, because the budget is six
# (#2861) and a deterministic park survives strides. Three of the seven parks on
# 2026-08-31 (t88, t147, t40) were escaped only by the NINE-BACK stride after
# one-back and four-back both replayed into the same deadlock. With only three
# entries, resumes four to six all clamped to the last index and reloaded the
# very board the third attempt had just failed on — the waste #2817 removed at
# the front of the rotation, reintroduced at its tail. So every later entry
# reaches strictly further back (16, 25 and 36 turns), and a stride past the
# oldest autosave on disk clamps to the oldest rather than giving up: a short
# list is still a different board from the one that parked.
RESUME_STEPS: tuple[int, ...] = (0, 3, 8, 15, 24, 35)

#: Reloads spent on one hang (freezes at the same turn or one turn earlier
#: each time) before the game is given up. See `resume_from_autosave`.
RESUME_EPISODE_MAX = 3


def resume_stride_index(resumes: list[dict], frozen_turn: int | None) -> int:
    """Count recent freezes at this turn or one turn earlier, newest first."""
    count = 0
    last = frozen_turn
    for resume in reversed(resumes):
        previous = resume.get("from_turn")
        if (not isinstance(last, int) or not isinstance(previous, int)
                or not 0 <= last - previous <= 1):
            break
        count += 1
        last = previous
    return count


def _autosave_turn(save: Path) -> int | None:
    """The turn an `AutoSave_NNNN.Civ6Save` holds, or None if unreadable.

    Unreadable means KEEP the save: a name this cannot parse is still a
    candidate, and dropping it would be a worse failure than reloading it.
    """
    match = re.search(r"(\d+)", save.stem)
    return int(match.group(1)) if match else None


def _recent_autosaves(newer_than: float | None = None) -> list[Path]:
    import civ6_play  # noqa: PLC0415 — the play harness owns the save folder
    return civ6_play.recent_autosaves(newer_than=newer_than)


#: The operator's standing victory lane, re-read ONCE PER GAME from a one-line
#: file. Absent (the normal case) changes nothing and the flag or the tree's
#: declared default stands.
#:
#: ⚠⚠ WHY THIS EXISTS, and why it beats the flag. The lane the supervisor passes
#: comes from `CIVVIS_VICTORY`, read once at `civvis-game-supervisor.sh` start.
#: That supervisor is a single long-running process — measured 2026-08-31 still
#: holding the environment it inherited on **Aug 28**, three days earlier — so a
#: lane exported into the keeper's login shell pins every game the ladder plays
#: from then on, and no merge to `main` can change it. On 2026-08-31 the ladder
#: launched a game on a tree whose `DEFAULT_CIVVIS_VICTORY` read `science` while
#: still passing `--victory diplomatic`, and the operator's standing goal was a
#: science victory.
#:
#: ⚠ Clearing that environment means restarting the host, and the host must be
#: Terminal-hosted: macOS grants writing inside `Civ6.app` to Terminal and not
#: to launchd (see `civvis-ladder-terminal-launcher.sh`). Restarting it from an
#: automation context risks leaving the ladder down for good. A file the climb
#: re-reads per game changes the lane without touching that process at all, the
#: same way `~/.civvis-play-pin` switches the played tree mid-loop.
#:
#: ⚠ An unreadable or unknown lane is IGNORED with a warning, never fatal. This
#: is the opposite of `~/.civvis-live-force-on`, which refuses a batch outright
#: — correct there, wrong here: a typo must not stop an unattended ladder.
VICTORY_LANE_FILE = Path(
    os.environ.get("CIVVIS_VICTORY_LANE_FILE", "")
    or Path.home() / ".civvis-victory-lane"
)


#: The host policy file the verified-head launcher reads. The climb reads one
#: key from it itself, `CIVVIS_DEAL_SESSIONS`, because the live supervisor
#: that builds this command line runs from a tree the per-game refresh does
#: not update, while this file is re-read at every game.
VERIFICATION_POLICY_FILE = Path(
    os.environ.get("CIVVIS_VERIFICATION_POLICY", "")
    or Path.home() / ".civvis-verification-policy"
)

#: The played tree's own ladder switches (`deploy/live-policy.txt`): the same
#: KEY=VALUE lines as the host policy file, for the keys this script reads
#: itself (`CIVVIS_DEAL_SESSIONS` and every `policy_switch` key), read after
#: the host's file. Until 2026-12-11 the fleet's live seat carried these in
#: each host's own policy file and nowhere else, as it once carried its gene
#: list (`deploy/live-force-on.txt`): a host set up from the repository played
#: every game with no deal session and none of the Diplomatic-victory or World
#: Congress vote switches. On Lv 8 six-player games of 2026-12-05..11 that
#: seat won 0 of 28 and was eliminated in 10 of them, against 40 of 203 and 23
#: eliminations on the hosts that carried them (31 of those 40 wins were
#: Diplomatic). The host's file still decides: `KEY=0` there (`off` for
#: `CIVVIS_DEAL_SESSIONS`) turns one off on that host.
TREE_POLICY_FILE = HERE.parent / "deploy" / "live-policy.txt"


def _policy_file_value(path: Path, key: str) -> str:
    """`key`'s value in a KEY=VALUE policy file (`#` comments; the last line
    naming it wins); "" when the file is absent or does not name it."""
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""
    value = ""
    for line in text.splitlines():
        line = line.split("#", 1)[0].strip()
        if line.startswith(key + "="):
            value = line.split("=", 1)[1].strip().strip("\"'")
    return value


def policy_value(key: str, environ=None, path: Path | None = None,
                 tree: Path | None = None) -> str:
    """`key`'s value for this game: the environment, then the host's policy
    file, then the played tree's (`TREE_POLICY_FILE`); "" when none names it.

    All three are re-read at every game. A caller that names its own policy
    file (`path`) is answered from the environment and that file alone unless
    it names a tree file too, so a reading of one file is not coloured by
    whatever the checkout's `deploy/` holds.
    """
    environ = os.environ if environ is None else environ
    if path is None and tree is None:
        tree = TREE_POLICY_FILE
    path = VERIFICATION_POLICY_FILE if path is None else path
    value = (environ.get(key) or "").strip()
    if not value:
        value = _policy_file_value(path, key)
    if not value and tree is not None:
        value = _policy_file_value(tree, key)
    return value


#: `civ6_play.py`'s deal-session flags by mode. `off` forwards nothing, so
#: the default command line is unchanged.
DEAL_SESSION_FLAGS = {
    "all": ["--deal-sessions"],
    "peace": ["--peace-deal-sessions"],
    "trade": ["--trade-deal-sessions"],
    "off": [],
}


def deal_sessions_mode(requested: str | None, environ=None, path: Path | None = None,
                       warn=None, tree: Path | None = None) -> str:
    """How a game sends its deals: `all`, `peace` or `off`.

    An explicit `--deal-sessions` / `--peace-deal-sessions` /
    `--no-deal-sessions` wins; then `CIVVIS_DEAL_SESSIONS` in the environment;
    then the same key in the verification policy file; then in the played
    tree's `deploy/live-policy.txt` (`policy_value`); else `off`. Direct
    `SendWorkingDeal` offers are never evaluated by the rival (78 of 78 offers
    in live King games 2026-10-03 failed `no_deal_response`), and only an
    interactive `MAKE_DEAL` session gets an answer (`CivvisTrade.ask`). The
    session mode is opt-in because an unanswered session can stall the game
    until the bounded close ladder clears it.
    """
    if requested is not None:
        return requested
    warn = warn or (lambda message: print(message, file=sys.stderr))
    value = policy_value("CIVVIS_DEAL_SESSIONS", environ, path, tree)
    if not value:
        return "off"
    if value not in DEAL_SESSION_FLAGS:
        warn(f"CIVVIS_DEAL_SESSIONS={value!r} is not one of "
             f"{'|'.join(DEAL_SESSION_FLAGS)}; sending deals directly")
        return "off"
    return value


#: Policy-file and environment values that turn an opt-in deal switch on.
DEAL_ASK_ON_TICK_ON = ("1", "true", "yes", "on")


def policy_switch(key: str, requested: bool | None, environ=None,
                  path: Path | None = None, tree: Path | None = None) -> bool:
    """An opt-in boolean switch: an explicit flag wins; then `key` in the
    environment; then the same key in the verification policy file, re-read
    at every game like `CIVVIS_DEAL_SESSIONS`; then in the played tree's
    `deploy/live-policy.txt` (`policy_value`); else off."""
    if requested is not None:
        return bool(requested)
    return policy_value(key, environ, path, tree).lower() in DEAL_ASK_ON_TICK_ON


def deal_ask_on_tick_mode(requested: bool | None, environ=None,
                          path: Path | None = None) -> bool:
    """Whether a game's peace and alliance questions go out on the next tick
    (`civ6_play.py --deal-ask-on-tick`, `CivvisTrade.askDeferred`).

    `--deal-ask-on-tick` / `--no-deal-ask-on-tick`, else
    `CIVVIS_DEAL_ASK_ON_TICK` (see `policy_switch`). Opt-in: whether asking
    from the tick saves the rival's counter (the hang behind every
    `counter_not_sent`) is what turning it on measures.
    """
    return policy_switch("CIVVIS_DEAL_ASK_ON_TICK", requested, environ, path)


def deal_counter_refuse_mode(requested: bool | None, environ=None,
                             path: Path | None = None) -> bool:
    """Whether a refused peace or alliance ask left on the deal screen is
    declined with REJECTED when its counter hold runs out
    (`civ6_play.py --deal-counter-refuse`, `CivvisTrade.onHoldExpired`).

    `--deal-counter-refuse` / `--no-deal-counter-refuse`, else
    `CIVVIS_DEAL_COUNTER_REFUSE` (see `policy_switch`). Opt-in: all nine hung
    rival turns after a `counter_not_sent` close on 2026-11-15..16 followed a
    bare close of that screen; whether declining instead releases the
    rival's pending counter is what turning it on measures (ledger: `closed`
    `why=rejected_working_deal`).
    """
    return policy_switch("CIVVIS_DEAL_COUNTER_REFUSE", requested, environ, path)


def luxury_quote_proposals_mode(requested: bool | None, environ=None,
                                path: Path | None = None) -> bool:
    """Whether a luxury ask the rival refuses with its own price inside our
    ceiling waits for the quote behind the refusal and takes it
    (`civ6_play.py --luxury-quote-proposals`, `CivvisTrade.luxuryQuote`).

    `--luxury-quote-proposals` / `--no-luxury-quote-proposals`, else
    `CIVVIS_LUXURY_QUOTE_PROPOSALS` (see `policy_switch`). Opt-in: 58 Lv 8
    games on 2026-11-19 walked away from 140 such answers (ledger:
    `deal_quote_wait` then `deal_closed` with a `RESOURCES:` want;
    `loaded.luxury_quote_proposals`).
    """
    return policy_switch("CIVVIS_LUXURY_QUOTE_PROPOSALS", requested, environ, path)


def unanswered_proposal_withdraw_mode(requested: bool | None, environ=None,
                                      path: Path | None = None) -> bool:
    """Whether an ask we sent whose session closed unanswered is withdrawn
    before the turn ends (`civ6_play.py --unanswered-proposal-withdraw`,
    `CivvisTrade.withdraw`).

    `--unanswered-proposal-withdraw` / `--no-unanswered-proposal-withdraw`,
    else `CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW` (see `policy_switch`). Opt-in:
    all three `session_closed` asks of 2026-11-20 04:00-08:20Z hung that
    rival's turn; whether the withdrawal releases it is what turning it on
    measures (ledger: `unanswered_withdraw` with `before`/`after`, then no
    `ai_phase_stall`; `loaded.unanswered_proposal_withdraw`).
    """
    return policy_switch("CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW", requested, environ, path)


def dv_join_winner_mode(requested: bool | None, environ=None,
                        path: Path | None = None) -> bool:
    """Whether the Diplomatic Victory ballot votes A on the rival predicted to
    take the +2 when our bank cannot outvote it (`civ6_play.py
    --dv-join-winner`, `CivvisDvJoinWinner`).

    `--dv-join-winner` / `--no-dv-join-winner`, else `CIVVIS_DV_JOIN_WINNER`
    (see `policy_switch`). Opt-in: on 92 live Deity games of 2026-11-19/20 a
    rival took option A on its own votes in about half the sessions while we
    cast a token B or lost a claim, and 26 losses ended at 17-19 points; the
    prediction (each rival's Favor spent this session) is recorded either way
    (`wc_ballot_context.dv_prediction`), and the arm's ballots read `join` or
    `outbid` as their `diplomatic_resolution_mode`; `loaded.dv_join_winner`.
    """
    return policy_switch("CIVVIS_DV_JOIN_WINNER", requested, environ, path)


def wc_join_plurality_mode(requested: bool | None, environ=None,
                           path: Path | None = None) -> bool:
    """Whether a seat racing the Congress votes the Migration Treaty, World
    Ideology and Mercenary Companies with the block predicted to carry them
    (`civ6_play.py --wc-join-plurality`, `CivvisWcJoinPlurality`).

    `--wc-join-plurality` / `--no-wc-join-plurality`, else
    `CIVVIS_WC_JOIN_PLURALITY` (see `policy_switch`). Opt-in: on 746 regular
    resolutions of 55 live Deity games of 2026-11-19/20 our vote matched the
    winner on 512, and the rivals' own blocks carried 222 of the 234 misses;
    the reading is recorded either way (`wc_ballot_context.wc_prediction`,
    `would` when unarmed, `choice` when armed); `loaded.wc_join_plurality`.
    """
    return policy_switch("CIVVIS_WC_JOIN_PLURALITY", requested, environ, path)


def wc_join_cast_mode(requested: bool | None, environ=None,
                      path: Path | None = None) -> bool:
    """Whether every regular World Congress resolution votes with the rivals'
    cast votes (`civ6_play.py --wc-join-cast`, `CivvisWcJoinCast`).

    `--wc-join-cast` / `--no-wc-join-cast`, else `CIVVIS_WC_JOIN_CAST` (see
    `policy_switch`). Opt-in: the review already shows the rivals' votes at our
    ballot (equal to the settled ones on 69 of 69 Diplomatic Victory sessions
    of 2026-12-04/05), yet on live six-player Deity games with the Diplomatic
    victory on our vote matched Luxury 1 of 23, Trade Treaty 5 of 13 and
    Patronage 5 of 13, about 4 points a game, the median a loss ended short of
    twenty. The arm moves our vote onto the outcome it would not change; the
    reading is recorded either way (`wc_ballot_context.wc_cast_join`, `would`
    when unarmed, `choice` when armed); `loaded.wc_join_cast`.
    """
    return policy_switch("CIVVIS_WC_JOIN_CAST", requested, environ, path)


def dv_join_cast_mode(requested: bool | None, environ=None,
                      path: Path | None = None) -> bool:
    """Whether the Diplomatic Victory resolution votes with the rivals' cast
    votes too (`civ6_play.py --dv-join-cast`, `CivvisWcJoinCast` with `dv`).

    `--dv-join-cast` / `--no-dv-join-cast`, else `CIVVIS_DV_JOIN_CAST` (see
    `policy_switch`). Opt-in: on live Deity games of 2026-12-02..05, 12 of 49
    Diplomatic Victory votes missed the result (free B votes on a rival while
    A carried another, brace votes, lost claims of 8-12 bought votes); the arm
    moves the vote onto the result it would not change, for the point and the
    claim's Favor back (replay: matched 37 -> 41, 21 bought votes back). Recorded as `wc_ballot_context.wc_cast_join` with
    `dv`, the mode "cast_join"; `loaded.dv_join_cast`.
    """
    return policy_switch("CIVVIS_DV_JOIN_CAST", requested, environ, path)


def dv_claim_cast_mode(requested: bool | None, environ=None,
                       path: Path | None = None) -> bool:
    """Whether the Diplomatic Victory resolution claims A on us when the
    rivals' cast votes price the claim (`civ6_play.py --dv-claim-cast`,
    `CivvisWcJoinCast` with `dv`, choice `claim`).

    `--dv-claim-cast` / `--no-dv-claim-cast`, else `CIVVIS_DV_CLAIM_CAST` (see
    `policy_switch`). Opt-in: on live Deity games of 2026-12-02..05, three of
    24 sessions without a claim had it in the bank by the cast votes (two
    "brace" votes, one "redirect"; +9 points), and the won claims bought 316
    Favor more than the cast votes needed. Recorded as
    `wc_ballot_context.wc_cast_join` (`claim`, `claim_votes`, `claim_price`),
    the mode "cast_claim"; `loaded.dv_claim_cast`.
    """
    return policy_switch("CIVVIS_DV_CLAIM_CAST", requested, environ, path)


def wc_military_edge_mode(requested: bool | None, environ=None,
                          path: Path | None = None) -> bool:
    """Whether, in a two-major game, Military Advisory votes B on the rival's
    own class or A on ours (`civ6_play.py --wc-military-edge`,
    `CivvisWcJoinCast`, choice `edge`).

    `--wc-military-edge` / `--no-wc-military-edge`, else
    `CIVVIS_WC_MILITARY_EDGE` (see `policy_switch`). Opt-in: in the T11 Deity
    duels (won by war; 1 of 20) the rival's one vote is A on its own main
    class and the ballot's free vote went to A on Recon. Recorded as
    `wc_ballot_context.wc_cast_join` (`edge`, `edge_threat`, `edge_top`,
    `edge_votes`, `edge_price`); `loaded.wc_military_edge`.
    """
    return policy_switch("CIVVIS_WC_MILITARY_EDGE", requested, environ, path)


def wc_carry_tie_mode(requested: bool | None, environ=None,
                      path: Path | None = None) -> bool:
    """Whether a regular resolution our own target ties buys the one vote that
    carries it (`civ6_play.py --wc-carry-tie`, `CivvisWcJoinCast`).

    `--wc-carry-tie` / `--no-wc-carry-tie`, else `CIVVIS_WC_CARRY_TIE` (see
    `policy_switch`). Opt-in: on live Deity games of 2026-12-02..05 our target
    tied for the most votes 123 times and the host picked it 61; the second
    vote (4-10 Favor) wins it outright, for the point a matching vote earns.
    Recorded as `wc_ballot_context.wc_cast_join` (`carry`, `carry_price`);
    `loaded.wc_carry_tie`.
    """
    return policy_switch("CIVVIS_WC_CARRY_TIE", requested, environ, path)


def wc_carry_offered_mode(requested: bool | None, environ=None,
                          path: Path | None = None) -> bool:
    """Whether a regular resolution our vote would miss buys the fewest votes
    that carry a target the ballot offers (`civ6_play.py --wc-carry-offered`,
    `CivvisWcJoinCast`, choice `offer`).

    `--wc-carry-offered` / `--no-wc-carry-offered`, else
    `CIVVIS_WC_CARRY_OFFERED` (see `policy_switch`). Opt-in: it takes what the
    join and the tie rules leave, a target the rivals carry that we have not
    met, a tie we are one of, and an option tie. Recorded as
    `wc_ballot_context.wc_cast_join` (`offer`, `offer_option`,
    `offer_target`, `offer_votes`, `offer_price`); `loaded.wc_carry_offered`.
    """
    return policy_switch("CIVVIS_WC_CARRY_OFFERED", requested, environ, path)


def wc_join_competitions_mode(requested: bool | None, environ=None,
                              path: Path | None = None) -> bool:
    """Whether a Science, Culture or Religious seat votes itself into every
    scored competition while the Diplomatic victory is on, and any other seat
    into the Aid Requests (`civ6_play.py --wc-join-competitions`,
    `CivvisCongressJoin.choose`).

    `--wc-join-competitions` / `--no-wc-join-competitions`, else
    `CIVVIS_WC_JOIN_COMPETITIONS` (see `policy_switch`). Opt-in: without it
    only a Diplomatic seat or a Congress racer joins them all, and the armed
    `racer-seat-claims-the-competition` has no competition to act on.
    Recorded as `wc_join_vote` (`votes`, `skipped`);
    `loaded.wc_join_competitions`.
    """
    return policy_switch("CIVVIS_WC_JOIN_COMPETITIONS", requested, environ, path)


def operator_victory_lane(requested: str, path: Path | None = None,
                          warn=None) -> str:
    """The lane to play: the operator's file when it names one, else `requested`."""
    path = VICTORY_LANE_FILE if path is None else path
    warn = warn or (lambda message: print(message, file=sys.stderr))
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except (FileNotFoundError, NotADirectoryError):
        return requested
    except OSError as exc:
        warn(f"victory lane file {path} is unreadable ({exc}); "
             f"keeping {requested}")
        return requested
    lane = text.strip()
    if not lane:
        return requested
    if lane not in VICTORY_LANES:
        warn(f"victory lane file {path} names {lane!r}, which is not one of "
             f"{'|'.join(VICTORY_LANES)}; keeping {requested}")
        return requested
    if lane != requested:
        warn(f"victory lane file {path} pins {lane!r}; overriding {requested!r}")
    return lane


#: The victory each lane wins, for the lanes that name one.
LANE_VICTORIES = {
    "science": "VICTORY_TECHNOLOGY", "culture": "VICTORY_CULTURE",
    "religious": "VICTORY_RELIGIOUS", "diplomatic": "VICTORY_DIPLOMATIC",
    "domination": "VICTORY_CONQUEST", "score": "VICTORY_SCORE",
}


def open_victory_lane(lane: str, victories_off, warn=None) -> str:
    """`lane` while its victory is on in this game, else Science, and `civvis`
    (no assigned lane) where Science is off too.

    The lane and the switches come from two policy keys, and nothing compared
    them: 10 of the 36 six-player Deity games against RHAI on the ledger from
    2026-12-20 to 12-24 were assigned a Religious (8) or Diplomatic (2) victory
    that was off, and won none. The planner drops a target that cannot be won
    (`AdvancedAi::active_victory_target`) and opens on Science, but the seat
    still plays the closed lane's own list (`deploy/lane-force-on/<lane>.txt`)
    and never Science's.
    """
    if LANE_VICTORIES.get(lane) not in set(victories_off or ()):
        return lane
    instead = "civvis" if LANE_VICTORIES["science"] in victories_off else "science"
    warn = warn or (lambda message: print(message, file=sys.stderr, flush=True))
    warn(f"the {lane} victory is off in this game; playing {instead} instead")
    return instead


# Civilization VI's score clock is also this harness's usual finish horizon.
# By default a game plays to its speed's own limit (`game_turn_limit`), so the
# horizon moves with the speed. A live Science/Domination operator may
# deliberately want longer: the evaluation budget for Domination is 650 turns,
# and stopping an Online game at 250 can award a score win before either
# requested lane has had a chance to finish.
#
# ⚠ THE CAP IS AN ABSOLUTE TURN, NOT A MULTIPLE OF THE SPEED. 650 was written
# on 2026-09-03 for Online (2.6x its 250) and stayed in place when the lane
# moved to Standard on 2026-11-03, where it replaced Standard's own 500. That
# is how the page came to print TURN n/650. The override still applies to
# every speed, so `operator_turn_cap` names the speed's own limit whenever it
# overrides one.
#
# Like VICTORY_LANE_FILE, this is read by the per-batch climber rather than an
# environment inherited by a multi-day supervisor. An absent, blank, malformed
# or non-positive value leaves the requested cap intact and warns instead of
# turning a typo into an overnight no-game failure.
TURN_CAP_FILE = Path(
    os.environ.get("CIVVIS_TURN_CAP_FILE", "")
    or Path.home() / ".civvis-turn-cap"
)


def game_turn_limit(requested: int | None, speed: str, warn=None) -> int:
    """``--max-turns`` when it names a positive turn, else the speed's own limit.

    An unknown speed falls back to the default speed's limit, with a warning;
    `civ6_play` refuses an unknown speed at setup anyway.
    """
    if requested is not None and requested > 0:
        return requested
    limit = game_speed.turn_limit(speed)
    if limit is not None:
        return limit
    warn = warn or (lambda message: print(message, file=sys.stderr))
    fallback = game_speed.TURN_LIMITS[game_speed.DEFAULT_SPEED]
    warn(f"--speed {speed!r} is not a Civilization VI game speed; "
         f"playing to {fallback} turns ({game_speed.DEFAULT_SPEED})")
    return fallback


def operator_turn_cap(requested: int, path: Path | None = None,
                      warn=None, speed: str | None = None) -> int:
    """The operator's positive turn-cap override, else ``requested``."""
    path = TURN_CAP_FILE if path is None else path
    warn = warn or (lambda message: print(message, file=sys.stderr))
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except (FileNotFoundError, NotADirectoryError):
        return requested
    except OSError as exc:
        warn(f"turn-cap file {path} is unreadable ({exc}); keeping {requested}")
        return requested
    raw = text.strip()
    if not raw:
        return requested
    try:
        cap = int(raw)
    except ValueError:
        warn(f"turn-cap file {path} names {raw!r}, which is not a positive integer; "
             f"keeping {requested}")
        return requested
    if cap <= 0:
        warn(f"turn-cap file {path} names {cap}, which is not positive; "
             f"keeping {requested}")
        return requested
    if cap != requested:
        stock = game_speed.turn_limit(speed)
        whose = (f" ({game_speed.speed_type(speed)}'s own limit)"
                 if stock is not None and stock == requested else "")
        warn(f"turn-cap file {path} pins {cap}; overriding {requested}{whose}")
    return cap


#: The seat each game is played from, re-read per game from the verification
#: policy file (like `CIVVIS_DEAL_SESSIONS`), so the Terminal-owned supervisor,
#: which reads `CIVVIS_LEADER`/`CIVVIS_MAP`/`CIVVIS_MAP_SIZE` once at its own
#: start, never has to be restarted to change them. Operator 2026-10-31:
#: "starting with the next game, lets go with a random leader. always 6p
#: continents map. play on lv 7 70% of the time and lv 8 30% of the time."
#:
#: * `CIVVIS_SEAT_LEADER`: a `LEADER_*` id, or `random` for Civ VI's own Random
#:   Leader row (see `civ6_play.RANDOM_LEADER`).
#: * `CIVVIS_SEAT_DIFFICULTY_MIX`: `DIFFICULTY_X:weight,...`, rolled once per
#:   batch (the verification supervisor starts a new batch for each game).
#:   A single difficulty with no weight pins it. `CIVVIS_SEAT_DIFFICULTY_SCHEDULE=blocks`
#:   instead shuffles each exact whole-number quota block and retries its slot
#:   until the native seat and a completed result verify it. The default is unchanged.
#: * `CIVVIS_SEAT_BLOCK_LEADERS`: comma-separated leader IDs that rotate at
#:   each scheduled difficulty. `CIVVIS_SEAT_DEITY_LEADERS` can override the
#:   roster for Deity. The reserved leader retries with its slot.
#: * `CIVVIS_SEAT_MAP` / `CIVVIS_SEAT_MAP_SIZE`: the map script and size (the
#:   size IS the player count: Small is six).
#: * `CIVVIS_SEAT_VICTORY_MIX`: `lane:weight,...` over `VICTORY_LANES`, rolled
#:   once per game (operator 2026-10-31: "lets try to get non-diplomatic victory
#:   wins on lv 7. all the other types please."). A non-empty
#:   `~/.civvis-victory-lane` still pins the lane over it (VICTORY_LANE_FILE).
#:
#: Absent keys leave the command line alone. A malformed value is ignored with
#: a warning, never fatal, as with VICTORY_LANE_FILE: a typo must not stop an
#: unattended ladder.
SEAT_KEYS = ("CIVVIS_SEAT_LEADER", "CIVVIS_SEAT_DIFFICULTY_MIX",
             "CIVVIS_SEAT_DIFFICULTY_SCHEDULE", "CIVVIS_SEAT_BLOCK_LEADERS",
             "CIVVIS_SEAT_DEITY_LEADERS",
             "CIVVIS_SEAT_MAP", "CIVVIS_SEAT_MAP_SIZE", "CIVVIS_SEAT_VICTORY_MIX",
             "CIVVIS_SEAT_PLAYERS", "CIVVIS_SEAT_RIVAL_MODS")
MAP_SIZES = ("MAPSIZE_DUEL", "MAPSIZE_TINY", "MAPSIZE_SMALL", "MAPSIZE_STANDARD",
             "MAPSIZE_LARGE", "MAPSIZE_HUGE")


def _weighted_mix(raw: str, names) -> "list[tuple[str, float]] | None":
    """[(name, weight), ...] from `NAME:70,OTHER:30` over `names`, else None."""
    mix = []
    for part in raw.split(","):
        name, _, weight = part.strip().partition(":")
        name = name.strip()
        try:
            value = float(weight) if weight.strip() else 1.0
        except ValueError:
            return None
        if name not in names or not math.isfinite(value) or value < 0:
            return None
        mix.append((name, value))
    return mix if mix and sum(w for _, w in mix) > 0 else None


def _difficulty_mix(raw: str) -> "list[tuple[str, float]] | None":
    """[(difficulty, weight), ...] from `DIFFICULTY_X:70,DIFFICULTY_Y:30`, else None."""
    return _weighted_mix(raw, DIFFICULTIES)


def operator_seat(args, path: Path | None = None, warn=None, rng=None) -> dict:
    """Apply the policy file's per-game seat keys to `args`; returns what was set."""
    path = VERIFICATION_POLICY_FILE if path is None else path
    warn = warn or (lambda message: print(message, file=sys.stderr))
    rng = rng or random.Random()
    try:
        text = path.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return {}
    values = {}
    for line in text.splitlines():
        key, sep, value = line.split("#", 1)[0].strip().partition("=")
        if sep and key.strip() in SEAT_KEYS:
            values[key.strip()] = value.strip().strip("\"'")
    applied = {}
    leader = values.get("CIVVIS_SEAT_LEADER")
    if leader:
        if leader.lower() == RANDOM_LEADER or re.fullmatch(r"LEADER_[A-Z0-9_]+", leader):
            applied["leader"] = args.leader = (RANDOM_LEADER if leader.lower() == RANDOM_LEADER
                                               else leader)
        else:
            warn(f"CIVVIS_SEAT_LEADER={leader!r} is neither LEADER_* nor "
                 f"{RANDOM_LEADER!r}; keeping {args.leader}")
    raw_mix = values.get("CIVVIS_SEAT_DIFFICULTY_MIX")
    schedule = values.get("CIVVIS_SEAT_DIFFICULTY_SCHEDULE", "")
    if schedule and schedule != "blocks":
        warn(f"CIVVIS_SEAT_DIFFICULTY_SCHEDULE={schedule!r} is not 'blocks'; "
             "using the usual random draw")
    if schedule == "blocks" and not getattr(args, "load_save", None):
        mix = _difficulty_mix(raw_mix) if raw_mix else None
        if mix is None:
            raise ValueError("shuffled difficulty blocks need a valid CIVVIS_SEAT_DIFFICULTY_MIX")
        args.difficulty_block_weights = block_weights(mix)
        applied["difficulty_schedule"] = "blocks"
        for key, field in (("CIVVIS_SEAT_BLOCK_LEADERS", "block_leaders"),
                           ("CIVVIS_SEAT_DEITY_LEADERS", "deity_leaders")):
            if not (raw_leaders := values.get(key)):
                continue
            leaders = tuple(part.strip() for part in raw_leaders.split(","))
            if len(set(leaders)) != len(leaders) or any(
                leader not in LEADER_PICKER_LABELS for leader in leaders
            ):
                warn(f"{key} must list distinct playable leader IDs; ignoring that roster")
                continue
            applied[field] = leaders
            setattr(args, field, leaders)
    elif raw_mix:
        mix = _difficulty_mix(raw_mix)
        if mix is None:
            warn(f"CIVVIS_SEAT_DIFFICULTY_MIX={raw_mix!r} is not DIFFICULTY_X:weight,...; "
                 f"keeping {args.difficulty}")
        else:
            names, weights = zip(*mix)
            applied["difficulty"] = args.difficulty = rng.choices(names, weights=weights)[0]
    raw_lanes = values.get("CIVVIS_SEAT_VICTORY_MIX")
    if raw_lanes:
        lanes = _weighted_mix(raw_lanes, VICTORY_LANES)
        if lanes is None:
            warn(f"CIVVIS_SEAT_VICTORY_MIX={raw_lanes!r} is not lane:weight,... over "
                 f"{'|'.join(VICTORY_LANES)}; keeping {args.victory}")
        else:
            names, weights = zip(*lanes)
            applied["victory"] = args.victory = rng.choices(names, weights=weights)[0]
    game_map = values.get("CIVVIS_SEAT_MAP")
    if game_map:
        if game_map in MAP_SCRIPTS:
            applied["map"] = args.map = game_map
        else:
            warn(f"CIVVIS_SEAT_MAP={game_map!r} is not a known map script; keeping {args.map}")
    size = values.get("CIVVIS_SEAT_MAP_SIZE")
    if size:
        if size in MAP_SIZES:
            applied["map_size"] = args.map_size = size
        else:
            warn(f"CIVVIS_SEAT_MAP_SIZE={size!r} is not one of {'|'.join(MAP_SIZES)}; "
                 f"keeping {args.map_size}")
    # Operator 2026-12-03: "start playing 3 civ battles on duel maps".
    # `CIVVIS_SEAT_PLAYERS`: the majors in the game, us included; absent = the
    # map size's own count (Duel 2). civ6_play checks it against the size's
    # MaxPlayers and the seat reads it back.
    players = values.get("CIVVIS_SEAT_PLAYERS")
    if players:
        if players.isdigit() and 2 <= int(players) <= 20:
            applied["players"] = args.players = int(players)
        else:
            warn(f"CIVVIS_SEAT_PLAYERS={players!r} is not a player count from 2 to 20; "
                 "keeping the map size's own")
    # Operator 2026-12-06: "we should test our top strategies against the
    # existing mods too. real strategy or whatever else is best."
    # `CIVVIS_SEAT_RIVAL_MODS`: AI mods the rivals play with this game
    # (`civ6_control/rival_mods.py` names them; `real-strategy`). Present and
    # empty = Firaxis' own AI. An unknown name keeps the command line's own
    # opponent, with a warning, never a game against the wrong AI filed as
    # the right one: civ6_play reads the active mods back from the game.
    if "CIVVIS_SEAT_RIVAL_MODS" in values:
        try:
            applied["rival_mods"] = args.rival_mods = rival_mods.parse_opponents(
                values["CIVVIS_SEAT_RIVAL_MODS"])
        except ValueError as exc:
            warn(f"CIVVIS_SEAT_RIVAL_MODS: {exc}; keeping "
                 f"{','.join(getattr(args, 'rival_mods', None) or []) or 'the stock AI'}")
    if applied:
        warn(f"seat policy {path}: {applied}")
    return applied


def difficulty_blocks_for(args, runs: Path, prefix: str, victories_off: list[str]):
    """Bind the cursor to the native seat profile the climb actually asks for."""
    weights = getattr(args, "difficulty_block_weights", None)
    if not weights or args.load_save:
        return None
    seat = {"map": args.map, "size": args.map_size, "speed": args.speed,
            "max_turns": args.max_turns, "ruleset": "RULESET_EXPANSION_2"}
    players = getattr(args, "players", None) or (2 if args.map_size == "MAPSIZE_DUEL" else None)
    if players:
        seat["players"] = players
    # A different opponent is a different schedule; absent = the stock AI, so
    # every existing cursor is unchanged.
    if getattr(args, "rival_mods", None):
        seat["rival_mods"] = sorted(args.rival_mods)
    if args.leader and args.leader != RANDOM_LEADER:
        seat["leader"] = args.leader
    if victories_off:
        seat["victories"] = {name.removeprefix("VICTORY_").lower(): name not in victories_off
                             for name in VICTORY_TYPES}
    return DifficultyBlocks(runs, prefix, weights, seat,
                            deity_leaders=getattr(args, "deity_leaders", ()),
                            block_leaders=getattr(args, "block_leaders", ()))


def main() -> int:
    with ExitStack() as resources:
        return _main(resources)


def _main(resources: ExitStack) -> int:
    ap = argparse.ArgumentParser()
    ap.add_argument("--attempts", type=int, default=10)
    ap.add_argument("--load-save", default=None, metavar="PATH",
                    help="one saved-game diagnostic through the normal owned "
                         "runner; requires --attempts 1 and --diagnostic-label")
    ap.add_argument("--diagnostic-label", default=None, metavar="LABEL",
                    help="describe the saved-board experiment; diagnostic "
                         "outcomes are retained outside the fresh-game ladder")
    ap.add_argument("--without", action="append", default=[], metavar="TREATMENT",
                    help="withhold one live treatment for every attempt in "
                         "this batch — the control half of a live A/B. Pair "
                         "with --attempts N on a pinned revision, then run the "
                         "same N without this flag for the treatment half")
    ap.add_argument("--with", dest="with_", action="append", default=[],
                    metavar="TREATMENT",
                    help="restore one ledger-held live treatment for every attempt "
                         "in this labeled verification arm; repeatable and validated "
                         "by civvis_orders")
    ap.add_argument("--screen-gene", default=None, metavar="TAG",
                    help="deal every attempt of this batch an on/off arm of each "
                         "of these genes (commas between them) from its run tag and "
                         "record them in the summary; the arm that equals a gene's "
                         "live default is unarmed, the other is its --civvis-with/"
                         "--civvis-without; a tag that cannot be dealt loses its "
                         "place in the screen, not the batch (docs/LIVE_SCREEN.md)")
    ap.add_argument("--capture-decider-inputs", action="store_true", default=False,
                    help="archive the native decider's exact input reads for replay")
    ap.add_argument("--refresh-seconds", type=float, default=None,
                    help="forwarded to civ6_play as --civvis-refresh-seconds; "
                         "defaults to 0 for a pinned batch of more than one "
                         "attempt and to the brain's live-upgrade cadence "
                         "otherwise (see batch_refresh_seconds)")
    ap.add_argument("--no-counter-resolutions", action="store_true", default=False,
                    help="withhold counter-resolution targeting for this batch "
                         "— the control half of its live A/B")
    ap.add_argument("--no-peace-deterrence", action="store_true", default=False,
                    help="withhold the fallback ladder's peacetime deterrence "
                         "for this batch — the control arm of the Lua army "
                         "target's met-major lift")
    ap.add_argument("--campus-specialist", action="store_true", default=False,
                    help="move one citizen into a Campus specialist slot where a Library "
                         "already stands; read the outcome from civvis_campus_specialist")
    ap.add_argument("--probe-citizens", action="store_true", default=False,
                    help="ask once per batch whether this UI context may assign a "
                         "citizen to a district; read-only, issues no command")
    # ⚠ OFF BY DEFAULT AND IT MUST STAY OFF until the SIGSEGVs are cleared. This
    # adds the missing LINK, not the decision to use it: `civ6_play.py` has taken
    # `--envoys` all along, this loop builds a fixed argument list, and so the
    # flag could not reach a live game from here at all. That is the same
    # four-link failure the `--probe-citizens` comment below records for #1098.
    ap.add_argument("--envoys", action="store_true", default=False,
                    help="enable the envoy lane (cfg.EnvoyEnabled) for ONE isolated "
                         "run; OFF by default because chooseEnvoy has an unresolved "
                         "SIGSEGV history — do not use in a deployment batch")
    # `civ6_play.py` keeps each mutation independently switchable.  The harness
    # must preserve that boundary: `--envoys` alone remains the historical
    # all-on experiment, while a `--no-envoy-*` flag makes a one-variable run
    # possible without editing the installed mod.
    ap.add_argument("--envoy-place", action=argparse.BooleanOptionalAction, default=True,
                    help="allow influence-token placement when --envoys is enabled; "
                         "use --no-envoy-place to isolate another envoy mutation")
    ap.add_argument("--envoy-levy", action=argparse.BooleanOptionalAction, default=True,
                    help="allow city-state levies when --envoys is enabled; use "
                         "--no-envoy-levy for an isolated run")
    ap.add_argument("--envoy-consider", action=argparse.BooleanOptionalAction,
                    default=True,
                    help="allow prompt-clearing when --envoys is enabled; use "
                         "--no-envoy-consider for an isolated run")
    ap.add_argument("--difficulty", default="DIFFICULTY_SETTLER")
    # The map script the Create Game panel is driven to. It was never forwarded
    # from here, so every ladder game played the `civ6_play` default whatever a
    # host's policy asked for; on Continents a seat can start alone, which a
    # domination lane cannot recover from. `civ6_play` verifies the choice twice
    # -- on the panel, and against `MapConfiguration.GetScript()` in the `seat`
    # event -- so forwarding it is safe to do and visible when it misses.
    ap.add_argument("--map", default="Continents.lua", choices=MAP_SCRIPTS)
    # Six players, because the size IS the player count — see `civ6_play.py`.
    # MAPSIZE_TINY is four, MAPSIZE_DUEL two.
    ap.add_argument("--map-size", default="MAPSIZE_SMALL")
    ap.add_argument("--players", type=int, default=None,
                    help="major civilizations, us included (default: the map size's own); "
                         "the policy's CIVVIS_SEAT_PLAYERS sets it per game")
    ap.add_argument("--rival-mods", type=rival_mods.parse_opponents, default=[],
                    help="comma-separated AI mods the rivals play with (default none: "
                         "Firaxis' own AI); the policy's CIVVIS_SEAT_RIVAL_MODS sets it per game")
    ap.add_argument("--speed", default=game_speed.DEFAULT_SPEED)
    # Absent, the speed's own Civ VI limit (`game_turn_limit`): Online 250,
    # Quick 330, Standard 500, Epic 750, Marathon 1500. It was a fixed 250, which
    # is Online's alone, so a Standard game would have been scored at turn 250.
    ap.add_argument("--max-turns", type=int, default=None)
    # Kept only so old external launchers remain parse-compatible.  Live play
    # accepts but ignores it: score gaps are recorded for analysis and never
    # retire a verification game.
    ap.add_argument("--restart-below-leader-ratio", type=float, default=None,
                    help="deprecated compatibility option; forwarded for old "
                         "launchers but ignored by live play, which finishes "
                         "verification games")
    # ⚠⚠⚠ THE SEAT WAS RANDOM FOR 190 RUNS, AND NOTHING SAID SO.
    #
    # `civ6_play.py` has taken `--leader` (and verifies the pick off the rendered
    # picker) for as long as this script has existed, and this script never passed
    # it. A census of every `seat` event under `civvis-civ6-runs/control`:
    #
    #     190 runs, 49 distinct civilizations
    #     Trajan   4 / 190  (2.1%)      Rome  5 / 190  (2.6%)
    #     modal seat: Philip II of Spain, 8
    #
    # Two things were silently lost. The operator's standing brief is Rome and
    # Trajan, and the ladder was answering a different question 97.9% of the time.
    # And `civ6_brain.seat_civ` narrows `--strategy auto` by the civ Civ 6 DEALT —
    # `--civ Rome` picks `g56-48` at a 0.510 bound where the overall fallback is
    # `adv-religious` at 0.410 — so the narrowing that exists could almost never
    # fire, because the league rates only four civs and the deal was rarely one.
    #
    # ⚠ The civ effect is large enough to swamp a code change ([[civvis-rating-and-fleet]]
    # measured Rome at 37.7% of league wins against Sumeria's 14.6%), so 190 rows
    # dealt 49 different civs are not one experiment; pinning the seat is what makes
    # consecutive rows comparable at all. Rows recorded before this change carry a
    # random seat and cannot be pooled with rows recorded after it.
    #
    # Keep the default deterministic and forward explicit operator selections.
    ap.add_argument("--leader", default=ROMAN_LEADER,
                    help="Civ VI leader identifier (default: Trajan)")
    ap.add_argument("--timeout", type=float, default=5400.0)
    # ⚠⚠⚠ THE OUTER WATCHDOG MUST SIT ABOVE THE INNER CEILING, NOT ABOVE
    # `--timeout`, AND FOR TEN DAYS IT DID BOTH BECAUSE THEY WERE THE SAME
    # NUMBER.
    #
    # `civ6_play --timeout` used to be a hard stop, so `timeout + 600` was
    # comfortably the last resort. #1532 made that budget EXTEND while a run can
    # still reach `--max-turns`, up to `--timeout-ceiling` (1.5x by default) --
    # and left this watchdog where it was. 5400 * 1.5 = 8100 s of legitimate
    # inner budget underneath a 6000 s outer kill.
    #
    # So the backstop started firing first, on healthy games. Run
    # civvis-20260811T115348Z was stopped at **turn 194 of 250, score 490, still
    # advancing**, exactly 100 min 41 s after it started -- `timeout + 600` to
    # the second. And because the outer path SIGTERMs the child, the run never
    # writes its summary: the ladder keeps a row carrying `last_turn` and
    # `last_score` with NO `reason`, which reads like a finished game to anything
    # that does not check for the missing field.
    #
    # The two budgets have to be derived from one number. This is passed to the
    # child as `--timeout-ceiling` and the watchdog is set above it, so raising
    # either one cannot silently invert them again.
    ap.add_argument("--timeout-ceiling", type=float, default=None,
                    help="hard wall-clock bound handed to civ6_play as "
                         "--timeout-ceiling; the outer watchdog is set above it. "
                         "Defaults to 1.5x --timeout, matching civ6_play's own "
                         "default. Pass a value equal to --timeout to restore a "
                         "non-extending budget.")
    # ⚠ The LAST resort, not the first. `civ6_play --frozen-seconds` (480s)
    # watches the same thing from inside its own loop and gets first refusal;
    # this one exists for when that loop is itself blocked and therefore cannot
    # fire. More patient for exactly that reason.
    ap.add_argument("--frozen-seconds", type=float, default=900.0,
                    help="kill an attempt whose TURN has not advanced for this "
                         "long, from outside its harness")
    # ★★★★ A FROZEN GAME IS RESUMED, NOT SCORED. See `resume_from_autosave`:
    # three leading games died on the clock in one day, each with a
    # turn-fresh autosave on disk.
    #
    # ⚠ THE BUDGET IS PACED BY THE PARK RATE, AND THE PARK RATE ROSE. The
    # default was 3 when a live game parked once or twice; on 2026-08-31 run
    # civvis-20260831T140630Z parked FOUR times by t118 (t87, t112, t112,
    # t118), ran out of budget mid-recovery, and was killed while standing at
    # 0.589 of the leader — exactly the sort of incomplete evidence the
    # full-game policy protects. Each resume past the third walks further back
    # still (see
    # `RESUME_STEPS`), so the extra budget costs only the ~13 minutes a
    # genuinely dead park wastes per attempt plus the turns it replays, against
    # losing a live game's whole remaining arc.
    ap.add_argument("--max-resumes", type=int, default=6,
                    help="how many times a frozen attempt is reloaded from its "
                         "latest autosave under <tag>-contN before it is scored "
                         "as it stands (0 disables)")
    ap.add_argument("--resume-min-turn", type=int, default=RESUME_MIN_TURN,
                    help="a game frozen before this turn is not worth reloading")
    # ⚠⚠ THE DEFAULT WAS `domination`, AND THE COMMENT SAYING SO WAS ALREADY HERE.
    #
    # "A ladder left on this default measures a plan that cannot complete" was
    # written on 2026-07-31 against a different mechanism — `findWarTarget` needs a
    # REVEALED rival city, and meeting a civilization reveals none of its land, so
    # the target set stayed empty (`met: 1`, `cities_SEEN: 0` at t125, zero
    # declarations in every unforced run). The diagnosis landed; the default did
    # not move. All 104 rows of `civvis_ladder.jsonl` then carried `domination`
    # with ZERO wins, and the 21 `victory` events in them are RIVALS winning.
    #
    # ★★★★★ It is also out of budget, independently of that mechanism.
    # `victory_eval`'s own per-target turn limits are 650 for Domination and 300
    # for Score; this ladder runs `--max-turns 250`. Measured at exactly those
    # settings (`victory_eval --target domination,score --games 8 --players 6
    # --turns 250`): eight of eight domination-targeted games ended by score at the
    # turn limit, none by conquest. Score is the only lane whose budget is near 250.
    #
    # ★★★★★ NATIVE STRENGTH SAYS NOT TO PIN A LANE, BUT THE FIRAXIS BRIEF NOW
    # EXPLICITLY EXCLUDES THE LANE THAT MAKES ADAPTIVE WIN.
    #
    # Mirrored head-to-head at this ladder's own profile, 30 map pairs, 6 players,
    # 250 turns, using the arms added in #857:
    #
    #     score-target   vs domination-target   68.3% / 70.0%   +147 Elo  CONFIRMED
    #     adaptive       vs score-target        98.3%           -708 for score
    #     adaptive       vs domination-target   100.0%  60-0    p=0.0000
    #
    # So the ordering is **adaptive >> score > domination**, and the deployed
    # setting is the worst of the three: untargeted `advanced` beat it 60-0, with
    # `advanced_target_domination` recording ZERO victories of any type in 60 games.
    #
    # ⚠ THE REASONING THAT MOTIVATED PINNING A LANE AT ALL DOES NOT HOLD. The note
    # on `--victory` in civvis_orders.rs says that left to itself the agent "picked
    # `religion` with `victory=None`, unreachable in 250 turns". Untargeted
    # `advanced` wins 48 of its 60 BY RELIGION at a 250-turn cap in the run above.
    # Whatever made religion look unreachable, it was not the turn budget.
    #
    # `civvis` is the value that restores letting the agent choose; it maps to a
    # plain `AdvancedAi::new()` with no `VictoryTarget`, which is the `advanced`
    # controller both evaluations above were run against. It stays available.
    # But 48 of its 60 native wins at this exact profile were Religious Victory,
    # so it does not answer a brief that excludes religion. Of the two requested
    # lanes, Science is the viable first attempt: it needs no contact, whereas
    # Domination has both the revealed-city blocker and the 250-turn budget failure
    # above. This pins OUR plan only; rivals retain every Firaxis victory condition.
    #
    # ⚠ `domination`, `score` and `civvis` stay available and unchanged; only the
    # default moves. Rows either side of this change are NOT comparable.
    #
    # ★★★★★ CULTURE, RELIGIOUS AND DIPLOMATIC WERE MISSING FROM THIS LIST, and
    # the reasoning above was written as though the choice were between the four
    # that were here. It was not a menu: `advanced.rs` gates each lane's
    # machinery on being TARGETED at it, and the gate is NEGATIVE — a targeted
    # agent aiming anywhere else prices great-work buildings
    # (`advanced.rs:18365`) and Missionaries (`advanced.rs:18115`) at -10_000 and
    # abstains from non-emergency World Congress ballots
    # (`advanced.rs:12830`). So every ladder attempt run at this default has been
    # playing with three of Civilization VI's five victory conditions switched
    # off in its own production valuation. All six of `VictoryTarget`'s variants
    # are selectable now; the names are the enum's own `as_str` spellings and
    # `civvis_orders` parses them through its `FromStr`, so the two lists cannot
    # drift.
    #
    # ⚠ The default does NOT move with this change. Science stays the default
    # until a lane is measured to beat it; rows are still separated by
    # `code_rev`, and an attempt that passes `--victory culture` is a different
    # experiment from the rows above it.
    #
    # 2026-08-18: A LANE WAS MEASURED TO BEAT IT, so the default moved and this
    # launcher stopped declaring one. `victory_eval` at this exact profile put
    # science at 0/16 and diplomatic at 14/16, and every named lane beat the
    # science-targeted incumbent under `ai_eval`. The value now lives once, in
    # `civ6_play.DEFAULT_CIVVIS_VICTORY`, with the evidence beside it; the
    # reasoning above is kept because it is the record of what was believed
    # while 307 attempts were spent on a lane this screen cannot make land.
    ap.add_argument("--victory", default=DEFAULT_VICTORY,
                    choices=VICTORY_LANES,
                    help=f"victory objective; defaults to {DEFAULT_VICTORY}. "
                         "Every VictoryTarget the engine implements is "
                         "selectable; `civvis` lets the agent choose its own")
    # The rated genome is an opt-in experiment. Its internal league strength does
    # not establish Firaxis transfer, while stock AdvancedAi has the powered
    # deployment-shaped result and makes concurrent controller work attributable.
    ap.add_argument("--strategy", default=DEFAULT_STRATEGY,
                    help="strategy the decider loads; empty keeps stock AdvancedAi. "
                         "`auto` is an uncalibrated opt-in")
    # ★★★★★ ON BY DEFAULT since 2026-08-03, on the operator's call.
    #
    # 96 of 123 corpus runs reaching turn 50 NEVER DECLARED WAR, and the corpus
    # holds only 58 `cannot_declare` refusals — all of them inside two runs. So
    # the declaration was not being refused, it was not being ATTEMPTED. CIVVIS's
    # own diplomacy wants a casus belli or a denouncement matured over five
    # turns, and NOTHING matures on a board that `--fresh-board` rebuilds every
    # turn, so the decline is an artefact of the reconstruction rather than a
    # judgement about the war (see the `Decider` docstring in civ6_brain.py).
    #
    # ⚠ The default lives HERE rather than in ~/civvis-batch-loop.sh because the
    # supervisor is a long-running zsh process that holds its script's inode for
    # its whole life: editing that file — even atomically — does not reach the
    # running loop, and a batch launched 18 minutes after such an edit still ran
    # the old command line. The runner tree re-checkouts `origin/main` between
    # batches, so a default that ships in the repo DOES take effect without
    # restarting anything.
    #
    # ⚠⚠ This changes what the ladder measures. Rows are separated by
    # `code_rev`, but the code_rev boundary at this commit also carries a
    # configuration change — do not read a before/after difference as a code
    # effect.
    # ⚠⚠ DEFAULT FLIPPED TO OFF 2026-08-03, and the flip is the whole point: this
    # defaulted to TRUE, so every live batch carried an override that `civ6_play`
    # refuses outright as replay-only. It only worked because this script ran its own
    # decider; with one decider it cannot work, and defaulting to a value that always
    # aborts the batch would be a worse failure than the one being fixed. Passing it
    # explicitly is refused, loudly, by the check at the top of `main`.
    ap.add_argument("--war-from-plan", action=argparse.BooleanOptionalAction,
                    default=False,
                    help="REFUSED for live games; see the guard in civ6_play.main. "
                         "Kept so a batch that asks for it fails instead of quietly "
                         "measuring something else")
    ap.add_argument("--deal-sessions", dest="deal_sessions", action="store_const",
                    const="all", default=None,
                    help="forwarded to civ6_play.py: send every deal inside a "
                         "MAKE_DEAL session (default: CIVVIS_DEAL_SESSIONS, else off)")
    ap.add_argument("--peace-deal-sessions", dest="deal_sessions", action="store_const",
                    const="peace", help="forwarded to civ6_play.py: sessions for peace only")
    ap.add_argument("--trade-deal-sessions", dest="deal_sessions", action="store_const",
                    const="trade",
                    help="forwarded to civ6_play.py: sessions for trades, peace sent directly")
    ap.add_argument("--no-deal-sessions", dest="deal_sessions", action="store_const",
                    const="off", help="send every deal directly, whatever the policy says")
    ap.add_argument("--deal-ask-on-tick", dest="deal_ask_on_tick", action="store_const",
                    const=True, default=None,
                    help="forwarded to civ6_play.py: put peace and alliance questions "
                         "on the next tick (default: CIVVIS_DEAL_ASK_ON_TICK, else off)")
    ap.add_argument("--no-deal-ask-on-tick", dest="deal_ask_on_tick", action="store_const",
                    const=False, help="ask inside the opening statement, whatever the policy says")
    ap.add_argument("--deal-counter-refuse", dest="deal_counter_refuse", action="store_const",
                    const=True, default=None,
                    help="forwarded to civ6_play.py: decline a refusal left on the deal "
                         "screen with REJECTED (default: CIVVIS_DEAL_COUNTER_REFUSE, else off)")
    ap.add_argument("--no-deal-counter-refuse", dest="deal_counter_refuse",
                    action="store_const", const=False,
                    help="close an expired counter wait as before, whatever the policy says")
    ap.add_argument("--luxury-quote-proposals", dest="luxury_quote_proposals",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: propose back a luxury ask refused "
                         "with a price inside our ceiling (default: "
                         "CIVVIS_LUXURY_QUOTE_PROPOSALS, else off)")
    ap.add_argument("--no-luxury-quote-proposals", dest="luxury_quote_proposals",
                    action="store_const", const=False,
                    help="walk away from a priced luxury refusal as before, whatever "
                         "the policy says")
    ap.add_argument("--unanswered-proposal-withdraw", dest="unanswered_proposal_withdraw",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: withdraw an ask whose session "
                         "closed unanswered before the turn ends (default: "
                         "CIVVIS_UNANSWERED_PROPOSAL_WITHDRAW, else off)")
    ap.add_argument("--no-unanswered-proposal-withdraw", dest="unanswered_proposal_withdraw",
                    action="store_const", const=False,
                    help="end the turn after an unanswered ask's hold as before, "
                         "whatever the policy says")
    ap.add_argument("--dv-join-winner", dest="dv_join_winner",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: vote A on the rival predicted to "
                         "take the Diplomatic Victory +2 when our bank cannot outvote "
                         "it (default: CIVVIS_DV_JOIN_WINNER, else off)")
    ap.add_argument("--no-dv-join-winner", dest="dv_join_winner",
                    action="store_const", const=False,
                    help="cast the Diplomatic Victory ballot as before, whatever the "
                         "policy says")
    ap.add_argument("--wc-join-plurality", dest="wc_join_plurality",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: vote the Migration Treaty, World "
                         "Ideology and Mercenary Companies with the block predicted to "
                         "carry them (default: CIVVIS_WC_JOIN_PLURALITY, else off)")
    ap.add_argument("--no-wc-join-plurality", dest="wc_join_plurality",
                    action="store_const", const=False,
                    help="cast those resolutions as before, whatever the policy says")
    ap.add_argument("--wc-join-cast", dest="wc_join_cast",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: on every regular resolution, move "
                         "our vote onto the option and target the rivals' cast votes "
                         "already carry (default: CIVVIS_WC_JOIN_CAST, else off)")
    ap.add_argument("--no-wc-join-cast", dest="wc_join_cast",
                    action="store_const", const=False,
                    help="cast the regular resolutions as before, whatever the policy says")
    ap.add_argument("--dv-join-cast", dest="dv_join_cast",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: the Diplomatic Victory resolution "
                         "moves our vote onto the option and target the rivals' cast "
                         "votes already carry (default: CIVVIS_DV_JOIN_CAST, else off)")
    ap.add_argument("--no-dv-join-cast", dest="dv_join_cast",
                    action="store_const", const=False,
                    help="cast the Diplomatic Victory resolution as before, whatever the policy says")
    ap.add_argument("--wc-military-edge", dest="wc_military_edge",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: in a two-major game Military Advisory "
                         "votes B on the rival's own class, or A on ours (default: "
                         "CIVVIS_WC_MILITARY_EDGE, else off)")
    ap.add_argument("--no-wc-military-edge", dest="wc_military_edge",
                    action="store_const", const=False,
                    help="cast Military Advisory as before, whatever the policy says")
    ap.add_argument("--dv-claim-cast", dest="dv_claim_cast",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: the Diplomatic Victory resolution "
                         "claims A on us with the fewest votes the rivals' cast votes "
                         "leave winning, when the bank pays it (default: "
                         "CIVVIS_DV_CLAIM_CAST, else off)")
    ap.add_argument("--no-dv-claim-cast", dest="dv_claim_cast",
                    action="store_const", const=False,
                    help="cast the Diplomatic Victory claim as before, whatever the policy says")
    ap.add_argument("--wc-carry-tie", dest="wc_carry_tie",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: a regular resolution our own target "
                         "ties buys the one vote that carries it (default: "
                         "CIVVIS_WC_CARRY_TIE, else off)")
    ap.add_argument("--no-wc-carry-tie", dest="wc_carry_tie",
                    action="store_const", const=False,
                    help="leave target ties to the host, whatever the policy says")
    ap.add_argument("--wc-carry-offered", dest="wc_carry_offered",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: a regular resolution our vote would "
                         "miss buys the fewest votes that carry a target the ballot offers "
                         "(default: CIVVIS_WC_CARRY_OFFERED, else off)")
    ap.add_argument("--no-wc-carry-offered", dest="wc_carry_offered",
                    action="store_const", const=False,
                    help="leave a missed resolution missed, whatever the policy says")
    ap.add_argument("--wc-join-competitions", dest="wc_join_competitions",
                    action="store_const", const=True, default=None,
                    help="forwarded to civ6_play.py: a Science, Culture or Religious seat "
                         "votes itself into every scored competition while the Diplomatic "
                         "victory is on, and any other seat into the Aid Requests "
                         "(default: CIVVIS_WC_JOIN_COMPETITIONS, else off)")
    ap.add_argument("--no-wc-join-competitions", dest="wc_join_competitions",
                    action="store_const", const=False,
                    help="join only the lane's own competitions, whatever the policy says")
    ap.add_argument("--tile-export-every", type=int, default=4,
                    help="turns between map exports; the operator watches this against the game")
    ap.add_argument("--combat-frames", type=int, default=0,
                    help="forwarded to civ6_play.py: strike-opened mid-turn frames per turn")
    ap.add_argument("--replan-frames", type=int, default=2,
                    help="forwarded to civ6_play.py: mid-turn replan frames per turn "
                         "(revealed ground or a strike re-exports the board; 0 = off)")
    ap.add_argument("--settler-escort-cap-sync", dest="settler_escort_cap_sync",
                    action="store_true", default=True,
                    help="forward the safe host-side settler escort repair to civ6_play.py")
    ap.add_argument("--no-settler-escort-cap-sync", dest="settler_escort_cap_sync",
                    action="store_false",
                    help="disable the host-side settler escort repair for this batch")
    ap.add_argument("--orders-bin", default=str(HERE.parent / "target" / "release" / "civvis_orders"))
    ap.add_argument("--no-build", dest="build", action="store_false", default=True,
                    help="do not rebuild the checkout's release decider before attempts")
    ap.add_argument("--logs", default=None, help="directory for per-attempt logs")
    ap.add_argument("--no-pin", action="store_true", default=False,
                    help="allow the code to change mid-batch; rows stop being "
                         "comparable and the ledger can only say so afterwards")
    args = ap.parse_args()
    if args.load_save or args.diagnostic_label is not None:
        if not args.load_save or not (args.diagnostic_label or "").strip():
            ap.error("--load-save and a nonempty --diagnostic-label are required together")
        if args.attempts != 1 or args.no_pin or args.screen_gene:
            ap.error("saved-game diagnostics require --attempts 1, pinned code, and no live screen")
        if args.refresh_seconds not in (None, 0.0):
            ap.error("saved-game diagnostics require --refresh-seconds 0")
        args.refresh_seconds = 0.0
        args.diagnostic_label = args.diagnostic_label.strip()
    # The seat (leader, difficulty mix, map, size) is re-read per game from the
    # policy file, ahead of the leader default. See SEAT_KEYS.
    try:
        operator_seat(args)
    except ValueError as exc:
        print(f"difficulty schedule refused: {exc}", file=sys.stderr, flush=True)
        return 4
    args.leader = resolve_live_leader(args.leader)
    # Re-read per game, so the lane can be changed without restarting a
    # supervisor that has held its environment for days. See VICTORY_LANE_FILE.
    args.victory = operator_victory_lane(args.victory)
    # This game's victory switches, read with its lane and held for the whole
    # batch: a conductor deals a lane and its switches together, and deals the
    # NEXT game's as soon as one launches. A retry after a start that made no
    # game keeps the lane read here, so it must keep these switches too. Read
    # per attempt, five locked-screen starts of one batch (12-17, 19:35Z on)
    # each armed the batch's diplomatic lane under a newer deal's switches,
    # Diplomatic off in four of them. Every `-contN` reload is handed the same
    # list (`play_command`; see `civ6_play.requested_victories_off`).
    args.victories_off = victories_off_policy()
    # A lane whose victory is off is not played. A saved game's switches are its
    # own and not the policy's, so a diagnostic replay keeps the lane it names.
    lane_dealt = args.victory
    if not args.load_save:
        args.victory = open_victory_lane(args.victory, args.victories_off)
    # Re-read per game as well: the deal channel is a policy-file key.
    args.deal_sessions = deal_sessions_mode(args.deal_sessions)
    args.deal_ask_on_tick = deal_ask_on_tick_mode(args.deal_ask_on_tick)
    args.deal_counter_refuse = deal_counter_refuse_mode(args.deal_counter_refuse)
    args.luxury_quote_proposals = luxury_quote_proposals_mode(args.luxury_quote_proposals)
    args.unanswered_proposal_withdraw = unanswered_proposal_withdraw_mode(
        args.unanswered_proposal_withdraw)
    args.dv_join_winner = dv_join_winner_mode(args.dv_join_winner)
    args.wc_join_plurality = wc_join_plurality_mode(args.wc_join_plurality)
    args.wc_join_cast = wc_join_cast_mode(args.wc_join_cast)
    args.dv_join_cast = dv_join_cast_mode(args.dv_join_cast)
    args.wc_carry_tie = wc_carry_tie_mode(args.wc_carry_tie)
    args.wc_carry_offered = wc_carry_offered_mode(args.wc_carry_offered)
    args.wc_join_competitions = wc_join_competitions_mode(args.wc_join_competitions)
    args.dv_claim_cast = dv_claim_cast_mode(args.dv_claim_cast)
    args.wc_military_edge = wc_military_edge_mode(args.wc_military_edge)
    # The game's score clock: the speed's own limit unless `--max-turns` names
    # one, then the operator's per-batch cap over either. See TURN_CAP_FILE.
    args.max_turns = operator_turn_cap(
        game_turn_limit(args.max_turns, args.speed), speed=args.speed)
    dealt, args.screen_idle = screen_deal(args)
    for gene, reason in args.screen_idle.items():
        print(live_screen.idle_line(gene, reason), file=sys.stderr, flush=True)
    args.screen_gene = ",".join(dealt) or None

    logs = Path(args.logs).expanduser() if args.logs else Path.cwd() / "civvis-climb-logs"
    logs.mkdir(parents=True, exist_ok=True)
    # ⚠⚠⚠ THE SECOND DECIDER WAS ROUTING AROUND A DELIBERATE SAFETY GUARD.
    #
    # `civ6_play.main` refuses `--civvis-war-from-plan` outright, and its comment
    # gives the evidence: the override turns a plan's preferred rival into an
    # immediate declaration even when the planner DECLINED war, and live run
    # `live-loop-rome-20260802-0800` forced that declaration under a Religion plan
    # on turn 37, spent the remaining 213 turns in Recovery asking for peace, and
    # finished 400-1081. "A production launcher must not be able to bypass the
    # decider whose behavior it claims to measure."
    #
    # This script bypassed it anyway — not on purpose, but because it started its
    # OWN `civ6_brain.py`, which takes the flag directly and never sees that guard.
    # So `--war-from-plan`, enabled here on 2026-08-03, has been doing live exactly
    # what `civ6_play` forbids, and the guard has been reading as enforced.
    #
    # Now that there is one decider, the conflict cannot hide, and it is not this
    # script's to settle: one of the two deliberate decisions has to be withdrawn by
    # whoever owns them. Refusing is the honest failure — silently dropping the flag
    # would change what a batch measures without saying so, and silently keeping it
    # is what got us here.
    if args.war_from_plan:
        print("--war-from-plan is refused for live games by civ6_play.main, which "
              "calls it replay-only:\n"
              "  'the override turns a plan's preferred rival into an immediate "
              "declaration even when\n   the planner declined war' — live run "
              "live-loop-rome-20260802-0800 forced one under a\n   Religion plan on "
              "turn 37, spent 213 turns in Recovery, and finished 400-1081.\n"
              "This script used to bypass that guard by running a second decider. It "
              "no longer does.\n"
              "Run with --no-war-from-plan, or lift the guard in civ6_play.main "
              "deliberately.", file=sys.stderr)
        return 4

    orders_bin = Path(args.orders_bin)
    if not orders_bin.exists():
        print(f"no civvis-orders binary at {orders_bin}", file=sys.stderr)
        return 2

    holder = busy()
    if holder and not parked_for_restart(holder):
        print("something already holds the game; refusing to stop an unowned run",
              flush=True)
        return 3

    block_prefix, difficulty_blocks = None, None
    block_default_leader = args.leader
    if getattr(args, "difficulty_block_weights", None):
        block_prefix = run_tag_prefix()
        try:
            schedule = difficulty_blocks_for(args, RUN_ROOT, block_prefix, args.victories_off)
            if schedule is not None:
                difficulty_blocks = resources.enter_context(schedule)
        except (OSError, ValueError) as exc:
            print(f"difficulty schedule unavailable: {exc}", file=sys.stderr, flush=True)
            return 4

    backfill = None if args.load_save else start_ladder_backfill(logs)

    # ★★★★ GATE THE BATCH ON PREFLIGHT. `civ6_preflight.py` says in its own docstring
    # that "exit status is 0 only when every check passes, so this can gate a ladder"
    # -- and nothing called it. A gate nothing invokes is a gate that does not exist.
    #
    # Every check it runs corresponds to a defect that actually shipped, and the
    # newest one is the reason this wiring is worth the second it costs: a diagnostic
    # `println` on the decider's stdout shifts the whole --serve protocol by one line,
    # so CIVVIS decides correctly into a pipe nobody reads and the run silently falls
    # back to the hand-written ladder. That cost a live run 236 turns in.
    #
    # ⚠ `--skip-engine`: the ladder is being launched, not the test suite, and cargo
    # test here would add minutes to every batch. The engine is gated at merge.
    # `--cache-seal`: every live game is a one-attempt batch, so this runs at
    # every game boundary, and the codesign of Civ6.app was most of it. A valid
    # verdict is reused while the bundle's own files are unchanged.
    # `--skip-decider`: `check_attempt_decider` below probes the exact frozen
    # attempt binary with the actual victory lane and `--with`/`--without` arm
    # (including live-screen dealt genes) via `civ6_preflight.check_decider`.
    # Running the generic un-armed `--orders-bin` probe here spawned a duplicate
    # `civvis_orders --serve` (~1.5-2 s) on every live game launch.
    preflight = run([sys.executable, str(HERE / "civ6_preflight.py"), "--skip-engine",
                     "--cache-seal", "--skip-decider"], timeout=300.0)
    print(preflight.rstrip(), flush=True)
    if "PREFLIGHT FAILED" in preflight:
        print("refusing to start a batch on a broken bridge; fix the failures above",
              flush=True)
        return 4

    # A batch is a COMPARISON, so it is pinned to one program by default. Opting out
    # is a deliberate act with a name, not the silent default it used to be.
    # Raise the viewer and the popup backstop before the first attempt, not after:
    # the opening is the part of the game the operator most needs to see against the
    # real one, and a stuck screen in it costs the whole attempt.
    ensure_mirror()
    ensure_popup_clear()
    # The host restarts this one; see `retire_stale_wedge_watchdog`.
    retire_stale_wedge_watchdog()

    pinned = None if args.no_pin else code_state()
    if pinned is not None:
        behind = commits_behind_main()
        # Loud above a handful, because that is where "deliberately pinned" stops
        # being the likely explanation and "nobody rebuilt this tree" starts.
        staleness = ""
        if behind:
            staleness = (f"  ⚠ {behind} commits behind origin/main"
                         if behind >= 5 else f"  ({behind} behind origin/main)")
        print(f"batch pinned to {pinned}"
              + ("  ⚠ working tree is dirty; the fingerprint tracks it"
                 if "+" in pinned else "")
              + staleness, flush=True)

    print("saved-game diagnostic: no fresh-game win-rate measurement"
          if args.load_save else batch_power_line(args.attempts), flush=True)
    args.refresh_seconds = batch_refresh_seconds(
        args.refresh_seconds, pinned, args.attempts)
    if args.refresh_seconds == 0.0:
        print("decider frozen for the batch (--civvis-refresh-seconds 0): "
              "a pinned batch must measure one program", flush=True)

    outcomes = collections.Counter()   # how each played attempt ended
    played = 0          # attempts that produced a MEASUREMENT — the only budget
    started = 0         # iterations, for the log line only
    blocked_streak = 0
    batch_decider_sha = None
    verified_decider_arms: set[tuple] = set()

    while played < args.attempts:
        # Respect any reserved self-play benchmark hour strictly between games
        # without interrupting a game in play or burning `blocked_streak`.
        wait_for_reserved_self_play_hold()
        # ⚠ Gate BEFORE the tag, the mod sync and the log files. A blocked start that
        # gets that far leaves a run directory and two empty logs behind, which is
        # what made the dead-Steam batch look like eleven real attempts on disk.
        reason = blocked_reason()
        if reason is not None:
            if blocked_streak >= len(BLOCKED_BACKOFF_S):
                print(f"cannot start a game: {reason}. Gave up after "
                      f"{blocked_streak} waits; {played}/{args.attempts} attempts "
                      f"were played. NO CONCLUSION IS AVAILABLE FROM THIS BATCH.",
                      flush=True)
                return 3
            wait = BLOCKED_BACKOFF_S[blocked_streak]
            blocked_streak += 1
            print(f"blocked: {reason} — waiting {wait:.0f}s "
                  f"(no attempt spent; {played}/{args.attempts} played)", flush=True)
            if "Steam" in reason:
                wake_steam()
            time.sleep(wait)
            continue

        # ★ ONE FIRAXIS SELF-PLAY GAME FIRST, WHEN THE MARKER ASKS FOR ONE
        # (`FIRAXIS_SELF_PLAY_ONCE`). The marker is gone before the game is
        # launched, so whatever becomes of that game the next pass of this
        # loop is the batch's ordinary attempt. It spends no attempt and
        # writes no ladder row.
        self_play_request = None if args.load_save else take_firaxis_self_play_once()
        if self_play_request is not None:
            play_firaxis_self_play(args, logs, self_play_request)
            continue

        # The first repair already overlaps preflight. On a multi-attempt
        # batch, give the previous attempt's summary the same recovery path.
        if started and not args.load_save:
            backfill = start_ladder_backfill(logs, backfill)

        attempt = played + 1
        started += 1
        tag = f"{block_prefix or run_tag_prefix()}{stamp()}"
        # ⚠ THE CODE CHANGES BETWEEN ATTEMPTS AND THE LEDGER COULD ONLY SAY SO
        # AFTERWARDS. The harness re-installs the mod at the start of every attempt,
        # so a fix landed mid-batch takes effect on the next row — and every earlier
        # row then describes a different program under the same column headings.
        # Recording `code_rev` made that visible in hindsight and did nothing to stop
        # it: on 2026-07-31 a commit at 12:45 silently unfroze a batch that had been
        # deliberately frozen at `1ee5dcb` with eleven attempts still queued, and the
        # freeze existed only as an intention in an operator's head.
        # Captured HERE, at attempt start, because that is when the mod is synced.
        code_rev = code_state()
        if pinned is not None and code_rev != pinned:
            print(f"\nTHE BUILD CHANGED MID-BATCH — pinned {pinned}, now {code_rev}.\n"
                  f"  {played} attempt(s) were played on {pinned}. This batch ends "
                  f"here so its rows stay comparable;\n  the remaining "
                  f"{args.attempts - played} would have measured a different program "
                  f"under the same heading.\n  Start a new batch to measure "
                  f"{code_rev}, or pass --no-pin to mix revisions deliberately.",
                  flush=True)
            return 4
        difficulty_slot = None
        if difficulty_blocks is not None:
            try:
                difficulty_slot = difficulty_blocks.reserve(tag)
            except (OSError, ValueError) as exc:
                print(f"could not reserve a difficulty slot: {exc}", file=sys.stderr, flush=True)
                return 4
            args.difficulty = difficulty_slot["difficulty"]
            args.leader = difficulty_slot.get("leader", block_default_leader)
            print(f"[difficulty schedule] block {difficulty_slot['block']} "
                  f"slot {difficulty_slot['slot']}/{difficulty_slot['slots']}: "
                  f"{args.difficulty}, {args.leader}", flush=True)
        # ★★★★ The program that will actually play: see `refresh_orders_binary`.
        print(refresh_orders_binary(orders_bin, args.build), flush=True)
        try:
            attempt_bin = freeze_attempt_decider(orders_bin, tag)
        except OSError as error:
            print(f"cannot freeze this attempt's decider: {error}", flush=True)
            return 4
        attempt_sha = binary_sha256(attempt_bin)
        if attempt_sha is None:
            print(f"cannot verify frozen decider {attempt_bin}", flush=True)
            return 4
        if pinned is not None and batch_decider_sha not in (None, attempt_sha):
            print("THE DECIDER BINARY CHANGED MID-BATCH — "
                  f"pinned {batch_decider_sha}, now {attempt_sha}. "
                  "Start a new batch for the new executable.", flush=True)
            return 4
        batch_decider_sha = attempt_sha
        # The bridge checkout and a supplied binary may be different trees.
        # Report the exact copied image that will drive every continuation.
        print(decider_provenance_line(attempt_bin, digest=attempt_sha), flush=True)
        # Probe each `(binary_sha256, with_, without, victory, strategy)` tuple
        # once per batch: single-attempt live runs probe the exact frozen binary
        # and arm once (eliminating the duplicate preflight spawn), while
        # multi-attempt batches skip redundant re-probes when the binary and arm
        # are unchanged and still re-probe whenever a live-screen flip changes
        # the dealt arm.
        decider_arm_key = (attempt_sha, *attempt_decider_arm(args, tag, attempt_bin))
        if decider_arm_key not in verified_decider_arms:
            if not check_attempt_decider(args, tag, attempt_bin):
                print("refusing to launch: the frozen decider rejected this attempt's arm",
                      flush=True)
                return 4
            verified_decider_arms.add(decider_arm_key)
        print(f"\n=== attempt {attempt}/{args.attempts}  {tag}  code={code_rev} ===",
              flush=True)
        # The database path is as much part of a run as its event log.  SQLite
        # keeps an ATTACH bound to an inode, so deleting a global path while a
        # game still has it open creates a new, invisible order channel.
        orders_db = RUN_ROOT / tag / "orders.sqlite"

        load_save, diagnostic = None, None
        if args.load_save:
            try:
                load_save, diagnostic = prepare_save_diagnostic(
                    args, tag, code_rev, attempt_bin)
            except (OSError, ValueError) as error:
                print(f"saved-game diagnostic refused before launch: {error}",
                      file=sys.stderr, flush=True)
                return 4
            print(f"diagnostic {args.diagnostic_label!r}: "
                  f"input sha256={diagnostic['input_sha256']}", flush=True)

        play_log = (logs / f"{tag}-play.log").open("w")
        # ⚠ No `<tag>-brain.log` any more, and its absence is the point: an empty
        # file next to a real one reads as "the decider said nothing". The single
        # decider logs to `<run-dir>/brain.log`, where `civ6_play` puts it.
        attempt_started_at = time.time()
        # When the running segment (the attempt, then each `-contN`) launched:
        # a crash report older than this belongs to some earlier game.
        segment_started_at = attempt_started_at
        prepare_cleanup_ownership(
            tag, baseline_pids=getattr(env, "_LAST_GAME_PIDS", ()))
        play = subprocess.Popen(
            play_command(args, tag, orders_db, attempt_bin, load_save=load_save),
            stdout=play_log, stderr=subprocess.STDOUT,
        )
        player_pid = getattr(play, "pid", None)
        if isinstance(player_pid, int):
            complete_cleanup_ownership(tag, player_pid)

        # Bound before the `try` so the ledger stamp below reads a variable that
        # always exists, rather than relying on the exact control flow that
        # happens to reach it today.
        why = None
        # The run dir the attempt's outcome is read from: the original tag, or
        # the last `<tag>-contN` it was resumed under. See `resume_from_autosave`.
        run_tag = tag
        resumes: list[dict] = []
        # Rivals this game's continuations open no deal session with, and the
        # last turn of each hold (`hung_rival_quarantine`).
        quarantine: dict[int, int] = {}
        # The shorter hold on peace asks to those rivals, and how many times
        # each hung this game (`hold_hung_rival`).
        peace_hold: dict[int, int] = {}
        rival_hangs: dict[int, int] = {}
        torn_down = False
        record: dict = {}
        # The frozen run's own row, kept in case the reload never reaches a turn:
        # a resume that fails must not erase the game it was trying to save.
        before_resume: dict = {}
        try:
            while True:
                # Above the child's own ceiling, never above its base budget. See
                # `--timeout-ceiling`: these two numbers inverted once and killed
                # healthy games at turn 194.
                why = wait_watching_the_turn(play, run_tag, attempt_ceiling(args) + 600,
                                             args.frozen_seconds)
                if why == "timeout":
                    print("attempt exceeded its own timeout; stopping it", flush=True)
                    play.send_signal(signal.SIGTERM)
                elif why == "locked":
                    # Already signalled inside the watcher. Named separately so the
                    # log does not blame a timeout for an unattended machine.
                    print("attempt abandoned: the screen stayed locked", flush=True)
                # `civ6_play` owns the decider now and stops it on the way out
                # (`stop_brain`, also registered with atexit), so there is nothing to
                # signal from here. `teardown()` still sweeps a brain that outlived a
                # play process killed by signal, which is the case that motivated the
                # explicit terminate in the first place.
                play_log.close()
                # ★ SNAPSHOT A FROZEN GAME'S NATIVE LOGS BEFORE TEARDOWN, WHATEVER
                # TEARDOWN DECIDES. Copying them is read-only. It used to wait for
                # a proven cleanup, so live King civvis-20261004T185259Z (game 72),
                # whose teardown was refused, kept no DiplomacyManager.csv, and the
                # next launch overwrote the only record of what wedged it.
                if why == "frozen":
                    try:
                        manifest = civ6_native_log_snapshot.snapshot(
                            env.logs_dir(), RUN_ROOT / run_tag / "native-freeze-logs")
                        print(f"[resume] native log snapshot: {manifest}", flush=True)
                    except OSError as error:
                        print(f"[resume] native log snapshot failed: {error}", flush=True)
                # Older embedding tests and operators may supply a cleanup
                # callback that returns None; only an explicit False is a
                # refusal from the built-in ownership guard.
                cleanup_ok = teardown(run_tag) is not False
                torn_down = cleanup_ok
                # The run is over: write up every settler it lost to capture,
                # beside its events, before the row is read.
                write_settler_capture_dossiers(run_tag)
                # Read once per run: this is the attempt's row unless it resumes.
                record = outcome_of(run_tag)
                # Like a freeze's, before anything can relaunch into Logs, and
                # whatever cleanup decided: copying is read-only.
                if is_native_crash(why, record):
                    preserve_crash_evidence(run_tag, segment_started_at)
                if not cleanup_ok:
                    print(f"[resume] cleanup for {run_tag} was not proven; "
                          "not launching a continuation over a surviving game",
                          flush=True)
                    break
                save = resume_from_autosave(
                    record, why, len(resumes), args, attempt_started_at,
                    used_saves={resume["save"] for resume in resumes},
                    stride_index=resume_stride_index(resumes, record.get("last_turn")),
                )
                if save is None:
                    break
                cont = f"{tag}-cont{len(resumes) + 1}"
                if diagnostic is not None:
                    try:
                        check_diagnostic_pins(diagnostic, attempt_bin)
                        write_diagnostic_marker(cont, diagnostic)
                    except OSError as error:
                        print(f"[resume] diagnostic continuation refused: {error}",
                              flush=True)
                        record["diagnostic_resume_refused"] = str(error)
                        break
                try:
                    manifest = civ6_save_snapshot.snapshot(
                        save, RUN_ROOT / run_tag / "native-recovery-save",
                        root_tag=tag, frozen_tag=run_tag, continuation_tag=cont,
                        last_turn=record.get("last_turn"))
                    print(f"[resume] selected save snapshot: {manifest}", flush=True)
                except OSError as error:
                    print(f"[resume] selected save snapshot failed: {error}; "
                          "retaining original reload", flush=True)
                ended_how = "froze" if why == "frozen" else "crashed"
                print(f"[resume] {run_tag} {ended_how} at turn {record.get('last_turn')}; "
                      f"reloading {save.name} under {cont} (resume {len(resumes) + 1} "
                      f"of {args.max_resumes})", flush=True)
                if not resumes and diagnostic is None:
                    publish_t9_opening_for_reload(tag, record)
                resumes.append({"tag": cont, "from_turn": record.get("last_turn"),
                                "save": save.name})
                # The rival whose turn hung is not asked again for a while;
                # earlier holds of this game stand until their own last turn.
                hung = hung_rival_quarantine(RUN_ROOT / run_tag) if why == "frozen" else None
                if hung is not None:
                    hold_hung_rival(quarantine, peace_hold, rival_hangs, hung[0], hung[1])
                    print(f"[resume] player {hung[0]}'s turn hung after a deal session; "
                          f"no deal session with that player through turn {hung[1]}, "
                          f"and no peace ask through turn {peace_hold[hung[0]]}",
                          flush=True)
                # The player's terminal recorder runs before this loop returns.
                # Give it explicit ancestry now, while the climb owns the reload,
                # so it can reconstruct ownership without guessing from tag names.
                try:
                    from civ6_conquest import write_recovery_chain
                    write_recovery_chain(RUN_ROOT, tag, resumes)
                except (OSError, ValueError) as error:
                    print(f"[resume] conquest ancestry unavailable: {error}; "
                          "continuing with segment accounting", flush=True)
                before_resume = record
                run_tag = cont
                play_log = (logs / f"{cont}-play.log").open("w")
                prepare_cleanup_ownership(
                    cont, baseline_pids=getattr(env, "_LAST_GAME_PIDS", ()))
                torn_down = False
                segment_started_at = time.time()
                play = subprocess.Popen(
                    play_command(args, cont, RUN_ROOT / cont / "orders.sqlite",
                                 attempt_bin, load_save=save, quarantine=quarantine,
                                 peace_hold=peace_hold),
                    stdout=play_log, stderr=subprocess.STDOUT,
                )
                player_pid = getattr(play, "pid", None)
                if isinstance(player_pid, int):
                    complete_cleanup_ownership(cont, player_pid)
        finally:
            # The loop tears each run down before it resumes or breaks; this
            # is the safety net for an exception between those two points.
            if not play_log.closed:
                play_log.close()
            if not torn_down:
                teardown(run_tag)

        if not record:
            record = outcome_of(run_tag)
        if resumes and not reached_a_turn(record):
            # ⚠ THE RELOAD NEVER REACHED A TURN (the Load Game flow refused, the
            # save would not open, the game did not come back). The attempt is
            # the frozen game as it stood, not a hole: keep its row and say the
            # resume failed, so nothing that was played is lost from the ledger.
            #
            # ⚠ A REFUSED RELOAD READS TURN -1, NOT None: `civ6_play` starts its
            # state at `turn: -1` and writes that into the summary when the seat
            # check refuses the game before a turn. `is None` let seven 12-05..06
            # rows through as `wrong_game_victories, last_turn -1` in place of the
            # game that had been played to turn 66-171 (`reached_a_turn`).
            failed = record.get("blocked") or tail_of(logs / f"{run_tag}-play.log")
            record = before_resume
            record["reason"] = "attempt frozen; resume failed"
            record["resume_failed"] = {"tag": run_tag, "why": failed or "no turn observed"}
        if resumes:
            # ★ SAY IT WAS RESUMED. The row's score is the continuation's; the
            # original tag and each freeze turn are kept so a reader can tell a
            # game that ran through from one that was reloaded, and find both
            # run dirs.
            record["resumed_from"] = tag
            record["resumes"] = resumes
        # `civ6_play` normally writes the terminal summary that says why it
        # stopped. When it instead disappears after a real turn, retain the
        # process return code and last exported state. This is reporting only:
        # it changes neither the attempt's reason nor how it is scored.
        if record.get("reason") is None:
            child_exit = record_unexplained_child_exit(
                run_tag, why, getattr(play, "returncode", None), record)
            if child_exit is not None:
                record["child_exit"] = child_exit
        # ★★★★★ A KILLED ATTEMPT MUST SAY SO IN THE LEDGER.
        #
        # `outcome_of` reads what `civ6_play` wrote on its way out. A run this
        # loop SIGTERMs never gets there, so the row carries `last_turn` and
        # `last_score` from the event stream and NO `reason` — and a row with a
        # turn count and a score reads like a finished game to anything that does
        # not check for the missing field. One is in the ladder from 2026-08-11:
        # `civvis-20260811T115348Z`, turn 194 of 250, score 490, stopped by the
        # outer watchdog while still advancing. I included it in medians myself
        # before noticing.
        #
        # This loop knows exactly why it killed the attempt and was throwing that
        # away. Stamp it, and only when the harness supplied nothing — a reason
        # `civ6_play` wrote is the better answer and must never be overwritten.
        if record.get("reason") is None and why is not None:
            record["reason"] = f"attempt {why}"
        record["utc"] = datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        record["victory_target"] = args.victory
        if lane_dealt != args.victory:
            record["victory_dealt"] = lane_dealt
        record["difficulty_asked"] = args.difficulty
        if difficulty_slot is not None:
            record["difficulty_block"] = difficulty_slot
        record["leader_asked"] = args.leader or None
        # Stamp the requested ledger override here too, rather than relying
        # solely on a graceful child summary: a crashed force-on arm is still
        # an arm, not an unexplained deployment row.
        record["forced"] = sorted(args.with_)
        # The dealt arm, on the climb's own row as well as the summary, so a
        # screened game that never wrote a summary still counts as dealt.
        arms = {gene: screen_arm(tag, gene, args.difficulty, args.victory)
                for gene in live_screen.split(args.screen_gene)}
        record["screen_gene"] = next(iter(arms), None)
        record["screen_arm"] = next(iter(arms.values()), None)
        record["screen_arms"] = arms or None
        record["screen_idle"] = args.screen_idle or None
        record["code_rev"] = code_rev

        # ★★★★★ A ROW THAT WAS DEALT SOMETHING ELSE MUST SAY SO, WIN OR NOT.
        #
        # `is_win` already refuses to count a VICTORY at the wrong rung, and the
        # reasoning above it is right: `setup: "(absent)"` on this build means
        # several requested settings never applied, so the `seat` event read back
        # from inside the game is the only trustworthy witness.
        #
        # But that check only ever fires on a win. Every LOSING row — which is all
        # of them so far — was written with `difficulty_asked: DIFFICULTY_SETTLER`
        # beside a seat that said something else, and nothing said a word. Those
        # rows then sit in the ledger being compared against each other as though
        # they were the same experiment.
        #
        # Measured 2026-08-02: 25 consecutive runs dealt DIFFICULTY_SETTLER and the
        # 26th dealt DIFFICULTY_PRINCE, on identical setup code. So this is rare,
        # not chronic — which is exactly why it needs to be recorded rather than
        # watched for. A one-in-twenty-six silent substitution is the kind of thing
        # that is never noticed and quietly explains a whole batch.
        #
        # ⚠ Recorded, NOT fatal. A game at the wrong rung is still a game, and the
        # data is still worth having; what it must not do is masquerade as the rung
        # that was asked for. `settings_dealt` is the field a reader can filter on.
        mismatch = settings_mismatch(
            {"difficulty": args.difficulty, "map_size": args.map_size,
             "speed": args.speed, "leader": args.leader},
            record.get("seat") or {})
        if mismatch:
            record["settings_mismatch"] = mismatch
            for field, pair in mismatch.items():
                print(f"  ⚠ {field}: asked {pair['asked']}, the game dealt "
                      f"{pair['dealt']} — this row is NOT comparable with the rest "
                      f"of the batch", flush=True)

        # ⚠ NO TURN WAS EVER OBSERVED, so this row is not a loss — it is a run that
        # did not happen. It is still written down, because a batch with holes in it
        # has to SHOW the holes, but it is marked and it does not spend a rung. The
        # game can also die after the gate above passed (Steam quitting between the
        # check and the launch is the exact case that started this), so the same
        # judgement has to be made here, on evidence, and not only up front.
        if record.get("last_turn") is None:
            record["blocked"] = tail_of(logs / f"{tag}-play.log") or "no turn observed"
            record["attempt"] = None
            write_attempt_record(record, diagnostic, tag)
            blocked_streak += 1
            print(f"  NO GAME — {record['blocked']}", flush=True)
            if diagnostic is not None:
                return 3
            if blocked_streak >= len(BLOCKED_BACKOFF_S):
                print(f"{blocked_streak} starts in a row produced no game; stopping. "
                      f"{played}/{args.attempts} attempts were played. "
                      f"NO CONCLUSION IS AVAILABLE FROM THIS BATCH.", flush=True)
                return 3
            time.sleep(BLOCKED_BACKOFF_S[blocked_streak - 1])
            continue

        played += 1
        blocked_streak = 0
        outcomes[str(record.get("reason") or "unknown")] += 1
        record["attempt"] = played
        write_attempt_record(record, diagnostic, tag)

        if difficulty_blocks is not None:
            try:
                settled = difficulty_blocks.settle(tag, run_tag, record)
            except OSError as exc:
                print(f"could not save the verified difficulty slot: {exc}",
                      file=sys.stderr, flush=True)
                return 4
            if not settled:
                print("[difficulty schedule] no matching native result; retrying this slot "
                      "on the next launch", flush=True)

        print(f"  turn={record.get('last_turn')} score={record.get('last_score')} "
              f"rival_best={record.get('rival_best')} cities={record.get('cities')}",
              flush=True)
        if won(record):
            print(f"*** {'Diagnostic won on the saved board' if diagnostic is not None else 'WON on attempt ' + str(played)} ({tag}) ***", flush=True)
            print(batch_composition_line(outcomes), flush=True)
            return 0

    if args.load_save:
        print(f"saved-game diagnostic ended: {dict(outcomes)}; "
              "no fresh-game ladder sample", flush=True)
        return 1
    print(f"no win in {played} attempts played "
          f"({started - played} starts produced no game)", flush=True)
    print(batch_composition_line(outcomes), flush=True)
    return 1


if __name__ == "__main__":
    raise SystemExit(main())
