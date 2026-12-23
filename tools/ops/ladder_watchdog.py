#!/usr/bin/env python3
"""Keep the Civilization VI climb loop running, and running *productively*.

Why this exists
---------------
On 2026-08-17 the climb loop stopped at 05:43Z and nobody noticed for 14.3
hours. The project's first active objective is making a Settler win repeatable
and the only way to move it is to finish games, so every one of those hours was
the top objective starved.

The detector already existed and was correct: `civ6_ladder.py check
--stale-hours 3` printed the right sentence and exited 1 the whole time. It was
wired to nothing. The supervisor was its only caller, so the check died with
the process it was meant to watch.

⚠⚠⚠ THE LOOP CANNOT RUN AS A BARE LaunchAgent ON macOS
------------------------------------------------------
The obvious fix — run `civvis-game-supervisor.sh` under launchd with KeepAlive
— was shipped in #1888 and does not work, and the way it fails is silent enough
to be worth writing down. launchd started the supervisor, the supervisor built
head, launched the climb, and every attempt died at

    NO GAME — PermissionError: cannot install .../Assets/DLC/CivvisControl

Installing the control mod writes inside `Civ6.app`, and macOS attributes that
permission to the RESPONSIBLE process, not the user. Terminal holds the grant
on this host; `launchd` does not, and a LaunchAgent's children inherit
launchd's empty set. Measured both directions on 2026-08-17 with the same three
lines of Python:

    from a Terminal child          → direct write OK
    from a bare LaunchAgent        → PermissionError: Operation not permitted
    from a LaunchAgent that ran
      `open -a Terminal <script>`  → direct write OK

`install.py`'s Finder fallback does not rescue it either: driving Finder is an
Apple Event, and sending one needs an Automation grant that launchd also lacks.

So launchd stays the supervisor — it is the only thing here that survives a
closed session, a logout and a reboot — but it must start the loop THROUGH
Terminal, and this tool is what it runs.

Two failure modes, one keeper
-----------------------------
* **The loop is gone** — crashed, terminal closed, machine rebooted. Start one,
  through Terminal, so it inherits the grants it needs.
* **The loop is alive but not playing** — Civ 6 wedged, a build broke, a game
  hung short of its summary. To the process table that is a healthy job, and
  KeepAlive can never see it. Only the ledger can: *when did we last finish a
  game?* Stop the wedged supervisor and let the next tick start a fresh one.
  A supervisor that started more recently than the staleness limit is not
  wedged yet, whatever the ledger's age: it has not had time to finish a game.

Both rules live in one interval job rather than two, because they are the same
question asked in two directions and splitting them needs an ordering between
jobs that neither can enforce. What matters is that this runs in its OWN
process: it has to be able to outlive the thing it supervises.

Acting, not warning
-------------------
A notification at 03:00 is not a fix. `--cooldown-hours` bounds the acting: a
wedge this cannot clear escalates to one report rather than restarting the loop
every interval until morning. A restart that FAILED is not a restart and does
not start that clock.

Staleness only
--------------
`check` exits nonzero for three different problems with three different
remedies — unrecorded summaries want `sync`, a trailing snapshot wants
`publish`. Restarting the game loop fixes neither, so this reads the staleness
signal specifically, through `civ6_ladder.staleness_problem`, rather than
keying on that exit code.
"""

from __future__ import annotations

import argparse
import json
import os
import time
import signal
import subprocess
import sys
from datetime import datetime, timezone
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))

import civ6_ladder  # noqa: E402
from civ6_control import gamelock, macos_window  # noqa: E402

SUPERVISOR_LABEL = "com.civvis.ladder"
STATE_DEFAULT = Path.home() / ".cache" / "civvis" / "ladder-watchdog.json"
LOG_DEFAULT = Path.home() / "Library" / "Logs" / "civvis-ladder-watchdog.log"
SUPERVISOR_LOCK = Path.home() / ".civvis-game-supervisor.lock"
INTERACTIVE_HOST_LOCK = Path.home() / ".civvis-interactive-host.lock"
SUPERVISOR_SCRIPT = (Path(__file__).resolve().parent
                     / "civvis-ladder-terminal-launcher.sh")
