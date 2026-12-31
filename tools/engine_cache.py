#!/usr/bin/env python3
"""A revision's browser engine is built once, and taken from where it was kept after that.

`beta/publish.sh --commit <rev>` compiles the engine of one revision to
WebAssembly, and the job that publishes civvis.ai does that for two revisions
every half hour: the head of `main`, and the promoted revision, which changes
four times a day. The promoted revision's engine was therefore compiled again
on every run, 385 s of a 1,200 s job, to produce the bytes the run before
produced: three runs of 2026-12-14 built it from 671c8bdd3 on three machines
and the three modules are one file (sha256 06eda5e3474c4cfb...). The script
has counted on that since the build stopped carrying the hour, because the
engine's address on the site is made of its bytes.

This runs the build when it has to and keeps what it made:

    engine_cache.py --tree <dir> --commit <sha> --cache <dir> --built <file> [--advice=<word> ...] -- <build command...>

It prints the engine to use, on a line of its own on standard output: the
kept one when this build was made before, and otherwise `--built`, after
running the command in `--tree` (the command's own output goes to standard
error, so a log shows it as it always did).

WHAT MAKES TWO BUILDS THE SAME BUILD. A kept engine is named by a key, and
the key is everything the compiler is given:

  - the revision, and every difference between the tree and that revision:
    the publish compiles a copy in which the genes no browser seat can turn
    on read as `false` (`tools/wasm_gene_prune.py`), and those edits are
    read off the tree itself, so a change to that tool is a different key
    without anyone remembering to say so;
  - the compiler: all of `rustc -vV`, and `cargo -V`;
  - the command, word for word;
  - the environment a build reads (`BUILD_ENV`, `BUILD_ENV_PREFIXES`).

Where the build's output is put is not part of it: the three runs above
compiled in three different temporary directories.

And `--advice` is not: flags the compiler is given besides when the command is
run. They are how the publish hands over a record of which code a game runs
(`tools/engine_profile.py`), which lays the same program out better and
changes nothing it does. A new record is made every day. Were it part of the
key, an engine that was tested on /test would be built again, into other
bytes, by the promotion that puts it on the front page.

It never guesses. With no way to read any one of those (no git, no rustc, a
tree that is not at the revision named) there is no key, the command runs,
and nothing is kept. A kept file that is not a WebAssembly module is not
taken.
"""

from __future__ import annotations

import argparse
import hashlib
import os
import shutil
import subprocess
import sys
from pathlib import Path

from engine_profile import with_flags

#: Part of every key. Raise it when what a key is made of changes, so that no
#: engine kept under the old meaning is taken under the new.
KEY_VERSION = "1"

#: What a build reads of its environment, by name: what the engine is stamped
#: with (`src/` reads these four at compile time), and what changes how
#: cargo and rustc compile.
BUILD_ENV = (
    "CIVVIS_COMMIT", "CIVVIS_COMMIT_TIME", "CIVVIS_BUILT_AT", "CIVVIS_RELEASE",
    "RUSTFLAGS", "CARGO_ENCODED_RUSTFLAGS", "RUSTC", "RUSTC_WRAPPER", "RUSTC_WORKSPACE_WRAPPER",
    "RUSTC_BOOTSTRAP", "RUSTUP_TOOLCHAIN", "CARGO_INCREMENTAL",
)

#: And by the start of its name: a profile's settings, the build's, a
#: target's flags and linker.
BUILD_ENV_PREFIXES = ("CARGO_PROFILE_", "CARGO_BUILD_", "CARGO_TARGET_")

#: Names those prefixes take in that say where the output goes or how many
#: compile at once, and not what is compiled.
NOT_OF_THE_BUILD = ("CARGO_TARGET_DIR", "CARGO_BUILD_TARGET_DIR", "CARGO_BUILD_JOBS")

#: The first bytes of every WebAssembly module.
WASM_MAGIC = b"\0asm"


