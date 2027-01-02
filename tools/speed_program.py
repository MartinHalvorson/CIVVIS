#!/usr/bin/env python3
"""Make this checkout build the `civvis` that `paired-cost` plays, and no more.

    python3 tools/speed_program.py [ROOT]
    cargo build --profile ci --bin civvis --locked

`paired-cost` (`.github/workflows/speed.yml`) builds the program twice, the
pull request's and `main`'s, to play a minute of games. It plays two of the
program's many commands: `simulate`, and `site-bench` for the advisory reading.
What they run is in the library, and cargo compiles a library whole: whoever
links it may call any of it.

This writes the checkout so that library and program are ONE crate with those
two commands. The compiler then leaves out what they do not reach. Measured on
one runner on 2026-12-24 with `simulate` alone (#9290), each from nothing:

    the whole program      418 s    2.22 to 2.57 s of processor a game
    the one crate          294 s    2.21 to 2.58 s

with the same report but for its clock. It is the same code at the same
settings, so it is the same speed; what is gone is what was never called. With
both commands, the first run of the workflow built its two in 190 and 230 s,
on two runners; the eight measured runs before it had taken 266 to 413 s.

Three files change: `Cargo.toml` loses its library and its other programs and
names `src/lib.rs` as the program, `src/lib.rs` takes `src/main.rs` in as a
module and gets a `main`, and `src/main.rs` gets the function that picks one of
the two commands. For a runner's checkout, which is thrown away; it refuses to
write into a tree with changes of its own in those files.

A TREE IT DOES NOT KNOW IS LEFT AS IT IS, with a notice and exit status 0, and
the build that follows is the whole program's. That is slower and as good: the
two builds may then differ in kind, which was worth 1% above where the budget
is 8. `tools/test_speed_program.py` fails first: it holds today's tree to the
shape this expects, so whoever moves `simulate` hears of it in their own pull
request.
"""

from __future__ import annotations

import os
import re
import subprocess
import sys
from collections.abc import Sequence
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

#: The commands `tools/speed_ab.py` plays for the gate, and the functions of
#: `src/main.rs` behind them.
COMMANDS = {"simulate": "simulate_command", "site-bench": "site_bench_command"}
FILES = ("Cargo.toml", "src/lib.rs", "src/main.rs")

#: The tables of `Cargo.toml` that name something to build.
TARGETS = re.compile(r"\[lib\]|\[\[(?:bin|example|test|bench)\]\]")
FOUND_BY_ITSELF = "autobins = false\n"

SELF_AS_CIVVIS = "extern crate self as civvis;\n"

LIBRARY_END = '''
#[path = "main.rs"]
mod program;
fn main() {
    program::the_raced_commands()
}
'''


class Unknown(Exception):
    """This tree is not of the shape the tool rewrites."""


def the_raced_commands() -> str:
    arms = "".join(f'        Some("{name}") => {function}(args),\n' for name, function in COMMANDS.items())
    return ("\npub(crate) fn the_raced_commands() {\n"
            "    let args: Vec<String> = std::env::args().skip(1).collect();\n"
            "    match args.first().map(String::as_str) {\n"
            f"{arms}"
            "        other => {\n"
            f'            eprintln!("this civvis has only {" and ".join(COMMANDS)}, not {{other:?}}");\n'
            "            std::process::exit(2);\n"
            "        }\n"
            "    }\n"
            "}\n")


def manifest(text: str) -> str:
    """`Cargo.toml` with one thing to build: the program, from `src/lib.rs`."""
    head, *tables = re.split(r"(?m)^(?=\[)", text)
    kept = [table for table in tables if not TARGETS.match(table)]
    package = [at for at, table in enumerate(kept) if table.startswith("[package]\n")]
    if len(package) != 1 or kept[package[0]].count(FOUND_BY_ITSELF) != 1 or len(kept) == len(tables):
        raise Unknown("Cargo.toml has no [package] with `autobins = false`, or names nothing to build")
    # Nor may cargo find a library, a test or an example by where its file is.
    kept[package[0]] = kept[package[0]].replace(
        FOUND_BY_ITSELF, FOUND_BY_ITSELF + "".join(f"auto{kind} = false\n" for kind in
                                                   ("lib", "tests", "examples", "benches")))
    return head + "".join(kept) + '\n[[bin]]\nname = "civvis"\npath = "src/lib.rs"\n'


def rewritten(texts: dict[str, str]) -> dict[str, str]:
    """The three files as the race builds them."""
    library, program = texts["src/lib.rs"], texts["src/main.rs"]
    if re.search(r"(?m)^(?:pub )?fn main\(|^(?:pub )?mod program\b", library):
        raise Unknown("src/lib.rs has a `main` or a `program` already")
    for name, function in COMMANDS.items():
        if len(re.findall(rf"(?m)^fn {function}\(args: Vec<String>\) \{{$", program)) != 1:
            raise Unknown(f"src/main.rs has no `fn {function}(args: Vec<String>)`")
        if f'"{name}" => {function}(args),' not in program:
            raise Unknown(f"src/main.rs does not give `{name}` to `{function}`")
    tail = (LIBRARY_END if re.search(r"(?m)^extern crate self as civvis;\s*$", library)
            else f"\n{SELF_AS_CIVVIS}{LIBRARY_END.lstrip()}")
    return {"Cargo.toml": manifest(texts["Cargo.toml"]),
            "src/lib.rs": library + tail,
            "src/main.rs": program + the_raced_commands()}


def changed_by_hand(root: Path) -> list[str]:
    """Which of the three files differ from the commit that is checked out."""
    done = subprocess.run(["git", "-C", str(root), "diff", "--name-only", "HEAD", "--", *FILES],
                          capture_output=True, text=True, check=True)
    return done.stdout.split()


def main(argv: Sequence[str] | None = None) -> int:
    arguments = list(sys.argv[1:] if argv is None else argv)
    if len(arguments) > 1 or any(argument.startswith("-") for argument in arguments):
        print(__doc__, file=sys.stderr)
        return 2
    root = Path(arguments[0]) if arguments else REPO
    if yours := changed_by_hand(root):
        print(f"speed_program: {', '.join(yours)} changed since the commit: nothing was written",
              file=sys.stderr)
        return 2
    try:
        new = rewritten({name: (root / name).read_text(encoding="utf-8") for name in FILES})
    except (Unknown, FileNotFoundError) as reason:
        note = f"the whole program is built, not only what paired-cost plays: {reason}"
        print(f"::notice::{note}" if os.environ.get("GITHUB_ACTIONS") else note)
        return 0
    for name, text in new.items():
        (root / name).write_text(text, encoding="utf-8")
    print(f"civvis is one crate now, with {' and '.join(COMMANDS)}")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