INTENT_ENV = "CIVVIS_OPERATOR_INTENT_FILE"
TERMINAL_STARTER_ENV = "CIVVIS_TERMINAL_STARTER"
TERMINAL_STARTER_DEFAULT = (
    Path.home() / ".config" / "civvis" / "terminal-ladder-start"
)


def configured_terminal_starter() -> Path | None:
    """Return a host-configured background starter path if set or present.

    Matches `civvis-games.sh`: a non-empty `CIVVIS_TERMINAL_STARTER` override
    or an existing `~/.config/civvis/terminal-ladder-start` starts the ladder
    inside an existing Terminal-descended context without opening a new
    Terminal window. A configured starter that is missing or fails reports
    failure rather than falling back to opening a Terminal window.
    """
    override = os.environ.get(TERMINAL_STARTER_ENV, "")
    if override:
        return Path(override)
    if (TERMINAL_STARTER_DEFAULT.exists()
            or TERMINAL_STARTER_DEFAULT.is_symlink()):
        return TERMINAL_STARTER_DEFAULT
    return None


def log(path: Path, message: str) -> None:
    """Append to the log, and echo to a terminal only when there is one.

    ⚠ launchd points this job's StandardOutPath at the same file this writes,
    so an unconditional `print` puts every line in twice. That is what the
    first run of this watchdog produced, and a log that repeats itself is a log
    that makes you doubt the count. `isatty` keeps the echo for an operator
    running it by hand and drops it under launchd, where stdout IS the file.
    """
    line = f"{datetime.now(timezone.utc).isoformat(timespec='seconds')} {message}"
    if sys.stdout.isatty():
        print(line, flush=True)
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        with path.open("a") as handle:
            handle.write(line + "\n")
    except OSError:
        pass


def read_state(path: Path) -> dict:
    try:
        return json.loads(path.read_text())
    except (OSError, json.JSONDecodeError):
        return {}


def write_state(path: Path, state: dict) -> None:
    try:
        path.parent.mkdir(parents=True, exist_ok=True)
        tmp = path.with_suffix(".tmp")
        tmp.write_text(json.dumps(state, indent=2, sort_keys=True) + "\n")
        os.replace(tmp, path)
    except OSError:
        pass


def operator_intent(path: Path) -> str:
    """Return the durable operator intent, preserving the legacy default.

    The game switch records `running` or `stopped` in this file.  A missing
    file predates that switch and therefore retains the watchdog's historical
    running behavior; an empty, unreadable, or unknown value is deliberately
    treated as stopped, because it must never turn an ambiguous instruction
    into a new Terminal-hosted game session.
    """
    try:
        intent = path.read_text().strip()
    except FileNotFoundError:
        return "running"
    except (OSError, UnicodeError):
        return "stopped"
    return intent if intent == "running" else "stopped"


#: How long the newest run may go without writing an event before this tool is
#: willing to call the supervisor wedged. A live turn writes several events and
#: an Online-speed turn takes seconds; fifteen minutes is far beyond any healthy
#: gap and far inside `--stale-hours`.
LIVE_EVENT_QUIET_SECONDS = 900.0


def newest_attempt_activity_s(runs: Path, now: float | None = None) -> float | None:
    """Seconds since the newest run last wrote an event, or None if unreadable.

    ⚠⚠ THE STALENESS SIGNAL CANNOT SEE A GAME IN PROGRESS, AND THAT ALMOST KILLED
    ONE. `civ6_ladder.staleness_problem` asks when a game last *finished*. A
    250-turn game at Online speed takes hours — routinely longer than
    `--stale-hours` — so a perfectly healthy long game is indistinguishable from
    a wedge by that question alone. On 2026-08-28 the first live game in nine
    days reached turn 41 with the keeper counting down a two-hour cooldown, and
    the tick after it expired would have SIGTERMed the supervisor playing it.

    The header of this module already draws the right distinction — "the loop is
    alive but not playing" — it just measured it with the only instrument it
    had. A run that is writing events IS playing, and that is readable directly:
    the newest run directory's `events.jsonl` mtime.
    """
    now = time.time() if now is None else now
    try:
        events = [path for path in runs.glob("*/events.jsonl")]
    except OSError:
        return None
    newest = None
    for path in events:
        try:
            stamp = path.stat().st_mtime
        except OSError:
            continue
        if newest is None or stamp > newest:
            newest = stamp
    return None if newest is None else max(0.0, now - newest)