def said(argv: list[str], cwd: Path | None = None, env: dict | None = None) -> bytes | None:
    """What a command prints, or None when it cannot be run or fails."""
    try:
        ran = subprocess.run(argv, cwd=cwd, env=env, stdout=subprocess.PIPE, stderr=subprocess.DEVNULL,
                             check=False, timeout=120)
    except (OSError, subprocess.TimeoutExpired):
        return None
    return ran.stdout if ran.returncode == 0 else None


def tree_edits(tree: Path, commit: str) -> bytes | None:
    """Every difference between the tree and the revision it is said to be
    at, as one digest: the changes to files git tracks, and each file it
    does not (ignored files are no part of a fresh worktree, and a build's
    own output is ignored). None when the tree is not at that revision or
    cannot be read."""
    env = {**os.environ, "GIT_OPTIONAL_LOCKS": "0"}
    head = said(["git", "-C", str(tree), "rev-parse", "--verify", "HEAD^{commit}"], env=env)
    if head is None or head.decode().strip() != commit:
        return None
    diff = said(["git", "-C", str(tree), "diff", "HEAD", "--binary", "--no-ext-diff", "--no-textconv",
                 "--no-color", "--full-index"], env=env)
    others = said(["git", "-C", str(tree), "ls-files", "-z", "--others", "--exclude-standard"], env=env)
    if diff is None or others is None:
        return None
    digest = hashlib.sha256()
    digest.update(len(diff).to_bytes(8, "big") + diff)
    for name in sorted(n for n in others.split(b"\0") if n):
        try:
            content = (tree / os.fsdecode(name)).read_bytes()
        except OSError:
            return None
        digest.update(len(name).to_bytes(8, "big") + name + len(content).to_bytes(8, "big") + content)
    return digest.hexdigest().encode()


def toolchain(env: dict) -> bytes | None:
    """The compiler a build would use, in its own words: `rustc -vV` names
    the release, the commit it was built from, the host and LLVM."""
    rustc = said([env.get("RUSTC") or "rustc", "-vV"], env=env)
    cargo = said(["cargo", "-V"], env=env)
    if not rustc or not cargo:
        return None
    return rustc + b"\0" + cargo


def build_env(env: dict) -> list[tuple[str, str]]:
    """The part of an environment a build reads, in order of name."""
    return sorted(
        (name, value) for name, value in env.items()
        if name not in NOT_OF_THE_BUILD and (name in BUILD_ENV or name.startswith(BUILD_ENV_PREFIXES))
    )


def build_key(tree: Path, commit: str, command: list[str], env: dict) -> str | None:
    """The name a build's engine is kept under, or None when any part of what
    the compiler is given cannot be read."""
    if not commit or not command:
        return None
    edits = tree_edits(tree, commit)
    tools = toolchain(env) if edits is not None else None
    if edits is None or tools is None:
        return None
    digest = hashlib.sha256()
    parts = [b"engine cache " + KEY_VERSION.encode(), commit.encode(), edits, tools,
             b"\0".join(word.encode() for word in command),
             b"\0".join(f"{name}={value}".encode() for name, value in build_env(env))]
    for part in parts:
        digest.update(len(part).to_bytes(8, "big") + part)
    return digest.hexdigest()


def is_engine(path: Path) -> bool:
    """Whether a file is a WebAssembly module, as far as its first bytes say."""
    try:
        with path.open("rb") as handle:
            return handle.read(len(WASM_MAGIC)) == WASM_MAGIC
    except OSError:
        return False


def note(text: str) -> None:
    print(text, file=sys.stderr, flush=True)


