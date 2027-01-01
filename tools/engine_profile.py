#!/usr/bin/env python3
"""The browser's engine is compiled from a record of real games.

The compiler decides which calls to open up in place and which code to keep
small without knowing what a game runs. Told how often each branch of the
engine was taken, it does both better: the same turn takes the engine 7% less
time, and the module is 13% smaller
(docs/VIEWER_SMOOTHNESS.md, "The engine is compiled from a record of games").

    engine_profile.py make --tree DIR --out FILE -- <engine build command...>
    engine_profile.py advice FILE

`make` compiles the engine with a counter on every branch, plays two watched
games in Node on the world the site opens on, reads the counters out of the
engine's memory and writes them as the profile `rustc -Cprofile-use` takes.
Beside it goes FILE.json: the compiler it was made with and what it was made
from. `beta/publish.sh --make-engine-profile FILE` calls it, on the tree and
with the command a lane's engine is built with.

`advice` prints what to add to that command to build from the profile, one
argument a line, and nothing at all when there is no profile or it was made
by another compiler (its functions have other names there, so it would say
nothing about any of them). An engine is always built.

A PROFILE CHANGES NO GAME. It says how often, never what: a function it
knows nothing about, or that has changed since, is compiled as it always was,
and without what the others gain. Names change more than functions do: each
counts the `impl` blocks above it in its file. So engine-profile-auto-2h makes
a profile every two hours.

HOW THE COUNTERS ARE READ. The compiler's own runtime writes a file when the
program ends. There is none for a browser's engine (no files, no end), so
`make` leaves it out (`-Zno-profiler-runtime`), adds a function to its copy of
the engine that says where the counters lie, and copies them out itself.
"""

from __future__ import annotations

import argparse
import hashlib
import json
import os
import re
import shutil
import struct
import subprocess
import sys
import tempfile
import zlib
from pathlib import Path
from typing import Iterable

PLAYER = Path(__file__).with_name("engine_profile_play.mjs")

#: Where Cargo reads the compiler's flags, one from the next by a 0x1f.
FLAGS = "CARGO_ENCODED_RUSTFLAGS"

#: The games a profile is made of. None of them is one the measurements in
#: docs/VIEWER_SMOOTHNESS.md were taken on. They are played to their end: what
#: only runs in the last turns, the longest ones, was not in a record of the
#: first 165 and was compiled as code that no game reaches.
SEEDS = (7701, 7702)
TURNS = 250

#: Added to the build that counts, for every crate. The sizes of copies are not
#: recorded: that needs the runtime that is left out.
COUNTING = ("-Cprofile-generate", "-Zno-profiler-runtime", "-Cllvm-args=-disable-vp=true")

#: Added to the build that is published, after `-Cprofile-use`. With a
#: profile, LLVM weighs the time a hot call would save against its code,
#: whatever the size, and counts the time eight times over: functions of 220
#: to 300 KB, and 6 to 10% more work for the browser's own compiler. Counted
#: once, the engine is faster and smaller. The third says that the sizes of
#: copies were not recorded, or each of 1,400 functions is warned about.
#: The last two move the blocks a game hardly ever reached out of the functions
#: it runs, into functions of their own: a browser compiles a hot function whole,
#: the parts that do not run included. A block that shares more values with the
#: rest than LLVM's 4 stayed where it was; up to 24 may be handed over. With
#: them go lower inline limits (`beta/publish.sh`, `inline_limits`).
GUIDED = ("-Cllvm-args=-inline-savings-multiplier=1", "-Cllvm-args=-inline-savings-profitable-multiplier=1",
          "-Cllvm-args=-disable-vp=true", "-Cllvm-args=-hot-cold-split=true",
          "-Cllvm-args=-hotcoldsplit-max-params=24")

#: Said by the engine that counts: where the counters, the functions they
#: belong to and the names begin and end. Only ever added to a copy.
HOOK = """
mod engine_profile_hook {
    #[no_mangle]
    pub static __llvm_profile_runtime: i32 = 0;
    extern "C" {
        static __start___llvm_prf_cnts: u8;
        static __stop___llvm_prf_cnts: u8;
        static __start___llvm_prf_data: u8;
        static __stop___llvm_prf_data: u8;
        static __start___llvm_prf_names: u8;
        static __stop___llvm_prf_names: u8;
    }
    #[no_mangle]
    pub extern "C" fn civvis_counts(which: u32) -> usize {
        (match which {
            0 => &raw const __start___llvm_prf_cnts,
            1 => &raw const __stop___llvm_prf_cnts,
            2 => &raw const __start___llvm_prf_data,
            3 => &raw const __stop___llvm_prf_data,
            4 => &raw const __start___llvm_prf_names,
            _ => &raw const __stop___llvm_prf_names,
        }) as usize
    }
}
"""


class Refused(Exception):
    """Why there is no profile, in a sentence."""