def hours_since(stamp: str | None, now: datetime) -> float | None:
    if not stamp:
        return None
    try:
        then = datetime.fromisoformat(stamp)
    except ValueError:
        return None
    if then.tzinfo is None:
        then = then.replace(tzinfo=timezone.utc)
    return (now - then).total_seconds() / 3600


def pid_from_lock(lock: Path) -> int | None:
    """A live lock holder, or `None`. A pid file is a claim, never an answer.

    Both the supervisor and its Terminal-host use the same stale-lock pattern:
    an interrupted process can leave a directory behind, and an operating
    system can later reuse that pid. Checking liveness prevents the former; the
    host only uses this as a reason to avoid opening a second Terminal, so a
    rare reused pid fails safely by waiting for the next watchdog pass.
    """
    try:
        pid = int((lock / "pid").read_text().strip())
    except (OSError, ValueError):
        return None
    try:
        os.kill(pid, 0)
    except (ProcessLookupError, PermissionError):
        return None
    return pid


def supervisor_pid(lock: Path | None = None) -> int | None:
    """The live game supervisor's pid, or `None`."""
    return pid_from_lock(lock or SUPERVISOR_LOCK)


def interactive_host_pid(lock: Path | None = None) -> int | None:
    """The live Terminal-host's pid, or `None`."""
    return pid_from_lock(lock or INTERACTIVE_HOST_LOCK)


