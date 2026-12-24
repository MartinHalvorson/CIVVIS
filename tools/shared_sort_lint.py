#!/usr/bin/env python3
"""The shared-sort rule, answered without compiling anything.

Shipping code may not call std's comparator sorts (`.sort_by(` and its three
siblings): each call gives the browser build its own copy of the whole sort,
and `crate::shared_sort::SharedSort` exists so that it does not. The rule is
a unit test, `shared_sort::tests::shipping_code_sorts_through_the_shared_
instantiation`, and that test is the authority.

It is also the test the gate failed on most. Between 2026-12-03 and 12-13 it
was red on 14 runs across 11 branches, because `.sort_by(` is what anybody
writes, it compiles, and clippy has nothing to say about it. Each of those
branches learned of it from a unit test at the far end of a seven to nine
minute build, twelve to twenty-five minutes after the push.

The rule reads source text and nothing else, so this is the same rule in a
form that runs in a second or two:

    python3 tools/shared_sort_lint.py            # the whole of src/
    python3 tools/shared_sort_lint.py src/a.rs   # these files

`tools/test_shared_sort_lint.py` holds the tree to it, so the tooling suite
(`collaboration-policy`, about two minutes, and `python3
tools/run_tool_tests.py` before a push) says so first.

⚠ TWO COPIES OF ONE RULE. Every function here follows its namesake in
`crates/civvis-foundation/src/shared_sort.rs` step for step, byte for byte. The test pins the text of
the Rust side: whoever changes the rule there changes it here in the same
pull request, and the test says so until they do. Where the two ever
disagree the Rust test is right and this file is wrong.
"""

from __future__ import annotations

import argparse
import sys
from pathlib import Path

REPO = Path(__file__).resolve().parent.parent

#: `STD_COMPARATOR_SORTS` in `crates/civvis-foundation/src/shared_sort.rs`.
STD_COMPARATOR_SORTS = (
    b".sort_by(",
    b".sort_by_key(",
    b".sort_unstable_by(",
    b".sort_unstable_by_key(",
)

NEWLINE, SPACE = 0x0A, 0x20


def _blank(out: bytearray, start: int, end: int) -> None:
    for index in range(start, min(end, len(out))):
        if out[index] != NEWLINE:
            out[index] = SPACE


def _identifier(byte: int) -> bool:
    """`u8::is_ascii_alphanumeric` or an underscore."""
    return (0x30 <= byte <= 0x39 or 0x41 <= byte <= 0x5A
            or 0x61 <= byte <= 0x7A or byte == 0x5F)


def _char_width(lead: int) -> int:
    """How many bytes the UTF-8 character starting with `lead` takes."""
    if lead < 0x80:
        return 1
    if lead >= 0xF0:
        return 4
    if lead >= 0xE0:
        return 3
    return 2


def blank_literals(text: str) -> bytearray:
    """The source with comments and string/char literals turned into spaces.

    Newlines survive, so line numbers do too, and braces inside a format
    string or a `'{'` cannot unbalance the item scan below.
    """
    data = text.encode("utf-8")
    out = bytearray(data)
    size = len(data)
    i = 0
    while i < size:
        if data.startswith(b"//", i):
            newline = data.find(b"\n", i)
            end = size if newline < 0 else newline
            _blank(out, i, end)
            i = end
        elif data.startswith(b"/*", i):
            depth, j = 0, i
            while j < size:
                if data.startswith(b"/*", j):
                    depth += 1
                    j += 2
                elif data.startswith(b"*/", j):
                    depth -= 1
                    j += 2
                    if depth == 0:
                        break
                else:
                    j += 1
            _blank(out, i, j)
            i = j
        elif (data.startswith(b"r#", i) or data.startswith(b'r"', i)) and (
            i == 0
            or not _identifier(data[i - 1])
            or (data[i - 1] == 0x62 and (i == 1 or not _identifier(data[i - 2])))
        ):
            hashes = 0
            while i + 1 + hashes < size and data[i + 1 + hashes] == 0x23:
                hashes += 1
            opening = 1 + hashes
            if i + opening >= size or data[i + opening] != 0x22:
                i += 1
                continue
            close = b'"' + b"#" * hashes
            body = i + opening + 1
            found = data.find(close, body)
            end = size if found < 0 else found + len(close)
            _blank(out, i, end)
            i = end
        elif data[i] == 0x22:
            j = i + 1
            while j < size and data[j] != 0x22:
                j += 2 if data[j] == 0x5C else 1
            end = min(j + 1, size)
            _blank(out, i, end)
            i = end
        elif data[i] == 0x27:
            # A char literal closes within a few bytes; a lifetime never
            # closes at all.
            close = None
            if i + 1 < size and data[i + 1] == 0x5C:
                found = data.find(b"'", i + 2)
                if found >= 0:
                    close = found - i
            else:
                width = _char_width(data[i + 1]) if i + 1 < size else 1
                if i + 1 + width < size and data[i + 1 + width] == 0x27:
                    close = 1 + width
            if close is not None and close <= 12:
                _blank(out, i, i + close + 1)
                i += close + 1
            else:
                i += 1
        else:
            i += 1
    return out