def compiler() -> str:
    """The compiler, in its own words: release, commit, host and LLVM."""
    return subprocess.run([os.environ.get("RUSTC") or "rustc", "-vV"], check=True, capture_output=True, text=True).stdout


def profdata_tool() -> str:
    """`llvm-profdata`, from the compiler's own `llvm-tools` component: a
    newer LLVM's profile is not readable by an older one's tool."""
    rustc = os.environ.get("RUSTC") or "rustc"
    root = subprocess.run([rustc, "--print", "sysroot"], check=True, capture_output=True, text=True).stdout.strip()
    host = next(line.split()[1] for line in compiler().splitlines() if line.startswith("host:"))
    tool = Path(root) / "lib" / "rustlib" / host / "bin" / "llvm-profdata"
    if not tool.is_file():
        raise Refused("llvm-profdata is not installed: rustup component add llvm-tools")
    return str(tool)


def uleb(data: bytes, at: int) -> tuple[int, int]:
    value = shift = 0
    while True:
        byte = data[at]
        at += 1
        value |= (byte & 127) << shift
        shift += 7
        if byte < 128:
            return value, at


def function_names(data: bytes) -> list[str]:
    """The names section: runs of names, each run's length as it is and
    packed (0 for not packed), then the run."""
    names: list[str] = []
    at = 0
    while at < len(data):
        plain, at = uleb(data, at)
        packed, at = uleb(data, at)
        if not plain:
            continue                       # the zeros between two runs
        run = data[at:at + (packed or plain)]
        at += packed or plain
        names += (zlib.decompress(run) if packed else run).decode().split("\1")
    return names


def read_counts(dump: bytes) -> dict[tuple[str, int], tuple[int, ...]]:
    """What one game's engine counted: a function, by its name and the hash
    of its shape, and how often each of its branches was taken."""
    line = dump.index(b"\n")
    counts_at, counts_end, data_at, data_end, names_at, names_end = json.loads(dump[:line])
    body = dump[line + 1:]
    counts = body[:counts_end - counts_at]
    data = body[len(counts):len(counts) + data_end - data_at]
    names = body[len(counts) + len(data):]
    if len(names) != names_end - names_at:
        raise Refused("the game's file is cut short")
    by_hash = {int.from_bytes(hashlib.md5(name.encode()).digest()[:8], "little"): name for name in function_names(names)}
    # A function's record begins with the hash of its name, the hash of its
    # shape and how far on its counters are. What follows, and so how long a
    # record is, is LLVM's business: 48 bytes in 22, 56 in 23. The length is
    # the one at which every record begins with a name's hash and there is one
    # for every name.
    size = next((size for size in range(24, 129, 8) if not len(data) % size and len(data) // size >= len(by_hash) > 0
                 and all(struct.unpack_from("<Q", data, at)[0] in by_hash for at in range(0, len(data), size))), None)
    if size is None:
        raise Refused("the functions are not laid out as this script reads them (another LLVM?)")
    records = [struct.unpack_from("<QQi", data, at) for at in range(0, len(data), size)]
    starts = [data_at + place * size + ahead - counts_at for place, (_, _, ahead) in enumerate(records)]
    # The counters fill their section, one function's after another's.
    ends = dict(zip(sorted(starts), [*sorted(starts)[1:], len(counts)]))
    if len(ends) != len(starts) or min(ends) != 0 or any(start % 8 or end <= start for start, end in ends.items()):
        raise Refused("the counters are not laid out as this script reads them (another LLVM?)")
    return {(by_hash[name], shape): struct.unpack_from(f"<{(ends[start] - start) // 8}Q", counts, start)
            for (name, shape, _), start in zip(records, starts)}


def as_text(games: list[dict[tuple[str, int], tuple[int, ...]]]) -> str:
    """The games' counts together, as `llvm-profdata` reads them."""
    total: dict[tuple[str, int], tuple[int, ...]] = {}
    for game in games:
        for key, counts in game.items():
            before = total.get(key)
            total[key] = tuple(map(sum, zip(before, counts))) if before else counts
    out = ["# IR level Instrumentation Flag", ":ir"]
    for (name, shape), counts in sorted(total.items()):
        out += [name, "# Func Hash:", str(shape), "# Num Counters:", str(len(counts)), "# Counter Values:",
                *map(str, counts), ""]
    return "\n".join(out) + "\n"


def crates(tree: Path) -> list[str]:
    """Every crate an engine may be made of, as the compiler names it."""
    lock = (tree / "Cargo.lock").read_text(encoding="utf-8")
    return sorted({name.replace("-", "_") for name in re.findall(r'^name = "([^"]+)"$', lock, re.MULTILINE)})


