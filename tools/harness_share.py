#!/usr/bin/env python3
"""Build and run some of the library's unit tests: a share, the files you
name, or the files your branch changed.

    python3 tools/harness_share.py --changed
    python3 tools/harness_share.py --only src/game/city/tests.rs
    python3 tools/harness_share.py --only src/ai/advanced/tests/settling_tests.rs src/game/victory_conditions.rs
    python3 tools/harness_share.py --only src/game/city -- cargo test --profile ci --locked --lib founding
    python3 tools/harness_share.py --undo
    python3 tools/harness_share.py 2/3 -- cargo test --profile ci --locked --lib --no-fail-fast

The last form is the gate's: on a pull request its unit-test jobs run one
share each. The
others are for your own machine, while you work.

ON YOUR OWN MACHINE: THE TESTS OF THE FILES YOU NAME. `cargo test` builds
every unit test of the library into one binary before it runs the one you
asked for: seven to ten minutes from nothing on a gate runner, and one
compiler process of 10.6 GB, which a 16 GB machine cannot hold beside much
else. `--only` builds the tests of the files and directories you name, and
no other. Measured on one gate runner, each from nothing (#7734):

    only the tests of                           tests   build   compiler's memory
    src/rules/tests.rs                             27    44 s    3.6 GB
    src/mapgen/                                   146    52 s    3.8 GB
    src/game/victory_conditions.rs                109    78 s    4.3 GB
    src/ai/advanced/tests/settling_tests.rs        78   141 s    5.5 GB
    src/server/tests.rs                           292   160 s    5.9 GB
    src/game/                                   1,485   203 s    6.6 GB
    every test                                 11,198   442 s   10.6 GB

What sets the cost is how much of the library the tests you kept reach. On
a 16 GB laptop (an M4 MacBook Air) the first of those rows was 34 s and
3.7 GB, from nothing, with cargo found in `~/.cargo/bin` because the shell's
path did not have it. The build directory comes to about half a gigabyte
then, and grows as it is used (1.8 GB after two files' tests in two
settings); it is safe to delete.

* A path means what it names, from the repository's root: a file is that
  file, a directory is every file under it. The tests of `src/game/city.rs`
  are mostly in `src/game/city/`: name both to have both.
* With no command after `--`, the command is the gate's:
  `cargo test --profile ci --locked --lib --no-fail-fast`. Give your own to
  add a test filter or `--nocapture`.
* The build settings are a pull request's in the gate where you have not set
  them: `CARGO_PROFILE_CI_LTO=off`, `CARGO_PROFILE_CI_OPT_LEVEL=1` with a
  short list of LLVM's passes, and `--cap-lints allow` added to `RUSTFLAGS`
  (a helper that only a switched-off test calls is unused in this build;
  `cargo check --all-targets` is where warnings are read).
* `--only src` is every test, with the same settings: 11,673 tests built from
  nothing in 674 s of processor time, where a plain `cargo test --profile ci
  --lib` took 1,853 (mbp-m5-pro-64, 2026-12-27). Running them took 291 s.
* The gate runs every test whatever you ran, so a pull request's checklist
  asks for `--changed` and not for the whole suite.

THE TESTS OF WHAT YOUR BRANCH CHANGED. `--changed` is `--only` with the
paths worked out for you: every file of the library that differs from where
the branch left `origin/main` (committed or not, and new files git does not
ignore), and the small test modules beside each of them:

    src/game/city.rs changed    also builds, where each holds 1 to 100 tests
    the module's directory      src/game/city/
    its tests by name           src/game/city_tests.rs
    its directory's tests       src/game/tests.rs and src/game/tests/
    a struct field changed      small fixtures constructing it in the module
                                and in sibling *_tests.rs below src/

Skip the directory's own tests at the crate root, where `src/tests.rs`
runs whole games. The limit keeps a change to `src/ai/advanced.rs` from
pulling in every test of the AI.

AND THE TESTS THAT READ WHAT YOUR BRANCH CHANGED OUTSIDE THE LIBRARY. A
change to the site's script touches no file of the library, and the library
has tests of it all the same: `src/server/tests.rs` and `src/obs/tests.rs`
take the site's files in whole (`include_str!`) and hold their text to
things. So `--changed` also builds every file of the library that reads a
file the branch changed anywhere else in the tree: one it takes in with
`include_str!` or `include_bytes!`, or names by its path from the root in a
string. On 2026-12-15 three pull requests that changed only the site each
failed the gate on a test like that (#7918, #7949, #7959), ten minutes after
the push, and to `--changed` each was "no file of the library differs:
there is nothing to build". The second went on to turn `main` red for
thirty-nine minutes. With a line changed in `web/assets/app_setup.js` it is
`src/server.rs`, which takes that file in, and the 385 tests beside it; for
each of the three pull requests it is 562 to 609 tests, the ones that failed
among them.

It is the tests you wrote and the ones nearest your change, in a build of a
minute or two. From 12-09 to 12-15 the gate failed on a unit test 70 times,
in 52 pull requests. Counted on today's tree, in 42 of the 70 a failing
test was one this would have built (in 39, one in a file the pull request
itself changed), and it would have built a median of 68 tests, 354 or fewer
nine times in ten. In 9 of the 70 it would have found nothing to build. What
it does not reach is mostly two kinds: a change to the gene list failing
some gene's own tests, and a change of play failing the whole-game pins of
`src/tests.rs`. Those the gate finds, as it runs everything. (Every module
beside a changed file, however large, would have reached 57 of the 70, and
built 2,965 tests or more one time in four: by then a push is as quick.)

After a first build, the next is short, because on your own machine the
`ci` profile builds incrementally. On a 16 GB laptop, the tests of
`src/ai/advanced/tests/settling_tests.rs`: 96 s and 5.7 GB from nothing,
26 s after a changed line in the test file, 52 s after one in a source file
it reaches, 8 s with nothing changed (the floor: cargo looks at every
rewritten file again). The tests of `src/rules/tests.rs`: 7 s, 12 s and 6 s.
More codegen units (256) changed none of these. And `--changed` itself, from
nothing, with a line changed in `src/game/victory_conditions.rs` and in
`src/rules/tests.rs`: 136 tests, 56 s, 5.1 GB.

LIGHT SETTINGS. Those figures are at opt-level 3. Since 2026-12-25 `--only`
and `--changed` build at 1, with a short list of LLVM's passes, where the
compiler takes it (it is asked first). On one runner, the tool used as on
one's own machine, both settings twice in turn (#9588), seconds from the
command to its end:

    the tests of                                    before       now
    settling_tests.rs   from nothing               149, 146   115, 114
                        after a changed test        43, 41     24, 22
                        after a changed function    33, 34     25, 24
    game/city/tests.rs  from nothing                37, 37     25, 25
                        after a changed test        20, 19     16, 16
                        after a changed function    28, 27     21, 22

The tests take 1.4 s where they took 1.1. For a test that plays long games,
or to time something, set `CARGO_PROFILE_CI_OPT_LEVEL=3`: a level of your
own is kept, and the list goes only with the tool's.

ON YOUR OWN MACHINE the build lives in `target/harness-share`. An ordinary
`cargo test` must never mistake a focused test binary for the whole suite.

* By default `--changed` and `--only` on macOS and Linux give the compiler a
  private copy of the library under that directory. Editors and ordinary
  Cargo builds keep seeing the full sources. The next focused build writes
  just the files whose contents differ, even when the selection changes.
  Two focused builds of the same checkout take turns using this copy.
* A custom command, a configured workspace compiler wrapper, the gate's
  shares and machines without POSIX file locking use the original build
  path. It rewrites tests in place for the build and puts them back with
  their timestamps. If it is killed outright, `--undo` turns the tool's
  `#[cfg(any())]` lines back into `#[test]`.
* If you edit the library during a private build, your changes stay in
  place and the tool stops before running the old tests. An in-place
  build checks the files it rewrites.

THE GATE'S SHARES. Why: the library's unit tests are one binary, built by one compiler process,
and that build was the longest thing in the gate and the largest: eight to
ten minutes on a hosted runner and 10.6 GB of the runner's 15.6 GB on
2026-12-15, the memory growing by about 0.2 GB a day with the crate (46
readings over 33 hours of `main`). A few weeks on, the compiler would have
been killed on every pull request at once.

A test harness is compiled like a program: what no test reaches is not
compiled at all. So a build that holds fewer tests is a smaller build.
Measured on one runner, the same commit, one build after another:

    tests in the build    build    compiler's memory
    all 11,198            442 s    10.6 GB
    every second          352 s     8.3 GB    (the other half: 371 s)
    every third           284 s     7.6 GB
    none                   43 s     3.3 GB

and on a second, slower runner, each share built and run by the steps below:
the halves 373 and 386 s to build and 57 and 76 s to run, the thirds 334 to
337 s and 39 to 53 s. Both ways of cutting ran 11,113 passing tests and 64
ignored ones between their shares, as the one binary does, and every second
build found the first one fresh (`Finished` in 0.02 s).

TWO SHARES. FOUR WERE TRIED FOR AN HOUR ON 2026-12-24 AND TAKEN BACK (#9311).
These jobs do decide what a pull request with Rust waits for: they ended last
in 13 of 15 runs. Four of them, each a run of neighbouring tests, took the
gate from a median 553 s to 468 while runners were free. But they held runners
for 1,500 to 1,600 s a run where two hold them for 1,000, the account runs
forty jobs at a time, and that day a job waited more than a minute for a
runner in 14 hours of 24: then every pull request pays for them, those without
Rust too. What helps in every hour is a build that costs less. Of ways to cut,
on one runner each from nothing (#9287, #9321): every third test and halves
of neighbours save nothing over every second (348, 365 and 376 s against
352), quarters of neighbours save a fifth to a third of a job, and the
engine's own tests alone still compile the AI (7.1 GB). The number is the `N`
the workflow's jobs give this tool.

`main` HAS NO SHARES. Nobody waits for its run, and its jobs are most of the
queue when runners are short, so what counts there is what a run costs: every
test in one build took 713 and 720 s on the runner where the two shares took
517 s each (#9388, 2026-12-24), at 10.2 GB of its 15.6.

HOW. Every `#[test]` of the library stands alone on its line
(`tools/test_harness_share.py` holds the tree to that). The tests are
numbered in the order of their files and lines, and share `k` of `n` keeps
the tests whose number leaves `k - 1` when divided by `n`: neighbours go to
different shares, so each share is the same mix of quick and slow tests and
of every module. In every other test's place the line becomes
`#[cfg(any())]`, a condition that is never true: the compiler reads the
function and drops it. Same number of lines, so a failure still names the
line the test is on. Nothing else changes: every helper is still there for
the tests that stay.

Then, in order:

1. the command is run with `--no-run` added: the build;
2. every file is put back byte for byte, with the times it had. The tests
   that read the sources as they run (there are some) read what is
   committed, and cargo, which decides by those times whether to build
   again, finds its build fresh;
3. the command is run as given: it runs what step 1 built.

A step of the same job that runs after this one and builds the same target
with the same settings (the sampled `cargo nextest` run on `main`) finds that
build fresh too, and runs this share's tests.

WHAT HOLDS IT.

* Each test is in exactly one share, by arithmetic, and
  `tools/test_harness_share.py` checks it on the tree itself: for two, three
  and four shares, every `#[test]` line is kept by one and only one.
* After the run this tool counts. A binary that ran fewer than `LEAST_RUN`
  of the tests its share kept fails the step, passed or not (a few tests
  are compiled only under a feature or a target, so the two numbers are not
  equal). One that ran more was built whole after all (a cargo that no longer
  goes by file times would do that): every test ran, so the verdict stands,
  and a warning says the job is no longer saving anything. (With `--only`
  the numbers are said and nothing is made of them: a filter of yours may
  have run a few of what was built.)
* The sources are put back whatever happens to the build: it failing, the
  command not existing, the job being cancelled. A tree that already holds
  a `#[cfg(any())]` line is refused before anything is touched (`--undo`
  mends it), and the same test file fails on any such line in the tree, so a
  share cannot be committed by accident.
* Warnings are not this build's to report. Helpers that only another share's
  tests use are unused here, so the jobs build with `--cap-lints allow`;
  `rust-warnings` checks the whole crate, every test in it, and fails on any.

IF A SHARE DOES NOT COMPILE AND THE WHOLE CRATE DOES. A function marked
`#[test]` that another function calls can be in another share than its
caller. None is today. Give the shared part a function of its own and have
both tests call it.
"""

