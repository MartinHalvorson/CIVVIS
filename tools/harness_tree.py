#!/usr/bin/env python3
"""The local harness's private library sources and Cargo workspace wrapper.

Cargo still owns the real manifest, test working directory and target. Only
the test build of src/lib.rs reads the selected sources. rustc records those
paths in its dependency file, so changing the selection rebuilds the harness
and repeating it can reuse it. Report errors and file!() as src/... as usual.
"""
from __future__ import annotations

import os
import shutil
import sys
from contextlib import contextmanager
from pathlib import Path


@contextmanager
def locked(target: Path):
    """Keep the same selection through both Cargo calls on this checkout."""
    import fcntl

    target.mkdir(parents=True, exist_ok=True)
    with (target / "selection.lock").open("ab") as lock:
        fcntl.flock(lock, fcntl.LOCK_EX)
        yield target / "selection"


def discard(path: Path) -> None:
    if path.is_symlink() or path.is_file():
        path.unlink()
    elif path.is_dir():
        shutil.rmtree(path)


def prepare(root: Path, tree: Path, rewritten: dict[Path, bytes]) -> None:
    """Synchronize the private src, including removed files and uncommitted
    edits. Compare bytes, even for files with the same length and timestamp.
    Never put back an old timestamp on a file with different contents.
    """
    def visit(folder: Path, copy: Path) -> None:
        if copy.is_symlink() or copy.is_file():
            copy.unlink()
        copy.mkdir(exist_ok=True)
        stale = {p.name for p in copy.iterdir()}
        for original in folder.iterdir():
            name = original.name
            if folder == root and name in (".git", "target"):
                continue
            dest = copy / name
            stale.discard(name)
            if (folder == root and name != "src") or (original.is_symlink() and original not in rewritten):
                # Relative include_str! and include_bytes! paths out of src
                # must still read the checkout's own data, site and tools.
                if not dest.is_symlink() or os.readlink(dest) != str(original):
                    discard(dest)
                    dest.symlink_to(original)
            elif original.is_dir():
                visit(original, dest)
            else:
                body = rewritten.get(original)
                if body is None:
                    body = original.read_bytes()
                if not dest.is_symlink() and dest.is_file() and dest.read_bytes() == body:
                    continue
                discard(dest)
                dest.write_bytes(body)
        for name in stale:
            discard(copy / name)

    visit(root, tree)


def compiler(args: list[str], tree: Path) -> list[str]:
    if "--test" not in args or "--crate-name" not in args or args[args.index("--crate-name") + 1] != "civvis":
        return args
    entry = Path("src/lib.rs")
    sources = tree / "src"
    command = args.copy()
    for i, arg in enumerate(command):
        if arg in (str(entry), str(entry.absolute())):
            command[i] = str(sources / "lib.rs")
            return command + ["--remap-path-prefix", f"{sources}=src"]
    raise SystemExit("harness_share: could not find the library source in the compiler command")


if __name__ == "__main__":
    command = compiler(sys.argv[1:], Path(os.environ["CARGO_TARGET_DIR"]) / "selection")
    os.execvp(command[0], command)