ATTRIBUTE = b"#[cfg(test)]"


def blank_test_items(code: bytearray) -> bytearray:
    """`code` with every `#[cfg(test)]` item blanked as well: a `mod tests;`
    line, an inline test module, a test-only function."""
    size = len(code)
    i = 0
    while True:
        start = code.find(ATTRIBUTE, i)
        if start < 0:
            return code
        j = start + len(ATTRIBUTE)
        depth = 0
        while j < size:
            byte = code[j]
            if byte == 0x3B and depth == 0:
                break
            if byte == 0x7B:
                depth += 1
            elif byte == 0x7D:
                depth = max(depth - 1, 0)
                if depth == 0:
                    break
            j += 1
        end = min(j + 1, size)
        _blank(code, start, end)
        i = end


def is_test_file(relative: Path) -> bool:
    """`relative` is under `src/`."""
    name = relative.name
    return (name == "tests.rs" or name.endswith("_tests.rs")
            or name.endswith("_test.rs") or "tests" in relative.parts)


def is_shipping(relative: Path) -> bool:
    """Whether the rule reads this file of `src/` at all.

    The native binaries (`main.rs`, `bin/`) never reach the browser build,
    so std's sorts cost them nothing; test files are not shipped; and
    `shared_sort.rs` is where the one shared copy lives.
    """
    if relative.parts[:1] == ("bin",) or relative == Path("main.rs"):
        return False
    if is_test_file(relative):
        return False
    return relative != Path("shared_sort.rs")


def hits(text: str) -> list[int]:
    """The 1-based lines of `text` that call a std comparator sort in
    shipping code."""
    # Blanking only ever removes text, so a file that never spells one of
    # the methods has nothing to find, and most of the crate is such files.
    if not any(method.decode() in text for method in STD_COMPARATOR_SORTS):
        return []
    shipping = bytes(blank_test_items(blank_literals(text)))
    return [
        number
        for number, line in enumerate(shipping.split(b"\n"), start=1)
        if any(method in line for method in STD_COMPARATOR_SORTS)
    ]


def offenders(
    src: Path, only: list[Path] | None = None, *, prefix: str = "src"
) -> list[str]:
    """`<prefix>/<file>:<line>` for every offending line, as the Rust test
    names them."""
    files = sorted(src.rglob("*.rs")) if only is None else only
    found = []
    for path in files:
        try:
            relative = path.resolve().relative_to(src.resolve())
        except ValueError:
            continue
        if path.suffix != ".rs" or not is_shipping(relative):
            continue
        text = path.read_text(encoding="utf-8")
        found += [f"{prefix}/{relative.as_posix()}:{number}" for number in hits(text)]
    return found


def workspace_offenders(repo: Path, only: list[Path] | None = None) -> list[str]:
    """Every offending line across `src/` and workspace member crates under
    `crates/*/src/`."""
    roots: list[tuple[Path, str]] = []
    src = repo / "src"
    if src.is_dir():
        roots.append((src, "src"))
    crates_dir = repo / "crates"
    if crates_dir.is_dir():
        for crate_src in sorted(crates_dir.glob("*/src")):
            if crate_src.is_dir():
                roots.append((crate_src, crate_src.relative_to(repo).as_posix()))
    found: list[str] = []
    for root, prefix in roots:
        found.extend(offenders(root, only, prefix=prefix))
    return found


ADVICE = (
    "a std comparator sort in shipping code gives the browser build its own "
    "copy of the whole sort; call the `_shared` method from "
    "`crate::shared_sort::SharedSort` instead "
    "(`use crate::shared_sort::SharedSort;`, then `.sort_by_shared(...)`).\n"
    "The unit test `shared_sort::tests::shipping_code_sorts_through_the_"
    "shared_instantiation` would fail on these lines at the end of the build."
)


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.split("\n\n", 1)[0])
    parser.add_argument("files", nargs="*", type=Path,
                        help="Rust files to read (default: all of src/ and crates/*/src/)")
    parser.add_argument("--repo", type=Path, default=REPO)
    args = parser.parse_args(argv)
    only = [path if path.is_absolute() else Path.cwd() / path
            for path in args.files] or None
    found = workspace_offenders(args.repo, only)
    if found:
        print(ADVICE, file=sys.stderr)
        print("\n".join(found), file=sys.stderr)
        return 1
    print("shared-sort: no std comparator sort in shipping code")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