from __future__ import annotations

import os
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time
from dataclasses import dataclass, field
from pathlib import Path
from typing import BinaryIO, Callable, Iterator, Sequence

REPO = Path(__file__).resolve().parent.parent

#: The attribute that makes a function a test, when it is all its line holds.
TEST = b"#[test]"
#: What a test that is not in the build gets in its place: a condition that
#: is never true, so the compiler reads the function and drops it.
NOT_THIS_SHARE = b"#[cfg(any())]"
#: The least part of the tests a share kept that its binary may run. Not one:
#: on 2026-12-15, 13 of the library's 11,194 tests were compiled only under a
#: feature or a target the gate's build does not have.
LEAST_RUN = 0.95
#: A line of the test harness's own report, colours or not.
RESULT = re.compile(
    rb"test result: .*?(\d+) passed; (\d+) failed; (\d+) ignored; (\d+) measured"
)
#: The passes of LLVM a build at opt-level 1 runs, in place of all of that
#: level's: inlining, and the cleaning after it. The gate's list, which
#: `tools/rustc_threads.sh` explains and a test holds this one to. Both are
#: stable options, and neither has a space in it, which RUSTFLAGS could not say.
SHORT_LIST = ("-Cno-prepopulate-passes",
              "-Cpasses=cgscc(devirt<1>(inline,function(sroa,early-cse,simplifycfg,"
              "instcombine<no-verify-fixpoint>))),globaldce")
