"""Run a clean-up tool of this folder on a timer, on the Mac where somebody asked for it.

The job runs the tracked file in the checkout that holds `main`, which the freshness
service keeps current. A private copy does not follow a fix, and a task checkout is
deleted once its pull request merges, so a job is installed from neither.
"""
from __future__ import annotations

import os
import plistlib
import subprocess
import sys
from pathlib import Path
from typing import Callable

Run = Callable[..., subprocess.CompletedProcess]


def launchctl(*args: str) -> subprocess.CompletedProcess:
    return subprocess.run(["launchctl", *args], capture_output=True, text=True, timeout=60)


def branch_of(script: Path) -> str:
    return subprocess.run(["git", "-C", str(script.parent), "symbolic-ref", "--quiet", "--short", "HEAD"],
                          capture_output=True, text=True, timeout=30).stdout.strip()


def definition(label: str, script: Path, seconds: int, log: Path) -> bytes:
    return plistlib.dumps({
        "Label": label,
        "ProgramArguments": ["/usr/bin/python3", str(script)],
        "StartInterval": seconds,
        "RunAtLoad": True,
        "ProcessType": "Background",
        "LowPriorityIO": True,
        "StandardOutPath": str(log),
        "StandardErrorPath": str(log),
    })


def paths(home: Path, label: str):
    name = label.replace("com.civvis.", "civvis-")
    return home / "Library" / "LaunchAgents" / f"{label}.plist", home / "Library" / "Logs" / f"{name}.log"


def install(home: Path, label: str, script: Path, seconds: int, run: Run = launchctl,
            branch: Callable[[Path], str] = branch_of) -> int:
    script = script.resolve()
    if branch(script) != "main":
        print(f"install {label} from the checkout that holds main, not from {script.parent}", file=sys.stderr)
        return 1
    plist, log = paths(home, label)
    for folder in (plist.parent, log.parent):
        folder.mkdir(parents=True, exist_ok=True)
    plist.write_bytes(definition(label, script, seconds, log))
    domain = f"gui/{os.getuid()}"
    run("bootout", f"{domain}/{label}")
    loaded = run("bootstrap", domain, str(plist))
    if loaded.returncode:
        # A job somebody switched off with `launchctl disable` lands here, and stays off.
        print(f"launchd would not load {label}: {loaded.stderr.strip()}", file=sys.stderr)
        return 1
    print(f"{label} runs every {seconds // 3600} h; log: {log}")
    return 0


def uninstall(home: Path, label: str, run: Run = launchctl) -> int:
    run("bootout", f"gui/{os.getuid()}/{label}")
    paths(home, label)[0].unlink(missing_ok=True)
    print(f"{label} is gone")
    return 0