def engine(tree: Path, commit: str, cache: Path, built: Path, command: list[str], env: dict,
           advice: list[str] | None = None) -> tuple[int, Path | None]:
    """Take the kept engine of this build, or run the command and keep what
    it made. `(exit status, the engine to use)`."""
    key = build_key(tree, commit, command, env)
    kept = cache / f"{key}.wasm" if key else None
    if kept is not None and is_engine(kept):
        note(f"   the engine of {commit[:9]} was built before: taken from {kept.name}, not built again")
        return 0, kept
    if key is None:
        note("   what the compiler is given could not all be read: building, and keeping nothing")
    try:
        ran = subprocess.run(command, cwd=tree, env=with_flags(env, advice) if advice else env,
                             stdout=sys.stderr, check=False)
    except OSError as error:
        note(f"the build could not be run: {error}")
        return 127, None
    if ran.returncode:
        return ran.returncode, None
    if not is_engine(built):
        note(f"the build produced no WebAssembly module at {built}")
        return 1, None
    if kept is not None:
        try:
            cache.mkdir(parents=True, exist_ok=True)
            part = kept.with_name(kept.name + f".part{os.getpid()}")
            shutil.copyfile(built, part)
            os.replace(part, kept)
            note(f"   kept as {kept.name} for the next publish of {commit[:9]}")
        except OSError as error:
            # Not keeping it costs the next run a build and this one nothing.
            note(f"   the engine could not be kept ({error}); the build stands")
    return 0, built


def post_key(raw_wasm: Path, hints_script: Path | None, env: dict, checks_script: Path | None = None) -> str | None:
    """Deterministic cache key for the post-processed engine bundle
    (`civvis.wasm` after tools/engine_checks.mjs + wasm-opt + branch hints, `functions.map`,
    `civvis.wasm.br`, `civvis.wasm.gz`)."""
    if not is_engine(raw_wasm):
        return None
    digest = hashlib.sha256()
    digest.update(b"engine post cache " + KEY_VERSION.encode() + b"\0")
    try:
        with raw_wasm.open("rb") as handle:
            for chunk in iter(lambda: handle.read(1 << 20), b""):
                digest.update(chunk)
    except OSError:
        return None
    wasm_opt_ver = said(["wasm-opt", "--version"], env=env) or b"none"
    hints_on = env.get("CIVVIS_ENGINE_HINTS", "1")
    checks_on = env.get("CIVVIS_ENGINE_CHECKS", "1")
    node_ver = (said(["node", "-v"], env=env) or b"none") if hints_on != "0" or checks_on != "0" else b"off"
    hints_bytes = b""
    if hints_on != "0" and hints_script and hints_script.is_file():
        try:
            hints_bytes = hints_script.read_bytes()
        except OSError:
            return None
    checks_bytes = b""
    if checks_on != "0" and checks_script and checks_script.is_file():
        try:
            checks_bytes = checks_script.read_bytes()
        except OSError:
            return None
    brotli_ver = said(["brotli", "--version"], env=env) or b"none"
    gzip_ver = said(["gzip", "--version"], env=env) or b"none"
    for part in (wasm_opt_ver, hints_on.encode(), node_ver, hints_bytes, checks_on.encode(), checks_bytes,
                 brotli_ver, gzip_ver):
        digest.update(len(part).to_bytes(8, "big") + part)
    return digest.hexdigest()


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    parser.add_argument("--post-key", type=Path, help="print the post-process cache key for this raw wasm module")
    parser.add_argument("--hints-script", type=Path, help="path to tools/engine_hints.mjs for --post-key")
    parser.add_argument("--tree", type=Path, help="the tree the command compiles, at --commit")
    parser.add_argument("--commit", help="the revision the tree is at, in full")
    parser.add_argument("--cache", type=Path, help="where engines are kept")
    parser.add_argument("--built", type=Path, help="the file the command writes the engine to")
    parser.add_argument("--advice", action="append", default=[],
                        help="a word added to the command when it runs, and no part of what the engine is kept under")
    parser.add_argument("command", nargs=argparse.REMAINDER, help="-- and the build command")
    args = parser.parse_args(argv)
    if args.post_key is not None:
        hints_script = args.hints_script or Path(__file__).resolve().with_name("engine_hints.mjs")
        checks_script = Path(__file__).resolve().with_name("engine_checks.mjs")
        key = post_key(args.post_key, hints_script, dict(os.environ), checks_script)
        if key is None:
            return 1
        print(key)
        return 0
    if not (args.tree and args.commit and args.cache and args.built):
        parser.error("--tree, --commit, --cache, and --built are required")
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("no build command after --")
    status, found = engine(args.tree, args.commit, args.cache, args.built, command, dict(os.environ), args.advice)
    if found is not None:
        print(found)
    return status


if __name__ == "__main__":
    sys.exit(main())