#: What `--only` runs when it is given no command: the gate's.
THE_GATES_COMMAND = ("cargo", "test", "--profile", "ci", "--locked", "--lib", "--no-fail-fast")
#: Where a run that is not on a gate runner builds, under the repository's
#: root, and where nothing else does (the module's account says why).
OWN_TARGET = Path("target") / "harness-share"
#: The most tests a module beside a changed file may hold for `--changed` to
#: build it too. Beside `src/ai/advanced.rs` is every test of the AI.
NEARBY_MOST = 100
#: Where a branch left main, in the order tried: a clone made by the
#: collaboration tool has the first.
MAINS = ("origin/main", "main")

#: Which tests of a file stay in the build: asked once for each file, with
#: the file and the number of tests in the files before it, and answers for
#: each test of the file by its place in the file, counted from nought.
Choice = Callable[[Path, int], Callable[[int], bool]]


class Refused(Exception):
    """The tree or the request is not one this tool will work on."""


class Stopped(BaseException):
    """The process was told to end: put the sources back, then end."""


def library_sources(root: Path) -> list[Path]:
    """Every Rust file the library's harness can be built from, in the one
    order every share counts in. `src/main.rs` and `src/bin` are the
    binaries, whose own tests other jobs build."""
    src = root / "src"
    return sorted(path for path in src.rglob("*.rs")
                  if path.relative_to(src).parts[0] not in ("bin", "main.rs"))


def is_test(line: bytes) -> bool:
    return line.strip() == TEST


def markers(data: bytes, marker: bytes) -> Iterator[int]:
    """Offsets where the marker is the only non-whitespace on its line."""
    start = 0
    while (at := data.find(marker, start)) >= 0:
        left = data.rfind(b"\n", 0, at) + 1
        right = data.find(b"\n", at)
        if right < 0:
            right = len(data)
        if data[left:right].strip() == marker:
            yield at
        start = right + 1


def switch(data: bytes, old: bytes, new: bytes,
           keeps: Callable[[int], bool]) -> tuple[bytes, int, int]:
    """Replace whole-line markers in one pass, preserving every other byte."""
    parts = []
    start = seen = kept = 0
    for at in markers(data, old):
        if keeps(seen):
            kept += 1
        else:
            parts.append(data[start:at])
            parts.append(new)
            start = at + len(old)
        seen += 1
    if not parts:
        return data, seen, kept
    parts.append(data[start:])
    return b"".join(parts), seen, kept


