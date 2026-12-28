"""Identify shared game and strategy sources even when the gene menu is unchanged.

A local planner build hashes its actual compiler inputs. For a browser that
reports a source commit, read the corresponding blobs from the local clone.
Use the committed sources before the website drops code for disabled genes.
No checkout, network request or execution of that revision is needed.
"""
from __future__ import annotations

import hashlib
import io
import os
from pathlib import Path
import re
import subprocess
import sys

import civ6_embedded_orders as worker

ROOT = worker.ROOT
MANIFESTS = ("Cargo.toml", "Cargo.lock", "build.rs")
TABLES = re.compile(r"data/(?:[^/]+\.(?:json|txt)|evolved/best\.json)")


def shared(path: str) -> bool:
    """Exclude the host adapter, programs and presentation. Keep the whole AI and game library."""
    if path.startswith(("src/bin/", "src/mirror/")) or path in ("src/main.rs", "src/mirror.rs"):
        return False
    if path.startswith("mods/"):
        parts = path.split("/")
        return len(parts) == 3 and parts[1] in worker.RULE_OVERLAYS and parts[2].endswith(".json")
    if path.startswith(("src/", "crates/")):
        # The Premier roster and expanded leaders are embedded inside the rules crate.
        return "/target/" not in path and (
            path.endswith((".rs", "/Cargo.toml")) or (path.startswith("crates/") and path.endswith(".json"))
        )
    return path in MANIFESTS or TABLES.fullmatch(path) is not None


def fingerprint(items) -> str:
    digest = hashlib.sha256()
    roster = False
    for name, body in items:
        roster |= name == "src/strategies.rs"
        data = body.replace(b"\r\n", b"\n")
        digest.update(name.encode("utf-8") + b"\0" + hashlib.sha256(data).digest())
    if not roster:
        raise ValueError("no CIVVIS deployment roster among the policy sources")
    return digest.hexdigest()


def local() -> str:
    return fingerprint((name, (ROOT / name).read_bytes()) for name in sorted(worker.inputs()) if shared(name))


def revision(commit: str, root: Path = ROOT) -> str:
    if not re.fullmatch("[0-9a-f]{40}", commit):
        raise ValueError("expected the full browser source commit")

    def git(*args, data=None):
        return subprocess.run(["git", *args], input=data, cwd=root, check=True,
                              env=dict(os.environ, GIT_NO_LAZY_FETCH="1"), stdout=subprocess.PIPE).stdout

    tree = git("ls-tree", "-rz", commit, "--", *MANIFESTS, "src", "crates", "data", "mods")
    paths = {}
    for entry in tree.split(b"\0"):
        if not entry:
            continue
        info, name = entry.split(b"\t", 1)
        path = name.decode("utf-8")
        if shared(path):
            _, kind, oid = info.split()
            if kind != b"blob":
                raise ValueError(f"expected a regular file at {path}")
            paths[path] = oid
    names = sorted(paths)
    batch = b"".join(paths[name] + b"\n" for name in names)
    blobs = io.BytesIO(git("cat-file", "--batch", data=batch))

    def contents():
        for name in names:
            oid, kind, length = blobs.readline().split()
            body = blobs.read(int(length))
            if (oid != paths[name] or kind != b"blob" or len(body) != int(length)
                    or blobs.read(1) != b"\n"):
                raise ValueError(f"missing source blob for {name}")
            yield name, body

    return fingerprint(contents())


if __name__ == "__main__":
    print(revision(sys.argv[1]) if len(sys.argv) == 2 else local())
