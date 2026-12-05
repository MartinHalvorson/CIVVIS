#!/usr/bin/env python3
"""Recognize live Terminal ladder build/setup work between Civ VI processes."""

import argparse
from dataclasses import dataclass
import os
from pathlib import Path
import stat
import subprocess
import tempfile


LEGACY_GATE = '''  [[ -r $INTENT && "$(<$INTENT)" == running* ]]
}'''
TERMINAL_GATE = '''  [[ -r $INTENT ]] || return 1
  local intent="$(<$INTENT)"
  [[ $intent == running* ]] && return 0
  [[ $intent == terminal && -r $HANDOFF_PROBE ]] || return 1
  /usr/bin/python3 "$HANDOFF_PROBE" --intent-file "$INTENT"
}'''
GUARD_PROBE = 'HANDOFF_PROBE="${0:A:h}/civvis-terminal-handoff"\n'


@dataclass(frozen=True)
class Process:
    parent: int
    state: str
    argv: tuple[str, ...]

    @property
    def alive(self):
        return bool(self.state and self.state[0] not in "TtZX")


def parse_processes(text):
    processes = {}
    for line in text.splitlines():
        fields = line.split(maxsplit=3)
        if len(fields) != 4 or not fields[0].isdigit() or not fields[1].isdigit():
            continue
        processes[int(fields[0])] = Process(int(fields[1]), fields[2], tuple(fields[3].split()))
    return processes


def role(proc):
    if not proc.argv:
        return None
    executable = Path(proc.argv[0]).name
    options = proc.argv[1:]
    if executable in ("sh", "zsh", "bash"):
        if "-c" not in options:
            script = next((arg for arg in options if not arg.startswith("-")), "")
            if Path(script).name == "civvis-game-supervisor.sh":
                return "supervisor"
    if executable.lower().startswith("python"):
        script = next((arg for arg in options if not arg.startswith("-")), "")
        if not {"-c", "-m"}.intersection(options) and Path(script).name in (
            "civ6_civvis_climb.py", "civ6_play.py"
        ):
            return "setup"
    if executable == "cargo" and options[:1] == ("build",) and "--release" in options:
        binaries = {name for flag, name in zip(options, options[1:]) if flag == "--bin"}
        if {"civvis", "civvis_orders"}.issubset(binaries):
            return "build"
    return None


def terminal_handoff_phase(owner, processes):
    """Return the live handoff role, never an inference from intent or a PID alone."""
    root = processes.get(owner)
    if owner < 2 or not root or not root.alive or role(root) != "supervisor":
        return None
    children = {}
    for pid, process in processes.items():
        if process.alive:
            children.setdefault(process.parent, []).append(pid)
    seen, queue = {owner}, list(children.get(owner, ()))
    while queue:
        pid = queue.pop()
        if pid in seen:
            continue
        seen.add(pid)
        phase = role(processes[pid])
        if phase in ("build", "setup"):
            return phase
        queue.extend(children.get(pid, ()))
    return None


def current_phase(intent_file, owner_file):
    try:
        with intent_file.open(encoding="ascii") as source:
            if source.read(32).strip() != "terminal":
                return None
        with owner_file.open(encoding="ascii") as source:
            recorded = source.read(32).strip()
        if not recorded.isascii() or not recorded.isdecimal() or not 1 < int(recorded):
            return None
        procs = subprocess.run(["/bin/ps", "-axo", "pid=,ppid=,stat=,args="],
                               check=True, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                               text=True, errors="replace", timeout=1.5).stdout
    except (OSError, ValueError, subprocess.SubprocessError):
        return None
    return terminal_handoff_phase(int(recorded), parse_processes(procs))


def atomic_write(path, data, mode):
    scratch = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, delete=False) as stream:
            scratch = Path(stream.name)
            stream.write(data)
            os.fchmod(stream.fileno(), mode)
            stream.flush()
            os.fsync(stream.fileno())
        scratch.replace(path)
    finally:
        if scratch is not None:
            scratch.unlink(missing_ok=True)


def install_guard_probe(guard, helper_bytes):
    """Adapt the installed v4 guard without changing thresholds or its launch job."""
    probe = guard.with_name("civvis-terminal-handoff")
    backup = guard.with_name(guard.name + ".before-terminal-handoff")
    if any(p.is_symlink() for p in (guard, probe, backup)):
        raise ValueError("the guard, probe and backup must be ordinary files")
    original = guard.read_text(encoding="utf-8")
    installed = GUARD_PROBE in original and TERMINAL_GATE in original
    if not installed and (original.count("lane_live() {\n") != 1 or original.count(LEGACY_GATE) != 1):
        raise ValueError("the guard has a different lane check; no files were modified")
    if probe.exists() and probe.read_bytes() != helper_bytes:
        raise ValueError("the sibling probe already exists with different contents")
    if installed and probe.is_file():
        return False
    mode = stat.S_IMODE(guard.stat().st_mode)
    if not installed:
        if backup.exists() and backup.read_text(encoding="utf-8") != original:
            raise ValueError("the guard backup already exists with different contents")
        if not backup.exists():
            atomic_write(backup, original.encode("utf-8"), mode)
    if not probe.is_file():
        atomic_write(probe, helper_bytes, 0o755)
    if not installed:
        patched = original.replace("lane_live() {\n", GUARD_PROBE + "lane_live() {\n", 1)
        patched = patched.replace(LEGACY_GATE, TERMINAL_GATE, 1)
        atomic_write(guard, patched.encode("utf-8"), mode)
    return True


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--intent-file", type=Path, default=Path.home() / ".civvis-operator-intent")
    parser.add_argument("--owner-file", type=Path,
                        default=Path.home() / ".civvis-game-supervisor.lock/pid")
    parser.add_argument("--print-phase", action="store_true")
    parser.add_argument("--install-into", type=Path, metavar="GUARD",
                        help="patch a local v4 guard and save a backup; does not restart it")
    args = parser.parse_args()
    if args.install_into is not None:
        try:
            modified = install_guard_probe(args.install_into, Path(__file__).read_bytes())
        except (OSError, ValueError) as error:
            parser.exit(1, f"{error}\n")
        print("guard updated; restart it gracefully to load the new check" if modified
              else "guard already updated")
        return 0
    phase = current_phase(args.intent_file, args.owner_file)
    if args.print_phase and phase:
        print(phase)
    return 0 if phase else 1


if __name__ == "__main__":
    raise SystemExit(main())