def switch_off(data: bytes, keeps: Callable[[int], bool]) -> tuple[bytes, int, int]:
    """Return the chosen bytes, number of tests and number kept."""
    return switch(data, TEST, NOT_THIS_SHARE, keeps)


def switch_on(data: bytes) -> tuple[bytes, int]:
    """Restore the original markers, even on an unterminated last line."""
    restored, found, _ = switch(data, NOT_THIS_SHARE, TEST, lambda _: False)
    return restored, found


def split(data: bytes, before: int, which: int, of: int) -> tuple[bytes, int, int]:
    """`data` as share `which` of `of` builds it, when `before` tests precede
    this file. Returns the bytes, how many tests the file holds and how many
    of them this share keeps."""
    return switch_off(data, lambda number: (before + number) % of == which - 1)


def a_share(which: int, of: int) -> Choice:
    """Every `of`th test, starting at the `which`th, counted across files."""
    return lambda path, before: lambda number: (before + number) % of == which - 1


def the_files(root: Path, named: Sequence[str]) -> Choice:
    """The tests of the files and directories `named`, by their paths from
    `root`: a file is that file, a directory is every file under it."""
    src = root / "src"
    files: set[Path] = set()
    directories: list[Path] = []
    for name in named:
        path = Path(os.path.abspath(root / name))
        if not path.exists():
            raise Refused(f"there is no {name} (paths are given from the repository's root)")
        try:
            inside = path.relative_to(src).parts
        except ValueError:
            raise Refused(f"{name} is not under src/: this tool builds the library's "
                          "unit tests and nothing else") from None
        if inside[:1] in (("bin",), ("main.rs",)):
            raise Refused(f"{name} belongs to one of the binaries, whose tests are a "
                          "build of their own: `cargo test --profile ci --locked --bin NAME`")
        if path.is_dir():
            directories.append(path)
        else:
            files.add(path)

    def chosen(path: Path, _before: int) -> Callable[[int], bool]:
        kept = path in files or any(directory in path.parents for directory in directories)
        return lambda _number: kept

    return chosen


def git(root: Path, *arguments: str) -> str:
    try:
        done = subprocess.run(["git", "-C", str(root), *arguments], capture_output=True, text=True)
    except FileNotFoundError:
        raise Refused("--changed asks git what changed, and there is no git to run") from None
    if done.returncode:
        raise Refused(f"`git {' '.join(arguments)}` failed: {done.stderr.strip()[:300]}")
    return done.stdout


def what_changed(root: Path) -> tuple[str, list[Path], list[str]]:
    """Read the library and outside changes in the same two Git passes.
    Count both sides of a rename across the src boundary. Deleted files
    outside src still matter to their readers inside the library.
    """
    for main in MAINS:
        try:
            base = git(root, "merge-base", main, "HEAD").strip()
            break
        except Refused:
            continue
    else:
        raise Refused(f"--changed needs a git checkout with {' or '.join(MAINS)} in it, to "
                      "know what this branch changed; name the files with --only")
    names = set(git(root, "diff", "--name-only", "--no-renames", "-z", base).split("\0"))
    names |= set(git(root, "ls-files", "--others", "--exclude-standard", "-z").split("\0"))
    library = set(library_sources(root))
    inside = sorted(root / name for name in names if name and root / name in library)
    outside = sorted(name for name in names if name and not name.startswith("src/"))
    return base, inside, outside


#: What is between two double quotes on one line of Rust.
QUOTED = re.compile(rb'"([^"\\\n]+)"')
#: `[package]` `name = "..."` inside a workspace member's `Cargo.toml`.
PACKAGE_NAME = re.compile(r'^\s*name\s*=\s*"([^"]+)"', re.MULTILINE)


def workspace_crates(root: Path) -> list[tuple[str, Path]]:
    """Every workspace member crate under `crates/*/Cargo.toml`, sorted by path."""
    crates_dir = root / "crates"
    if not crates_dir.is_dir():
        return []
    found: list[tuple[str, Path]] = []
    for manifest in sorted(crates_dir.glob("*/Cargo.toml")):
        text = manifest.read_text(encoding="utf-8", errors="replace")
        package_section = text.split("[dependencies]", 1)[0].split("[dev-dependencies]", 1)[0]
        matched = PACKAGE_NAME.search(package_section)
        if matched:
            found.append((matched.group(1), manifest.parent))
    return found


def _files_reading(root: Path, paths: Sequence[Path], outside: Sequence[str],
                   but: Sequence[Path] = ()) -> dict[Path, list[str]]:
    last = {name: name.rsplit("/", 1)[-1].encode() for name in outside}
    if not last:
        return {}
    endings = tuple(set(last.values()))
    found: dict[Path, list[str]] = {}
    for path in paths:
        if path in but:
            continue
        data = path.read_bytes()
        if not any(ending in data for ending in endings):
            continue
        said: set[str] = set()
        for quoted in QUOTED.findall(data):
            if not quoted.endswith(endings):
                continue
            text = quoted.decode("utf-8", "replace")
            said.add(text.lstrip("/"))
            beside_it = os.path.normpath(os.path.join(path.parent, text))
            said.add(os.path.relpath(beside_it, root).replace(os.sep, "/"))
        read = [name for name in outside if name in said]
        if read:
            found[path] = read
    return found


