"""The shared-sort rule answers here first, and says what the Rust test says.

`src/shared_sort.rs` holds the rule as a unit test, which is the authority
and which a pull request hears from at the far end of the build.
`tools/shared_sort_lint.py` is the same rule read from the same source text,
and this file holds the tree to it, so the tooling suite reports a stray
`.sort_by(` in about two minutes instead of twelve.

Two copies of a rule are one edit from two answers. Three things here keep
them one: the Rust test's own example is read out of the Rust file and must
give the Rust test's own answer; the list of methods is read from there too;
and the text of the Rust rule is pinned, so changing it there fails here
until this side is changed with it.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import re
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import shared_sort_lint as lint  # noqa: E402

REPO = Path(__file__).resolve().parent.parent
RUST = (
    REPO / "crates" / "civvis-foundation" / "src" / "shared_sort.rs"
).read_text(encoding="utf-8")


def rust_string(literal: str) -> str:
    """What a Rust `"..."` literal's body says, escapes and continuations
    resolved."""
    out, i = [], 0
    while i < len(literal):
        char = literal[i]
        if char != "\\":
            out.append(char)
            i += 1
            continue
        after = literal[i + 1]
        if after == "\n":
            # A backslash at the end of a line: the newline and the next
            # line's indentation are not part of the string.
            i += 2
            while i < len(literal) and literal[i] in " \t\n":
                i += 1
            continue
        out.append({"n": "\n", '"': '"', "\\": "\\", "'": "'", "t": "\t"}[after])
        i += 2
    return "".join(out)


def rust_example() -> tuple[str, list[int]]:
    """The example `test_items_and_literals_are_not_shipping_code` checks."""
    body = RUST.split("fn test_items_and_literals_are_not_shipping_code() {", 1)[1]
    body = body.split("\n    }\n", 1)[0]
    literal = re.search(r'let text = "((?:[^"\\]|\\.|\\\n)*)";', body, re.DOTALL).group(1)
    expected = re.search(r"assert_eq!\(hits, vec!\[([\d, ]+)\]", body).group(1)
    return rust_string(literal), [int(number) for number in expected.split(",")]


def rule_text() -> str:
    """The Rust side of the rule: from its list of methods to the end of the
    test that applies it, with whitespace squeezed so that a reformat is not
    a change."""
    start = RUST.index("    /// The std methods whose per-closure copies")
    end = RUST.index("    /// Ties carry their original position")
    return " ".join(RUST[start:end].split())


class TheTwoCopiesAreOneRule(unittest.TestCase):
    def test_the_rust_tests_own_example_gets_the_rust_tests_own_answer(self):
        text, expected = rust_example()
        # The example is the one the Rust file shows: eight lines, six sorts
        # written on them, three of the lines shipping code.
        self.assertEqual(text.count("\n"), 8)
        self.assertEqual(text.count(".sort_"), 6)
        self.assertEqual(expected, [1, 5, 8])
        self.assertEqual(lint.hits(text), expected)

    def test_the_methods_are_the_rust_files_list(self):
        listed = RUST.split("const STD_COMPARATOR_SORTS: [&str; 4] = [", 1)[1].split("];", 1)[0]
        self.assertEqual(
            tuple(name.encode() for name in re.findall(r'"([^"]+)"', listed)),
            lint.STD_COMPARATOR_SORTS)

    def test_the_rust_rule_is_the_one_this_was_copied_from(self):
        """⚠ If this fails, the rule in `crates/civvis-foundation/src/shared_sort.rs` changed.

        Make the same change in `tools/shared_sort_lint.py` (each function
        there follows its namesake step for step), add a case for it below,
        and only then put the new digest here.
        """
        self.assertEqual(
            hashlib.sha256(rule_text().encode()).hexdigest(),
            "a971a6f42b80a8c121cae1768e278b4cd60e7d201ce31ab03943085706070482")

    def test_the_files_the_rule_reads_are_the_rust_tests_files(self):
        for path, shipping in (
            ("game.rs", True),
            ("ai/advanced/genes.rs", True),
            ("wasm.rs", True),
            ("main.rs", False),
            ("bin/gene_screen.rs", False),
            ("bin/tools/deep.rs", False),
            ("binary.rs", True),
            ("ai/main.rs", True),
            ("shared_sort.rs", False),
            ("ai/shared_sort.rs", True),
            ("tests.rs", False),
            ("ai/advanced/tests.rs", False),
            ("mapgen/river_tests.rs", False),
            ("server/page_test.rs", False),
            ("ai/advanced/tests/settling.rs", False),
            ("tests/whole_game.rs", False),
            ("ai/contests.rs", True),
            ("ai/latest.rs", True),
        ):
            with self.subTest(path=path):
                self.assertEqual(lint.is_shipping(Path(path)), shipping)


class WhatCountsAsShippingCode(unittest.TestCase):
    def hits(self, text):
        return lint.hits(text)

    def test_each_of_the_four_methods_is_seen(self):
        text = ("fn a() { v.sort_by(f); }\n"
                "fn b() { v.sort_by_key(f); }\n"
                "fn c() { v.sort_unstable_by(f); }\n"
                "fn d() { v.sort_unstable_by_key(f); }\n"
                "fn e() { v.sort(); v.sort_unstable(); v.sort_by_shared(f); v.sort_by_cached_key(f); }\n")
        self.assertEqual(self.hits(text), [1, 2, 3, 4])

    def test_comments_are_not_code(self):
        text = ("// v.sort_by(f)\n"
                "/* v.sort_by(f)\n"
                "   /* nested v.sort_by(f) */\n"
                "   still a comment v.sort_by(f) */ fn a() { v.sort_by(f) }\n"
                "/// doc: call `.sort_by(` never\n"
                "fn b() {} // v.sort_by(f)\n")
        self.assertEqual(self.hits(text), [4])

    def test_strings_are_not_code_and_do_not_swallow_what_follows(self):
        text = ('fn a() { let s = "v.sort_by(f)"; }\n'
                'fn b() { let s = "an \\" escaped quote v.sort_by(f)"; v.sort_by(g) }\n'
                'fn c() { let s = "ends in a backslash \\\\"; v.sort_by(g) }\n'
                'fn d() { let s = "over\n'
                '   two lines v.sort_by(f)"; }\n'
                "fn e() { v.sort_by(g) }\n")
        self.assertEqual(self.hits(text), [2, 3, 6])

    def test_raw_strings_end_only_at_their_own_fence(self):
        text = ('fn a() { let s = r"v.sort_by(f) \\"; v.sort_by(g) }\n'
                'fn b() { let s = r#"a " quote v.sort_by(f)"#; v.sort_by(g) }\n'
                'fn c() { let s = r##"a "# fence v.sort_by(f)"##; }\n'
                'fn d() { let s = br#"bytes v.sort_by(f)"#; }\n'
                # An identifier that ends in `r` opens an ordinary string.
                'fn e() { let s = attr"v.sort_by(f)"; v.sort_by(g) }\n'
                # `r#name` is a raw identifier, not a string.
                "fn f() { let r#type = 1; v.sort_by(g) }\n")
        self.assertEqual(self.hits(text), [1, 2, 5, 6])

    def test_each_step_of_the_scan_alone(self):
        """One construct to a text. In a longer example a wrong step can
        misread two things and land back on the right answer, and did: these
        five each caught a deliberate fault that the examples above let by."""
        # A block comment nests: the first `*/` does not end it.
        self.assertEqual(self.hits(
            "/* a\n   /* nested */\n   still a comment v.sort_by(f)\n*/\nfn a() { v.sort_by(f) }\n"), [5])
        # A raw string ends at its own fence, not at the first quote.
        self.assertEqual(self.hits('fn c() { let s = r##"a "# fence v.sort_by(f)"##; }\nfn z() {}\n'), [])
        # An identifier ending in `r` opens an ordinary string, whose
        # escaped quote does not close it.
        self.assertEqual(self.hits(
            'fn e() { let s = attr"v.sort_by(f) \\" more"; }\nfn z() { v.sort_by(g) }\n'), [2])
        # A quote and a backslash that no quote follows within a dozen bytes
        # is not a char literal, whatever stands far down the line.
        self.assertEqual(self.hits("m!('\\ is not a char); v.sort_by(f) // it's\n"), [1])
        # A char wider than one byte is still one char: left unread, its
        # closing quote pairs with the next literal's opening one and sets
        # that literal's brace loose.
        self.assertEqual(self.hits(
            "#[cfg(test)]\nmod t {\n    const P: (char, char) = ('é','}');\n    fn t() { v.sort_by(f) }\n}\n"), [])

    def test_a_lifetime_is_not_the_start_of_a_char(self):
        text = ("fn a<'a>(v: &'a mut [u8]) { v.sort_by(f) }\n"
                "fn b() { let c = '{'; let d = '\\''; let e = '\\u{1F600}'; v.sort_by(f) }\n"
                "fn c() { let c = 'é'; let q = '\"'; v.sort_by(f) }\n"
                "fn d() { let c = '\"'; }\n"
                "fn e() { v.sort_by(f) }\n")
        self.assertEqual(self.hits(text), [1, 2, 3, 5])

    def test_test_only_items_are_not_shipping_code(self):
        text = ("#[cfg(test)]\n"
                "mod tests;\n"
                "fn a() { v.sort_by(f) }\n"
                "#[cfg(test)]\n"
                "mod inline {\n"
                "    fn t() { if x { v.sort_by(f) } }\n"
                "    fn u() { v.sort_by(f) }\n"
                "}\n"
                "fn b() { v.sort_by(f) }\n"
                "#[cfg(test)]\n"
                "fn only_in_tests() { v.sort_by(f) }\n"
                "fn c() { v.sort_by(f) }\n"
                "#[cfg(test)] use x::y;\n"
                "fn d() { v.sort_by(f) }\n")
        self.assertEqual(self.hits(text), [3, 9, 12, 14])

    def test_a_brace_in_a_literal_does_not_end_a_test_item_early(self):
        text = ("#[cfg(test)]\n"
                "mod inline {\n"
                '    const OPEN: &str = "}";\n'
                "    const CLOSE: char = '}';\n"
                "    fn t() { v.sort_by(f) }\n"
                "}\n"
                "fn a() { v.sort_by(f) }\n")
        self.assertEqual(self.hits(text), [7])

    def test_line_numbers_survive_everything_blanked_above(self):
        text = "/*\n\n\n*/\n" + '"\n\n"\n' + "#[cfg(test)]\nmod t {\n\n}\n" + "fn a() { v.sort_by(f) }\n"
        self.assertEqual(self.hits(text), [12])

    def test_text_that_is_not_ascii_keeps_its_place(self):
        text = ('fn a() { let s = "naïve — v.sort_by(f)"; }\n'
                "// é v.sort_by(f)\n"
                "fn b() { let naïve = 1; v.sort_by(f) }\n")
        self.assertEqual(self.hits(text), [3])


class TheTreeIsHeldToIt(unittest.TestCase):
    def test_no_shipping_code_calls_a_std_comparator_sort(self):
        """The early word on `shared_sort::tests::shipping_code_sorts_
        through_the_shared_instantiation`."""
        found = lint.workspace_offenders(REPO)
        self.assertEqual(found, [], f"{lint.ADVICE}\n" + "\n".join(found))

    def test_the_walk_reads_the_crate_and_passes_over_real_sorts(self):
        """Not vacuous: the tree is full of these calls where they are
        allowed, and the walk reads the files they are in."""
        files = sorted((REPO / "src").rglob("*.rs"))
        self.assertGreater(len(files), 100)
        read = [path for path in files if lint.is_shipping(path.relative_to(REPO / "src"))]
        self.assertGreater(len(read), 100)
        # Real calls stand in shipping files today, inside `#[cfg(test)]`
        # modules written inline: the blanking is what passes over them.
        spelled = [path for path in read
                   if any(method in path.read_bytes() for method in lint.STD_COMPARATOR_SORTS)]
        self.assertGreaterEqual(len(spelled), 3)
        for path in spelled:
            with self.subTest(file=path.name):
                text = path.read_text(encoding="utf-8")
                self.assertEqual(lint.hits(text), [])
                self.assertIn("#[cfg(test)]", text)

    def test_the_command_names_the_lines_and_fails(self):
        with tempfile.TemporaryDirectory() as folder:
            src = Path(folder) / "src"
            (src / "ai").mkdir(parents=True)
            (src / "bin").mkdir()
            (src / "ai" / "plan.rs").write_text("fn a() {}\nfn b() { v.sort_by_key(f) }\n")
            (src / "ai" / "tests.rs").write_text("fn t() { v.sort_by(f) }\n")
            (src / "bin" / "tool.rs").write_text("fn main() { v.sort_by(f) }\n")
            (src / "clean.rs").write_text("fn a() { v.sort_by_shared(f) }\n")
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = lint.main(["--repo", folder])
            self.assertEqual(code, 1)
            self.assertEqual(err.getvalue().splitlines()[-1], "src/ai/plan.rs:2")
            self.assertIn("sort_by_shared", err.getvalue())
            self.assertIn("shipping_code_sorts_through_the_shared_instantiation", err.getvalue())

            # Named files: only those are read, and one outside src/ is not.
            outside = Path(folder) / "elsewhere.rs"
            outside.write_text("fn a() { v.sort_by(f) }\n")
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(lint.main(["--repo", folder, str(src / "clean.rs"), str(outside)]), 0)
                self.assertEqual(lint.main(["--repo", folder, str(src / "ai" / "plan.rs")]), 1)

            (src / "ai" / "plan.rs").write_text("fn b() { v.sort_by_key_shared(f) }\n")
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(lint.main(["--repo", folder]), 0)
            self.assertIn("no std comparator sort", out.getvalue())

            # Workspace member crate shipping code is checked too.
            ws_src = Path(folder) / "crates" / "civvis-foundation" / "src"
            ws_src.mkdir(parents=True)
            (ws_src / "geo.rs").write_text("fn g() { v.sort_by(f) }\n")
            (ws_src / "shared_sort.rs").write_text("fn s() { v.sort_by(f) }\n")
            ws_err = io.StringIO()
            with contextlib.redirect_stdout(io.StringIO()), contextlib.redirect_stderr(ws_err):
                self.assertEqual(lint.main(["--repo", folder]), 1)
            self.assertEqual(
                ws_err.getvalue().splitlines()[-1],
                "crates/civvis-foundation/src/geo.rs:1",
            )


if __name__ == "__main__":
    unittest.main()