def supervisor_age_hours(pid: int, runner=None) -> float | None:
    """How long process `pid` has been running, or `None` when `ps` cannot say.

    ⚠ THE LEDGER'S AGE IS NOT THE SUPERVISOR'S. `staleness_problem` asks when a
    game last FINISHED, and on a seat that has been away the answer is weeks:
    live 2026-12-11 the M4 Max came back to Civilization VI after 1379 hours,
    `civvis-games on` started a supervisor at 16:55:41Z, and at 16:56:09Z this
    keeper read "newest recorded attempt is 1379.3h old (limit 3h)", called the
    28-second-old supervisor wedged and stopped it in the middle of its first
    build. A supervisor younger than the limit has not had the limit's worth of
    time to finish a game, so its age is read before it is judged.
    """
    runner = runner or subprocess.run
    try:
        done = runner(["ps", "-o", "etime=", "-p", str(pid)],
                      capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None
    return elapsed_hours(done.stdout or "")


def elapsed_hours(etime: str) -> float | None:
    """`ps -o etime` (`[[dd-]hh:]mm:ss`) as hours; `None` for anything else."""
    days, dash, clock = etime.strip().rpartition("-")
    parts = clock.split(":")
    if not 2 <= len(parts) <= 3 or not all(part.isdigit() for part in parts) \
            or (dash and not days.isdigit()):
        return None
    seconds = 0
    for part in parts:
        seconds = seconds * 60 + int(part)
    return (int(days or 0) * 86400 + seconds) / 3600


def cpu_seconds(clock: str) -> float | None:
    """`ps -o time` (`[dd-][hh:]mm:ss[.ff]`) as seconds; `None` for anything else."""
    days, dash, rest = clock.strip().rpartition("-")
    parts = rest.split(":")
    if not 2 <= len(parts) <= 3 or (dash and not days.isdigit()):
        return None
    seconds = 0.0
    for part in parts:
        try:
            value = float(part)
        except ValueError:
            return None
        if value < 0 or not part[:1].isdigit():
            return None
        seconds = seconds * 60 + value
    return int(days or 0) * 86400 + seconds


#: The file a supervisor keeps in its lock directory while it makes the
#: binaries a launch needs. See "stop request" in `civvis-game-supervisor.sh`.
BOUNDARY_BUILD_MARKER = "boundary-build"

#: Two looks at a build closer together than this say nothing about it.
BUILD_LOOK_SECONDS = 120.0

#: CPU a build must have used between two looks to count as working. A compile
#: sharing eighteen cores with two hundred runnable threads still uses tens of
#: seconds in a ten-minute interval; a hung one uses none.
BUILD_PROGRESS_CPU_SECONDS = 1.0


def boundary_build(supervisor: int, lock: Path | None = None,
                   runner=None) -> tuple[int, float] | None:
    """The build the supervisor is waiting on before it can launch: its
    `cargo` pid and the CPU seconds that process tree has used so far. `None`
    when it is waiting on none, or when `ps` cannot say.

    ⚠⚠ A SUPERVISOR THAT IS COMPILING IS NOT WEDGED, AND STOPPING IT THREW THE
    BUILD AWAY. Live 2026-12-12 this Mac shared its cores with some forty other
    compiles and a boundary build took 193m53s. The supervisor was 3.1 h old,
    the ledger 6.7 h, the newest run quiet, so at 12:56:28Z this keeper called
    pid 17466 wedged and sent SIGTERM. The shell took the signal the moment
    cargo returned, at 13:04:46Z, before it had stamped the binaries; the
    replacement found no build it could vouch for and began the same three
    hours again. With the two-hour cooldown that repeats for as long as a
    build outlasts the limit, and the lane never launches.

    Two things have to be true, and neither is enough alone:

    * the supervisor says it is making a launch's binaries: its lock directory
      holds `boundary-build` naming it. A `cargo build` under the supervisor
      does not say that by itself. The next-head prebuild is one too, it
      compiles beside a game for as long as `main` moves, and counting it
      would shelter a game that has wedged for good;
    * a `cargo build` is running under it. The marker is a claim; the compiler
      is the evidence.

    `build_is_working` then compares the CPU seconds with the last look's. A
    compiler that has used none since is hung, and that is still a wedge.
    """
    marker = (lock or SUPERVISOR_LOCK) / BOUNDARY_BUILD_MARKER
    try:
        if int(marker.read_text().strip()) != supervisor:
            return None
    except (OSError, ValueError):
        return None
    runner = runner or subprocess.run
    try:
        done = runner(["ps", "-axo", "pid=,ppid=,time=,command="],
                      capture_output=True, text=True, timeout=10)
    except (OSError, subprocess.SubprocessError):
        return None
    parent: dict[int, int] = {}
    used: dict[int, float] = {}
    cargo: set[int] = set()
    for line in (done.stdout or "").splitlines():
        fields = line.split(None, 3)
        if len(fields) < 4 or not fields[0].isdigit() or not fields[1].isdigit():
            continue
        seconds = cpu_seconds(fields[2])
        if seconds is None:
            continue
        pid = int(fields[0])
        parent[pid], used[pid] = int(fields[1]), seconds
        argv = fields[3].split()
        if Path(argv[0]).name == "cargo" and argv[1:2] == ["build"]:
            cargo.add(pid)

    def under(pid: int, roots: set[int]) -> bool:
        for _ in range(256):
            if pid in roots:
                return True
            above = parent.get(pid)
            if above is None or above == pid:
                return False
            pid = above
        return False

    builds = {pid for pid in cargo if under(parent[pid], {supervisor})}
    if not builds:
        return None
    return min(builds), sum(used[pid] for pid in parent if under(pid, builds))


def build_is_working(memory: dict, supervisor: int, build: tuple[int, float],
                     now: datetime) -> tuple[bool, str]:
    """Whether the boundary build has used CPU since the last look, and what to
    say about it. Keeps the look in `memory["boundary_build"]` for the next.

    The first look at a build cannot tell, so it is given the benefit: one
    interval. The total can fall as well as rise (a compiler exits and takes
    its seconds with it, the next starts from none), so it is the change that
    is measured, in either direction. A look that finds none is not recorded:
    the build stays measured against the last look that saw it move.
    """
    cargo, used = build
    seen = memory.get("boundary_build")
    earlier = waited = None
    if isinstance(seen, dict) and seen.get("supervisor") == supervisor \
            and seen.get("cargo") == cargo \
            and isinstance(seen.get("cpu_s"), (int, float)):
        waited = hours_since(seen.get("utc"), now)
        if waited is not None:
            earlier = float(seen["cpu_s"])
    look = {"supervisor": supervisor, "cargo": cargo, "cpu_s": used,
            "utc": now.isoformat(timespec="seconds")}
    if earlier is None:
        memory["boundary_build"] = look
        return True, f"{used:.0f} CPU-seconds so far"
    if waited * 3600 < BUILD_LOOK_SECONDS:
        return True, (f"{used:.0f} CPU-seconds so far, last looked at "
                      f"{waited * 3600:.0f}s ago")
    moved = abs(used - earlier)
    if moved >= BUILD_PROGRESS_CPU_SECONDS:
        memory["boundary_build"] = look
        return True, (f"{used:.0f} CPU-seconds so far, {moved:.0f} of them in "
                      f"the {waited * 60:.0f} minutes since the last look")
    return False, (f"no CPU used in the {waited * 60:.0f} minutes since the "
                   f"last look ({used:.0f} CPU-seconds)")


def start_supervisor(script: Path | None = None, runner=None) -> tuple[bool, str]:
    """Start the loop THROUGH Terminal, which is the only context that can play.

    ⚠⚠ NOT `zsh script`, and not a LaunchAgent that runs it directly. Installing
    the control mod writes inside `Civ6.app`, macOS attributes that permission
    to the responsible process, and a LaunchAgent's children inherit launchd's
    empty grant set — every attempt then dies at "cannot install
    .../DLC/CivvisControl" having played no turns. `open -a Terminal` hands the
    script to the one application on this host that holds the grant, and its
    children inherit it. Measured 2026-08-17; see this module's header.

    `open` returns as soon as Terminal has the document, so this reports that
    the loop was ASKED to start. Whether it took the lock is the next tick's
    question, which is the right place for it: that tick re-reads the lock.
    `-g` opens the recovery document without activating Terminal. The process
    retains Terminal's App Management grant.
    """
    if (intent := gamelock.verification_intent_description()) is not None:
        return False, intent
    runner = runner or subprocess.run
    script = script or SUPERVISOR_SCRIPT
    if (starter := configured_terminal_starter()) is not None:
        if not starter.is_file() or not os.access(starter, os.X_OK):
            return False, f"configured terminal starter is not executable: {starter}"
        env = {**os.environ, "CIVVIS_LADDER_KEEP_WINDOW": "1"}
        done = runner([str(starter), str(script)],
                      capture_output=True, text=True, timeout=60, env=env)
        detail = (done.stderr or done.stdout or "").strip()
        return done.returncode == 0, detail or f"exit {done.returncode}"
    command = ["open", "-a", "Terminal"]
    command[1:1] = ["-g"]
    command.append(str(script))
    done = runner(command,
                  capture_output=True, text=True, timeout=60)
    detail = (done.stderr or done.stdout or "").strip()
    return done.returncode == 0, detail or f"exit {done.returncode}"


def stop_supervisor(pid: int, killer=None) -> tuple[bool, str]:
    """Ask a wedged supervisor to stop, so the next tick can start a fresh one.

    SIGTERM only. The supervisor traps it and releases its lock, and its own
    header is emphatic that hard kills wedge the Civilization VI core — the
    remedy would become the fault. A supervisor that ignores TERM is left alone
    and reported; the cooldown keeps that from repeating every interval.
    """
    killer = killer or os.kill
    try:
        killer(pid, signal.SIGTERM)
    except ProcessLookupError:
        return True, "already gone"
    except PermissionError as exc:
        return False, f"not permitted: {exc}"
    return True, f"SIGTERM sent to pid {pid}"


def notify(title: str, message: str, runner=None) -> None:
    runner = runner or subprocess.run
    script = f'display notification {message!r} with title {title!r}'
    try:
        runner(["osascript", "-e", script], capture_output=True, timeout=15)
    except (OSError, subprocess.SubprocessError):
        pass


def stand_down(args: argparse.Namespace, problem: str, standing: str) -> int:
    """Name the cause and touch nothing.

    This does NOT clear the hold. A halt anything can override is not a halt;
    the keeper's job is to name the cause and stand down, so the silence is a
    reported decision rather than an outage nobody attributed.
    """
    log(args.log, f"HELD {problem} — {standing}. A restart cannot act "
                  f"without explicit verification authorization; not starting "
                  f"or stopping anything.")
    return 2


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--stale-hours", type=float, default=3.0,
                        help="ledger age that counts as stopped (default 3)")
    parser.add_argument("--cooldown-hours", type=float, default=2.0,
                        help="minimum hours between two stops of a wedged "
                             "supervisor (default 2)")
    parser.add_argument("--start-cooldown-minutes", type=float, default=15.0,
                        help="minimum minutes between two starts of an absent "
                             "loop (default 15)")
    parser.add_argument("--supervisor", type=Path, default=None,
                        help="the loop to start (default: beside this file)")
    parser.add_argument("--lock", type=Path, default=None,
                        help="the supervisor's lock directory")
    parser.add_argument("--host-lock", type=Path, default=None,
                        help="the interactive host's lock directory")
    parser.add_argument("--runs", type=Path, default=None,
                        help="runs directory the live ledger sits beside")
    parser.add_argument("--intent-file", type=Path, default=None,
                        help="durable running/stopped operator intent file")
    parser.add_argument("--state", type=Path, default=STATE_DEFAULT)
    parser.add_argument("--log", type=Path, default=LOG_DEFAULT)
    parser.add_argument("--dry-run", action="store_true",
                        help="report the decision, change nothing")
    args = parser.parse_args(argv)

    # The halt marker protects a currently stopped lane, but clearing it is not
    # itself permission to run unattended. `civvis-games on` is the only
    # command that records the separate running intent. Check it before reading
    # the ledger or inspecting a supervisor so a stopped lane is completely
    # side-effect free, including no SIGTERM of a process left by an older
    # bypass.
    if (intent := gamelock.verification_intent_description()) is not None:
        return stand_down(args, "verification is not authorized", intent)

    runs = args.runs if args.runs is not None else civ6_ladder.RUNS_DEFAULT
    intent_file = args.intent_file or Path(
        os.environ.get(INTENT_ENV, Path.home() / ".civvis-operator-intent"))
    intent = operator_intent(intent_file)
    if intent != "running":
        log(args.log, "OFF operator intent is stopped; not starting or "
                      "stopping anything")
        return 0
    ledger = runs / "ladder.json"
    now = datetime.now(timezone.utc)
    alive = supervisor_pid(args.lock)

    state = civ6_ladder.load(ledger)
    problem = civ6_ladder.staleness_problem(state, args.stale_hours, now=now)

    if problem is None:
        age = civ6_ladder.newest_attempt_age_hours(state, now=now)
        # Quiet on the healthy path. This runs every few minutes forever, and a
        # log that reports "fine" 400 times a day is a log nobody reads on the
        # morning it says something else.
        if args.dry_run:
            print(f"ladder is current ({age:.1f}h since the newest attempt); "
                  f"supervisor {'pid ' + str(alive) if alive else 'absent'}")
        if alive is None:
            # Fresh ledger, no loop: the last game finished and the supervisor
            # then died. Start one — waiting for the ledger to go stale would
            # throw away the hours between now and the staleness limit.
            #
            # ⚠⚠ ASK THE HOLD HERE TOO. A halt lands on a FRESH ledger, so for
            # the first `--stale-hours` after one it is this arm that runs, not
            # the stale arm below that owns the guard. Unasked, the keeper
            # opened a Terminal host every `--start-cooldown-minutes` that read
            # the halt and exited before playing a turn: nine of them on
            # 2026-08-19 (12:23Z–15:03Z, halt at 12:10:49Z) and two more on
            # 2026-08-20 (13:23Z, 13:43Z, halt at 13:14:12Z), each a window
            # that opened and died on the operator's desktop. The guard belongs
            # to every start, not only to the one that follows a stale ledger.
            standing = gamelock.standing_hold()
            if standing is not None:
                return stand_down(args, "no supervisor is running", standing)
            return start_the_loop(args, now, "no supervisor is running")
        return 0

    # ⚠⚠ A RESTART IS THIS TOOL'S ONLY REMEDY, SO IT MUST FIRST ASK WHETHER THE
    # CAUSE IS ONE A RESTART CAN REACH. A standing hold on the game — an
    # operator halt is the ordinary case, and takes the lock and sleeps — makes
    # the ledger go stale exactly like a wedge does, and no supervisor started
    # against it can ever play a turn. Left unasked, the keeper starts a loop
    # every `--start-cooldown-minutes` for as long as the halt stands, each one
    # refused at the lock, and the log fills with restarts that could not have
    # worked. Observed on this host: a halt taken 2026-08-02 was still in force
    # fifteen days later.
    standing = gamelock.standing_hold()
    if standing is not None:
        return stand_down(args, problem, standing)

    if alive is None:
        return start_the_loop(args, now, problem)

    # Alive, and not playing. KeepAlive can never see this; only the ledger can.
    memory = read_state(args.state)
    if waits_for_unlock(args, memory, now, problem, alive):
        return 1
    since = hours_since(memory.get("last_kick_utc"), now)
    if since is not None and since < args.cooldown_hours:
        log(args.log, f"STALE {problem} — supervisor pid {alive} was restarted "
                      f"{since:.1f}h ago, inside the {args.cooldown_hours:g}h "
                      f"cooldown; leaving it alone")
        return 1

    # ⚠ Nor is one that has not yet had the limit's worth of time to finish a
    # game, however old the ledger is. See `supervisor_age_hours`.
    age = supervisor_age_hours(alive)
    if age is not None and age < args.stale_hours:
        log(args.log, f"STALE {problem} — but supervisor pid {alive} started "
                      f"{age:.1f}h ago, inside the {args.stale_hours:g}h a game "
                      f"is given, so it is not wedged yet; leaving it alone")
        return 1

    # ⚠ A supervisor that is writing turns is not wedged, whatever the ledger
    # says about *finished* games. See `newest_attempt_activity_s`.
    quiet = newest_attempt_activity_s(runs)
    if quiet is not None and quiet <= LIVE_EVENT_QUIET_SECONDS:
        log(args.log, f"STALE {problem} — but the newest run wrote an event "
                      f"{quiet:.0f}s ago, so supervisor pid {alive} is playing, "
                      f"not wedged; leaving it alone")
        return 1

    # ⚠ Nor is one that is compiling the binaries its launch needs. See
    # `boundary_build`. The look is kept so the next tick can tell a compiler
    # at work from one that hangs; keeping it starts no cooldown.
    compiling = boundary_build(alive, args.lock)
    if compiling is not None:
        working, detail = build_is_working(memory, alive, compiling, now)
        if not args.dry_run:
            write_state(args.state, memory)
        if working:
            log(args.log, f"STALE {problem} — but supervisor pid {alive} is "
                          f"compiling its boundary build (cargo pid "
                          f"{compiling[0]}, {detail}), so it is building, not "
                          f"wedged; leaving it alone")
            return 1
        log(args.log, f"  the boundary build (cargo pid {compiling[0]}) is "
                      f"hung: {detail}")

    log(args.log, f"STALE {problem} — supervisor pid {alive} is alive but not "
                  f"finishing games"
                  + (f" and its newest run has been quiet for {quiet:.0f}s"
                     if quiet is not None else ""))
    if args.dry_run:
        log(args.log, f"  DRY RUN — would stop pid {alive}")
        return 1

    ok, detail = stop_supervisor(alive)
    memory["last_problem"] = problem
    record_action(args, memory, now, ok, detail,
                  won=f"stopped the wedged supervisor: {detail}. "
                      f"The next tick starts a fresh one.",
                  lost=f"could not stop pid {alive}: {detail}")
    return 1