def reading(root: Path, outside: Sequence[str], but: Sequence[Path] = ()) -> dict[Path, list[str]]:
    """The library's files that read one of `outside` (files of the tree by
    their paths from the root), each with the ones it reads; `but` are left
    out. A file reads another when a string in it is that file's path: from
    the directory the Rust file is in, which is how `include_str!` and
    `include_bytes!` name a file, or from the root (with or without a
    leading `/`), which is how a test that opens a file names it.

    A file that is gone still counts: what took it in no longer builds, and
    that is worth a minute to learn."""
    return _files_reading(root, library_sources(root), outside, but=but)


def changed_workspace_crates(root: Path, outside: Sequence[str]) -> list[tuple[str, list[str]]]:
    """Workspace crates under `crates/` whose own files changed, or whose
    Rust sources read a file changed outside `src/` (such as `data/*.json`,
    `mods/`, `web/`, or `beta/`)."""
    selected: list[tuple[str, list[str]]] = []
    for pkg, crate_dir in workspace_crates(root):
        prefix = crate_dir.relative_to(root).as_posix() + "/"
        own_changed = [name for name in outside if name.startswith(prefix)]
        other_outside = [name for name in outside if not name.startswith(prefix)]
        sources = sorted(
            path for sub in ("src", "tests") if (crate_dir / sub).is_dir()
            for path in (crate_dir / sub).rglob("*.rs")
        )
        read_map = _files_reading(root, sources, other_outside)
        read_outside = sorted({name for names in read_map.values() for name in names})
        reasons = own_changed + read_outside
        if reasons:
            selected.append((pkg, reasons))
    return selected


def with_their_tests(readers: Sequence[Path]) -> list[Path]:
    """Each file that reads, and where its tests are when they are not in
    it: the module's directory and its tests by name. No hundred here. What
    holds a file's text to something is the tests of the file that takes it
    in, however many they are: beside `src/server.rs`, which takes in the
    site's script, are the 385 that read it."""
    found: list[Path] = []
    for path in readers:
        for candidate in (path, path.with_suffix(""), path.with_name(path.stem + "_tests.rs")):
            if candidate not in found and (candidate == path or tests_in(candidate)):
                found.append(candidate)
    # Once: a file under a directory that is here is here already.
    return [path for path in found if not any(other in path.parents for other in found)]


def test_count(data: bytes) -> int:
    return sum(1 for _ in markers(data, TEST))


def tests_in(path: Path) -> int:
    """How many tests a file holds, or every file under a directory."""
    files = sorted(path.rglob("*.rs")) if path.is_dir() else [path] if path.is_file() else []
    return sum(test_count(file.read_bytes()) for file in files)


def changed_fields(patch: str) -> dict[str, set[str]]:
    """Group added and removed field lines by Git's enclosing struct hint."""
    fields: dict[str, set[str]] = {}
    for hunk in re.split(r"(?m)^@@ [^@\n]* @@[ \t]*", patch)[1:]:
        head, _, body = hunk.partition("\n")
        struct = re.match(r"(?:pub(?:\([^)]*\))?\s+)?struct\s+(\w+)", head)
        if struct:
            for name in re.findall(r"(?m)^[+-][ \t]*(?:pub(?:\([^)]*\))?[ \t]+)?(\w+)\s*:(?!:)", body):
                fields.setdefault(struct[1], set()).add(name)
    return fields


def constructor_tests(root: Path, base: str, changed: Sequence[Path]) -> list[Path]:
    """Find small fixtures that construct a struct with a changed field.

    A literal needs every field. A fixture using a constructor can also
    assign to a field directly, as input_capture does with EventLog.
    These are hints. CI still checks the whole crate.
    """
    files = {str(p.relative_to(root)): p for p in changed if b"struct " in p.read_bytes()}
    if not files:
        return []
    patch = git(root, "-c", "core.quotePath=false", "diff", "--no-color", "--no-ext-diff",
                "--no-textconv", "--no-renames", "--dst-prefix=b/", "--diff-filter=M",
                "-U0", base, "--", *files)
    found: set[Path] = set()
    for diff in re.split(r"(?m)^diff --git ", patch)[1:]:
        header = re.search(r"(?m)^\+\+\+ b/([^\t\n]+)", diff)
        if not header or header[1] not in files:
            continue
        fields = changed_fields(diff)
        if not fields:
            continue

        # Keep each struct in the module that defines it, even when the
        # same patch changes fields in several modules.
        path = files[header[1]]
        module = path.with_suffix("")
        fixtures = set(module.glob("*_tests.rs"))
        fixtures.update(module.glob("*/tests.rs"))
        fixtures.add(module / "tests.rs")
        if path.parent != root / "src":
            fixtures.update(path.parent.glob("*_tests.rs"))

        use = re.compile(rb"\b(" + "|".join(sorted(fields)).encode() + rb")\s*(\{|::)")
        access = {name.encode(): re.compile(rb"\.\s*(?:" + "|".join(sorted(keys)).encode() + rb")\b")
                  for name, keys in fields.items()}
        for fixture in fixtures.difference(changed, found):
            if not fixture.is_file():
                continue
            data = fixture.read_bytes()
            if not any(name in data for name in access):
                continue
            constructs = any(token == b"{" or access[name].search(data)
                             for name, token in use.findall(data))
            if constructs and 0 < test_count(data) <= NEARBY_MOST:
                found.add(fixture)
    return sorted(found)