def with_flags(env: dict, words: Iterable[str]) -> dict:
    """The environment with these words for the compiler added: Cargo gives
    them to every crate of the engine, and to nothing that runs while it is
    built. Words after a command's `--` reach only the last crate."""
    before = env.get(FLAGS)
    return {**env, FLAGS: "\x1f".join([*(before.split("\x1f") if before else []), *words])}


def count(tree: Path, command: list[str], target: Path) -> Path:
    """Compile the engine that counts, from the tree with the hook in it."""
    source = tree / "src" / "wasm.rs"
    before = source.read_bytes()
    # The engine's crates are let use the unstable option by name (and `___`,
    # as which Cargo asks the compiler about itself). A bare 1 would also tell
    # the build scripts that try the compiler that it is a nightly one, and
    # they would compile other code.
    env = with_flags({**os.environ, "RUSTC_BOOTSTRAP": ",".join(["___", *crates(tree)]), "CARGO_TARGET_DIR": str(target)},
                     COUNTING)
    try:
        source.write_bytes(before + HOOK.encode())
        subprocess.run(command, cwd=tree, env=env, stdout=sys.stderr, check=True)
    finally:
        source.write_bytes(before)
    return target / "wasm32-unknown-unknown" / "release" / "civvis.wasm"


def make(tree: Path, out: Path, command: list[str], seeds: list[int], turns: int) -> dict:
    tool = profdata_tool()
    if shutil.which("node") is None:
        raise Refused("node is not installed: the games are played in it")
    with tempfile.TemporaryDirectory(prefix="civvis-engine-profile-") as name:
        scratch = Path(name)
        base = Path(os.environ.get("CARGO_TARGET_DIR") or tree / "target")
        engine = count(tree, command, base / "engine-profile")
        plays = [(scratch / f"{seed}.counts", subprocess.Popen(
            ["node", str(PLAYER), str(engine), str(seed), str(turns), str(scratch / f"{seed}.counts")], stdout=sys.stderr))
            for seed in seeds]
        if any([play.wait() for _, play in plays]):
            raise Refused("a game did not finish")
        games = [read_counts(path.read_bytes()) for path, _ in plays]
        text = scratch / "profile.proftext"
        text.write_text(as_text(games), encoding="utf-8")
        out.parent.mkdir(parents=True, exist_ok=True)
        subprocess.run([tool, "merge", "-o", str(out), str(text)], check=True, stdout=sys.stderr)
    ran = {key for game in games for key, counts in game.items() if any(counts)}
    commit = subprocess.run(["git", "-C", str(tree), "rev-parse", "HEAD"], capture_output=True, text=True).stdout.strip()
    about = {"compiler": compiler(), "commit": commit, "seeds": seeds, "turns": turns,
             "functions": len(set().union(*games)), "ran": len(ran)}
    Path(f"{out}.json").write_text(json.dumps(about, indent=1) + "\n", encoding="utf-8")
    return about


def advice(profile: Path) -> tuple[list[str], str]:
    """What to add to the build, and a sentence for the log."""
    try:
        about = json.loads(Path(f"{profile}.json").read_text(encoding="utf-8"))
        made_with, size = about["compiler"], profile.stat().st_size
    except (OSError, ValueError, KeyError, TypeError):
        return [], "no engine profile: the engine is compiled without one"
    if made_with != compiler() or not size:
        return [], "the engine profile was made by another compiler: the engine is compiled without one"
    return ([f"-Cprofile-use={profile.resolve()}", *GUIDED],
            f"compiled from a record of {len(about['seeds'])} games of {about['commit'][:9]} ({about['ran']:,} functions ran)")


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n")[0])
    does = parser.add_subparsers(dest="does", required=True)
    making = does.add_parser("make", help="count two games and write the profile")
    making.add_argument("--tree", type=Path, required=True, help="a copy of the source, which is written to and put back")
    making.add_argument("--out", type=Path, required=True)
    making.add_argument("--seeds", default=",".join(map(str, SEEDS)))
    making.add_argument("--turns", type=int, default=TURNS)
    making.add_argument("command", nargs=argparse.REMAINDER, help="-- and the engine's build command")
    saying = does.add_parser("advice", help="print what to add to the build command")
    saying.add_argument("profile", type=Path)
    args = parser.parse_args(argv)
    if args.does == "advice":
        words, said = advice(args.profile)
        print(f"   {said}", file=sys.stderr)
        print("".join(f"{word}\n" for word in words), end="")
        return 0
    command = args.command[1:] if args.command[:1] == ["--"] else args.command
    if not command:
        parser.error("no build command after --")
    try:
        about = make(args.tree, args.out.absolute(), command, [int(seed) for seed in args.seeds.split(",")], args.turns)
    except (Refused, subprocess.CalledProcessError) as error:
        print(f"no engine profile: {error}", file=sys.stderr)
        return 1
    print(f"{args.out}: {about['ran']:,} of {about['functions']:,} functions ran")
    return 0


if __name__ == "__main__":
    sys.exit(main())
