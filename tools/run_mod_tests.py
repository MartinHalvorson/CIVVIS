#!/usr/bin/env python3
"""Run every control-mod test in its own Lua 5.1 interpreter.

CI reads the failing filenames from one annotation. Keep printing in discovery
order and finish the other tests even if an earlier interpreter failed.
"""

from __future__ import annotations

import argparse
import os
import subprocess
import sys
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from typing import BinaryIO

from ci_gate import MOD_TESTS_FAILED
from civ6_embedded_orders import lua_command


def run_test(path: Path) -> subprocess.CompletedProcess[bytes]:
    # The Lua fixtures find their siblings by splitting arg[0] at '/'.
    return subprocess.run([lua_command(), path.as_posix()], stdout=subprocess.PIPE, stderr=subprocess.STDOUT)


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


def main(argv: list[str], out: BinaryIO) -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--jobs", type=int, choices=range(1, 5), default=min(4, os.cpu_count() or 1),
                        help="maximum simultaneous Lua interpreters (use 1 on low-memory hosts)")
    parser.add_argument("tests", type=Path, nargs="*")
    args = parser.parse_args(argv)
    return run(args.tests, out, args.jobs)


if __name__ == "__main__":
    raise SystemExit(main(sys.argv[1:], sys.stdout.buffer))