def beside(root: Path, changed: Sequence[Path]) -> list[Path]:
    """The small test modules beside the changed files: for each, the
    module's directory, its tests by name, and (not at the crate's root) its
    directory's `tests.rs` and `tests/`, where they hold a test and no more
    than `NEARBY_MOST`."""
    src = root / "src"
    found: list[Path] = []
    for path in changed:
        near = [path.with_suffix(""), path.with_name(path.stem + "_tests.rs")]
        if path.parent != src:
            near += [path.parent / "tests.rs", path.parent / "tests"]
        for candidate in near:
            if candidate not in found and candidate not in changed \
                    and 0 < tests_in(candidate) <= NEARBY_MOST:
                found.append(candidate)
    return found


@dataclass
class Applied:
    """What a choice of tests changes in the tree, and how to undo it."""

    tests: int = 0
    kept: int = 0
    #: path -> (the bytes it had, the bytes it is given, its access time,
    #: its modification time)
    files: dict[Path, tuple[bytes, bytes, int, int]] = field(default_factory=dict)
    written: list[Path] = field(default_factory=list)

    def write(self) -> None:
        for path, (_, rewritten, _, _) in self.files.items():
            self.written.append(path)
            path.write_bytes(rewritten)

    def restore(self) -> list[Path]:
        """Put back every file that was written, with the times it had.
        Returns the files that somebody changed in the meantime: those keep
        the change and lose only this tool's lines."""
        changed = []
        for path in self.written:
            original, rewritten, accessed, modified = self.files[path]
            try:
                now = path.read_bytes()
            except FileNotFoundError:
                changed.append(path)
                continue
            if now == rewritten:
                path.write_bytes(original)
                os.utime(path, ns=(accessed, modified))
            else:
                path.write_bytes(switch_on(now)[0])
                changed.append(path)
        self.written.clear()
        return changed


def require_unmarked(root: Path, path: Path, data: bytes) -> None:
    """A disabled test left by a prior run makes the entire plan unsafe."""
    at = next(markers(data, NOT_THIS_SHARE), None)
    if at is not None:
        number = data.count(b"\n", 0, at) + 1
        raise Refused(
            f"{path.relative_to(root)}:{number} already holds "
            f"`{NOT_THIS_SHARE.decode()}`: an earlier run of this tool was "
            "ended before it could put the sources back (`python3 "
            "tools/harness_share.py --undo` does, and keeps your own changes), "
            "or the line is somebody's own and has to be spelled another way. "
            "Nothing was changed."
        )


def plan(root: Path, choice: Choice, *, originals: dict[Path, bytes] | None = None) -> Applied:
    """Plan the whole build before writing anything. Check the same bytes
    that will be rewritten, including in files outside the selection."""
    applied = Applied()
    for path in library_sources(root):
        data = path.read_bytes()
        require_unmarked(root, path, data)
        if originals is not None:
            originals[path] = data
        rewritten, seen, kept = switch_off(data, choice(path, applied.tests))
        applied.tests += seen
        applied.kept += kept
        if rewritten != data:
            stat = path.stat()
            applied.files[path] = (data, rewritten, stat.st_atime_ns, stat.st_mtime_ns)
    return applied


def undo(root: Path) -> int:
    """Turn every line this tool writes back into `#[test]`, wherever a run
    that was killed left one."""
    files = lines = 0
    for path in library_sources(root):
        data = path.read_bytes()
        if NOT_THIS_SHARE not in data:
            continue
        mended, found = switch_on(data)
        if found:
            path.write_bytes(mended)
            files += 1
            lines += found
    if lines:
        say(f"{lines} tests switched back on in {files} files; nothing else was touched")
    else:
        say("no test is switched off: the sources are as they should be")
    return 0


def with_no_run(command: Sequence[str]) -> list[str]:
    """`command` asked to build and not run: the flag is cargo's, so it goes
    before any `--` that hands the rest to the test binary."""
    command = list(command)
    at = command.index("--") if "--" in command else len(command)
    return command[:at] + ["--no-run"] + command[at:]


def run_and_count(command: Sequence[str], out: BinaryIO, env: dict[str, str]) -> tuple[int, int, int]:
    """Run `command`, passing on what it prints as it prints it. Returns its
    exit status, how many reports the test harness made and how many tests
    they account for."""
    reports = tests = 0
    with subprocess.Popen(list(command), stdout=subprocess.PIPE, env=env) as process:
        assert process.stdout is not None
        for line in process.stdout:
            out.write(line)
            out.flush()
            found = RESULT.search(line)
            if found:
                reports += 1
                tests += sum(int(number) for number in found.groups())
        status = process.wait()
    return status, reports, tests


def say(text: str) -> None:
    print(text, flush=True)


def parse_share(text: str) -> tuple[int, int]:
    found = re.fullmatch(r"([1-9]\d*)/([1-9]\d*)", text)
    if not found or int(found.group(1)) > int(found.group(2)):
        raise Refused(f"{text!r} is not a share: write it as 2/3, the second of three")
    return int(found.group(1)), int(found.group(2))


def on_a_gate_runner(env: dict[str, str]) -> bool:
    return env.get("GITHUB_ACTIONS") == "true"


