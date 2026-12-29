"""Disposable numbered homes for Workshop tests sharing the macOS Civ VI lab."""
from __future__ import annotations

import contextlib
from dataclasses import dataclass
import os
from pathlib import Path
import secrets
import shutil
import sys
from typing import BinaryIO

import civ6_lab as lab


@dataclass(frozen=True)
class Slot:
    number: int
    root: Path
    lock: BinaryIO

    def owned(self) -> bool:
        try:
            return (not self.lock.closed and self.root.resolve() == self.root
                    and os.path.samestat((self.root / "lock").lstat(), os.fstat(self.lock.fileno())))
        except OSError:
            return False

    def check(self, root: Path, *, fresh: bool = False) -> None:
        if root != self.root or not self.owned():
            raise RuntimeError("lost the trial's lab home")
        if fresh and any(p.name != "lock" for p in root.iterdir()):
            raise RuntimeError("expected a fresh lab home")


@contextlib.contextmanager
def reserve():
    """Never reclaim an old home. The regular lab's claim_home can kill a leftover game."""
    import fcntl

    homes = lab.LAB / "homes"
    if homes.resolve() != homes:
        raise RuntimeError("shared trials require an absolute lab path without links")
    homes.mkdir(parents=True, exist_ok=True)
    active = lab.open_games().values()
    for _ in range(32):
        number = 1_000_000_000 + secrets.randbelow(900_000_000)
        if number in active:
            continue
        root = homes / str(number)
        try:
            root.mkdir(mode=0o700)
        except FileExistsError:
            continue
        with (root / "lock").open("xb") as lock:
            fcntl.flock(lock, fcntl.LOCK_EX | fcntl.LOCK_NB)
            slot = Slot(number, root, lock)
            try:
                yield slot
            finally:
                if number not in lab.open_games().values() and slot.owned():
                    shutil.rmtree(root)
                else:
                    print(f"kept lab home {number}: still active or lock changed", file=sys.stderr)
        return
    raise RuntimeError("could not reserve a fresh lab home")


class SharedHomes:
    """Keep the opening game's home locked until the last reload has finished."""

    def __init__(self, logs: Path, stack: contextlib.ExitStack):
        self.logs = logs
        self.stack = stack
        self.first: Slot | None = None

    def new(self) -> Slot:
        slot = self.stack.enter_context(reserve())
        if self.first is None:
            self.first = slot
        return slot

    def opening(self) -> Path:
        if self.first is None or not self.first.owned():
            raise RuntimeError("lost the opening game's home")
        return self.first.root
