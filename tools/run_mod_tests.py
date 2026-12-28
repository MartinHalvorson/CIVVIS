#!/usr/bin/env python3
"""Run every control-mod test in its own Lua 5.1 interpreter.

CI reads the failing filenames from one annotation. Keep printing in discovery
order and finish the other tests even if an earlier interpreter failed.
"""

from __future__ import annotations

import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import BinaryIO

from ci_gate import MOD_TESTS_FAILED


def run_test(path: Path) -> subprocess.CompletedProcess[bytes]:
    return subprocess.run(["lua5.1", str(path)], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


def run(tests: list[Path], out: BinaryIO, jobs: int) -> int:
    if not tests:
        out.write(b"no mod tests discovered - the glob or the naming moved\n")
        return 1

    failed = []
    with ThreadPoolExecutor(max_workers=jobs) as pool:
        for path, result in zip(tests, pool.map(run_test, tests), strict=True):
            out.write(f"== {path}\n".encode())
            out.write(result.stdout)
            if result.stdout and not result.stdout.endswith(b"\n"):
                out.write(b"\n")
            if result.returncode:
                failed.append(path.name)
    if failed:
        out.write(f"::error title={MOD_TESTS_FAILED}::{' '.join(failed)}\n".encode())
        return 1
    return 0


if __name__ == "__main__":
    paths = [Path(name) for name in sys.argv[1:]]
    raise SystemExit(run(paths, sys.stdout.buffer, min(4, os.cpu_count() or 1)))