def takes_the_short_list(env: dict[str, str]) -> bool:
    """Whether the compiler cargo will run builds with `SHORT_LIST`. It is
    asked, with a crate of one function: a pass's name is LLVM's to change."""
    with tempfile.TemporaryDirectory() as folder:
        try:
            tried = subprocess.run(
                [env.get("RUSTC") or "rustc", "--crate-name", "probe", "--crate-type", "lib", "-Copt-level=1",
                 *SHORT_LIST, "--emit", "obj", "-o", str(Path(folder) / "probe.o"), "-"],
                input=b"pub fn probe(a: &[u8]) -> usize { a.iter().filter(|b| **b > 1).count() }",
                env=env, stdout=subprocess.DEVNULL, stderr=subprocess.DEVNULL, timeout=60)
        except (OSError, subprocess.TimeoutExpired):
            return False
    return tried.returncode == 0


def environment(env: dict[str, str], root: Path, only: bool) -> dict[str, str]:
    """What the build and the run are given. On a gate runner, what the job
    set and nothing more. Anywhere else the build goes to this tool's own
    directory; and `--only` builds as the gate does where nothing says
    otherwise."""
    env = dict(env)
    if on_a_gate_runner(env):
        return env
    env["CARGO_TARGET_DIR"] = str(root / OWN_TARGET)
    if only:
        env.setdefault("CARGO_PROFILE_CI_LTO", "off")
        if "--cap-lints" not in env.get("RUSTFLAGS", ""):
            env["RUSTFLAGS"] = (env.get("RUSTFLAGS", "") + " --cap-lints allow").strip()
        if "CARGO_PROFILE_CI_OPT_LEVEL" not in env and takes_the_short_list(env):
            env["CARGO_PROFILE_CI_OPT_LEVEL"] = "1"
            env["RUSTFLAGS"] += " " + " ".join(SHORT_LIST)
    return env


def the_gates_command(env: dict[str, str]) -> list[str]:
    """The gate's command, with cargo found where rustup puts it when the
    shell's path does not have it."""
    command = list(THE_GATES_COMMAND)
    if not shutil.which("cargo", path=env.get("PATH")):
        installed = Path(env.get("CARGO_HOME") or Path.home() / ".cargo") / "bin" / "cargo"
        if installed.exists():
            command[0] = str(installed)
    return command


USAGE = """usage: harness_share.py --changed [-- COMMAND [ARGUMENT ...]]
       harness_share.py --only PATH [PATH ...] [-- COMMAND [ARGUMENT ...]]
       harness_share.py --undo
       harness_share.py K/N -- COMMAND [ARGUMENT ...]"""


def run_workspace_crate_tests(
    crates: Sequence[tuple[str, list[str]]],
    command: Sequence[str],
    out: BinaryIO,
    env: dict[str, str],
) -> int:
    """Run unit tests for workspace member crates affected by `--changed`."""
    cargo = command[0] if command else the_gates_command(env)[0]
    worst = 0
    for pkg, reasons in crates:
        preview = ", ".join(reasons[:4]) + (", ..." if len(reasons) > 4 else "")
        say(f"changed: workspace crate {pkg} ({preview})")
        cmd = [cargo, "test", "-p", pkg, "--profile", "ci", "--locked", "--no-fail-fast"]
        try:
            status, _reports, _ran = run_and_count(cmd, out, env)
        except FileNotFoundError:
            print(f"harness_share: there is no {cargo!r} to run", file=sys.stderr)
            return 2
        if status and not worst:
            worst = status
    return worst


def main(argv: Sequence[str] | None = None, root: Path = REPO) -> int:
    argv = list(sys.argv[1:] if argv is None else argv)
    if (argv and argv[0] in ("--only", "--changed") and "--" not in argv
            and os.name == "posix" and not on_a_gate_runner(os.environ)
            and "RUSTC_WORKSPACE_WRAPPER" not in os.environ and (root / "Cargo.toml").is_file()):
        import harness_tree
        with harness_tree.locked(root / OWN_TARGET) as tree:
            return run(argv, root, tree)
    return run(argv, root, None)