def waits_for_unlock(args: argparse.Namespace, memory: dict, now: datetime,
                     problem: str, alive: int) -> bool:
    """Whether the loop is only waiting for a person to unlock the screen.

    ⚠ A LOCKED SCREEN IS A CAUSE NO RESTART REACHES. Every attempt waits at the
    lock and goes on by itself once it opens, so a stop only throws the wait
    away. From 2026-12-17 19:35Z this keeper stopped 16 supervisors in 42 hours,
    reported "stopped the wedged supervisor" each time, and never said that the
    screen was locked.

    A loop freed less than `--stale-hours` ago is not wedged either: it has not
    had the time to finish a game.
    """
    if macos_window.screen_locked():
        stamp = now.isoformat(timespec="seconds")
        since = memory.setdefault("locked_since_utc", stamp)
        memory["locked_seen_utc"] = stamp
        told = hours_since(memory.get("locked_told_utc"), now)
        log(args.log, f"LOCKED {problem} — this Mac's screen has been locked since "
                      f"{since} or longer, and supervisor pid {alive} waits for it. "
                      f"Unlock it: only a person can, and no restart helps")
        if not args.dry_run:
            if told is None or told >= args.cooldown_hours:
                memory["locked_told_utc"] = stamp
                notify("CIVVIS games are waiting", "Unlock this Mac: no game starts while its screen is locked.")
            write_state(args.state, memory)
        return True
    freed = hours_since(memory.get("locked_seen_utc"), now)
    if freed is None:
        return False
    if freed < args.stale_hours:
        log(args.log, f"STALE {problem} — but the screen was locked until {freed:.1f}h ago, inside "
                      f"the {args.stale_hours:g}h a game is given; leaving supervisor pid {alive} alone")
        return True
    for key in ("locked_since_utc", "locked_seen_utc", "locked_told_utc"):
        memory.pop(key, None)
    if not args.dry_run:
        write_state(args.state, memory)
    return False


def start_the_loop(args: argparse.Namespace, now: datetime,
                   reason: str) -> int:
    """No supervisor is running. Start one managed host, through Terminal."""
    memory = read_state(args.state)
    host = interactive_host_pid(args.host_lock)
    if host is not None:
        log(args.log, f"{reason} — interactive host pid {host} is already "
                      "recovering the supervisor; not opening a second Terminal")
        return 1
    # ⚠⚠ A LOOP THAT IS GONE IS NOT A LOOP THAT IS WEDGED, AND THE TWO DO NOT
    # DESERVE THE SAME PATIENCE. Stopping a wedged supervisor is disruptive and
    # may not help, so it waits hours. Starting an absent one is cheap and is
    # the entire point of this tool, so making it wait the same two hours
    # reproduces in miniature the outage the keeper exists to end — the loop
    # dies to a transient (a failed build, an orphaned game holding the lock)
    # and nothing plays until the afternoon. The bound here is only against a
    # crash-loop, and minutes are enough for that.
    since = hours_since(memory.get("last_start_utc"), now)
    if since is not None and since * 60 < args.start_cooldown_minutes:
        log(args.log, f"{reason} — started {since * 60:.0f}m ago and it is gone "
                      f"again, inside the {args.start_cooldown_minutes:g}m "
                      f"start cooldown; not starting another")
        return 1

    starter = configured_terminal_starter()
    if starter is not None:
        log(args.log, f"{reason} — starting the loop via configured background starter {starter}")
        if args.dry_run:
            log(args.log, f"  DRY RUN — would run: {starter} "
                          f"{args.supervisor or SUPERVISOR_SCRIPT}")
            return 1
    else:
        log(args.log, f"{reason} — starting the loop through its managed host in Terminal")
        if args.dry_run:
            log(args.log, f"  DRY RUN — would run: open -g -a Terminal "
                          f"{args.supervisor or SUPERVISOR_SCRIPT}")
            return 1

    ok, detail = start_supervisor(args.supervisor)
    memory["last_problem"] = reason
    won_msg = ("started the loop via background starter"
               if starter is not None
               else "asked Terminal to start the loop")
    record_action(args, memory, now, ok, detail,
                  won=won_msg,
                  lost=f"could not start the loop: {detail}",
                  clock="last_start_utc", counter="starts")
    return 1