def run(argv: list[str], root: Path, tree: Path | None) -> int:
    if argv == ["--undo"]:
        return undo(root)
    at = argv.index("--") if "--" in argv else len(argv)
    asked, command = argv[:at], argv[at + 1:]
    by_change = asked == ["--changed"]
    only = asked[:1] == ["--only"] or by_change
    # A path does not begin with a hyphen: what does is an option this tool
    # does not have, or one of its own in the wrong place.
    if (only and not by_change
            and (len(asked) < 2 or any(name.startswith("-") for name in asked[1:]))) \
            or (not only and (len(asked) != 1 or not command)) \
            or (at < len(argv) and not command):
        print(USAGE, file=sys.stderr)
        return 2
    env = environment(dict(os.environ), root, only)
    out = sys.stdout.buffer

    def stop(signum, _frame):
        raise Stopped(signum)

    originals: dict[Path, bytes] = {}
    ws_status = 0
    try:
        if by_change:
            what = "changed"
            base, changed_files, outside = what_changed(root)
            readers = reading(root, outside, but=changed_files)
            ws_crates = changed_workspace_crates(root, outside)
            if not changed_files and not readers and not ws_crates:
                say(f"changed: no file of the library differs from where this branch left "
                    f"main ({base[:10]}): there is nothing to build")
                return 0
            if ws_crates:
                ws_status = run_workspace_crate_tests(ws_crates, command, out, env)
            if not changed_files and not readers:
                return ws_status
            near = beside(root, changed_files)
            near.extend(p for p in constructor_tests(root, base, changed_files)
                        if p not in near and not any(parent in p.parents for parent in near))
            here = changed_files + near  # built already, or under a directory that is
            also = [path for path in with_their_tests(list(readers))
                    if not any(other == path or other in path.parents for other in here)]
            asked = ["--only"] + [str(path.relative_to(root)) for path in changed_files + near + also]
            if changed_files:
                say(f"changed: {len(changed_files)} of the library's files differ from where this "
                    f"branch left main ({base[:10]}): "
                    + " ".join(str(path.relative_to(root)) for path in changed_files))
            else:
                say(f"changed: no file of the library differs from where this branch left "
                    f"main ({base[:10]})")
            if near:
                say("changed: and the small test modules beside them: "
                    + " ".join(str(path.relative_to(root)) for path in near))
            if also:
                read = sorted({name for names in readers.values() for name in names})
                say("changed: and what reads a file this branch changed outside the library "
                    f"({', '.join(read[:4])}{', ...' if len(read) > 4 else ''}), with its tests: "
                    + " ".join(str(path.relative_to(root)) for path in also))
            if not sum(tests_in(path) for path in changed_files + near + also):
                if not ws_crates:
                    say("changed: no test is in those files: there is nothing to build. Name "
                        "what to run with --only.")
                return ws_status
        if only:
            what = what if by_change else "only " + ", ".join(asked[1:])
            applied = plan(root, the_files(root, asked[1:]), originals=originals if tree else None)
            if not applied.kept:
                raise Refused(f"no test of the library is in {', '.join(asked[1:])}")
            command = command or the_gates_command(env)
        else:
            which, of = parse_share(asked[0])
            what = f"share {which} of {of}"
            applied = plan(root, a_share(which, of))
    except Refused as refusal:
        print(f"harness_share: {refusal}", file=sys.stderr)
        return 2
    kept, tests = applied.kept, applied.tests
    say(f"{what}: {kept} of the library's {tests} tests are in this build, "
        f"in {len(applied.files)} rewritten files")
    if env.get("CARGO_TARGET_DIR") == str(root / OWN_TARGET):
        say(f"{what}: building into {OWN_TARGET}, which nothing else uses")
    if SHORT_LIST[0] in env.get("RUSTFLAGS", ""):
        say(f"{what}: at opt-level 1 with a short list of LLVM's passes, the quickest build "
            "(CARGO_PROFILE_CI_OPT_LEVEL=3 builds what the release does)")
    if tree is not None:
        import harness_tree
        selected = originals.copy()
        selected.update({path: data for path, (_, data, _, _) in applied.files.items()})
        harness_tree.prepare(root, tree, selected)
        env["RUSTC_WORKSPACE_WRAPPER"] = str(root / "tools/harness_tree.py")
        say(f"{what}: compiling the selected tests in {tree.relative_to(root)}")
    earlier = {number: signal.signal(number, stop)
               for number in (signal.SIGTERM, signal.SIGINT, signal.SIGHUP)}
    began = time.monotonic()
    changed: list[Path] = []
    try:
        try:
            if tree is None:
                applied.write()
            built = subprocess.run(with_no_run(command), env=env).returncode
        except FileNotFoundError:
            print(f"harness_share: there is no {command[0]!r} to run", file=sys.stderr)
            return 2
        except Stopped as stopped:
            return 128 + int(stopped.args[0])
    finally:
        if tree is None:
            changed = applied.restore()
        else:
            # The selected files have private copies too. A new test,
            # deletion or edit anywhere in the library can change the run.
            now = set(library_sources(root))
            changed = sorted((now ^ originals.keys()) | {
                path for path in now & originals.keys() if path.read_bytes() != originals[path]
            })
        for number, handler in earlier.items():
            signal.signal(number, handler)
    build_seconds = time.monotonic() - began
    if changed:
        names = ", ".join(str(path.relative_to(root)) for path in changed[:5])
        say(f"{what}: {len(changed)} files changed while the build ran ({names}"
            f"{', ...' if len(changed) > 5 else ''}). They keep what was changed, and "
            "the build is not of what is there now, so it is not run: start again.")
        return built or 1
    say(f"{what}: built in {build_seconds:.0f} s; the sources are as they were")
    if built:
        if only:
            say(f"{what}: the build failed (exit {built})")
        else:
            say(f"::error::{what} of the unit tests did not build (exit {built}). If "
                "the whole crate builds (`rust-warnings` says), look for a `#[test]` "
                "function that another function calls: the two can be in different "
                "shares. See tools/harness_share.py.")
        return built
    began = time.monotonic()
    status, reports, ran = run_and_count(command, out, env)
    run_seconds = time.monotonic() - began
    say(f"{what}: ran {ran} of the {kept} tests it kept in {run_seconds:.0f} s "
        f"(exit {status})")
    if only:
        return status or ws_status
    if status == 0 and not reports:
        say(f"::error::{what}: the command passed and the test harness reported "
            "nothing, so nothing is known to have run.")
        return 1
    if reports and ran < LEAST_RUN * kept:
        say(f"::error::{what} kept {kept} tests and its binary ran {ran}: the "
            "build is not the one this share asked for. See tools/harness_share.py.")
        return status or 1
    if ran > kept:
        say(f"::warning::{what} kept {kept} tests and its binary ran {ran}: the "
            "harness was built again, whole, after the sources were put back. "
            "Every test ran, so the verdict stands, but this job is saving "
            "nothing. See tools/harness_share.py.")
    return status


if __name__ == "__main__":
    sys.exit(main())