def record_action(args: argparse.Namespace, memory: dict, now: datetime,
                  ok: bool, detail: str, *, won: str, lost: str,
                  clock: str = "last_kick_utc",
                  counter: str = "kicks") -> None:
    """Log the outcome and start the cooldown clock only on one that worked.

    ⚠ THE COOLDOWN CLOCK STARTS ON AN ACTION THAT LANDED, NOT ON ONE THAT
    FAILED. It exists so a wedge we cannot clear is not restarted every ten
    minutes until morning, and that reasoning only holds when the remedy
    actually ran. An action that never took effect has changed nothing, so
    parking it for two hours just extends the outage this exists to end.
    Measured on this host at 2026-08-17T20:41:48Z: the first restart failed
    because the job it addressed was not loaded, and the failure took the full
    cooldown with it.
    """
    if ok:
        memory[clock] = now.isoformat(timespec="seconds")
        memory[counter] = int(memory.get(counter, 0)) + 1
        write_state(args.state, memory)
        log(args.log, f"  {won} (action #{memory[counter]})")
        notify("CIVVIS ladder loop", won)
    else:
        memory[f"failed_{clock}"] = now.isoformat(timespec="seconds")
        memory[f"failed_{counter}"] = int(memory.get(f"failed_{counter}", 0)) + 1
        write_state(args.state, memory)
        log(args.log, f"  {lost}")
        notify("CIVVIS ladder loop is stopped",
               f"{lost}. See {args.log}.")


if __name__ == "__main__":
    sys.exit(main())
