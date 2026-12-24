#!/usr/bin/env python3
"""The rules fingerprint is computed from the data files as the engine does.

Two kinds of check. What a value looks like once written is held to what the
JSON crate itself wrote (the pairs below came out of it). Everything else runs
on a small tree made by the test: a `src/rules.rs` with a `DATA_FILES` table,
the files it names, and a `src/rules/tests.rs` with the assertion.
"""

from __future__ import annotations

import contextlib
import io
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))

import rules_fingerprint as rules  # noqa: E402

# Each pair is a JSON document and what serde_json 1.0.151 (with `float_roundtrip`,
# as `Cargo.toml` asks) wrote back for it from a `Value`: produced by the crate,
# not worked out by hand.
NUMBERS = [
    ('0', '0'),
    ('-0', '-0.0'),
    ('0.0', '0.0'),
    ('-0.0', '-0.0'),
    ('1', '1'),
    ('-1', '-1'),
    ('1.0', '1.0'),
    ('1.5', '1.5'),
    ('-2.25', '-2.25'),
    ('100', '100'),
    ('100.0', '100.0'),
    ('1e2', '100.0'),
    ('1E2', '100.0'),
    ('1e+2', '100.0'),
    ('1.0e2', '100.0'),
    ('0.1', '0.1'),
    ('0.15', '0.15'),
    ('0.3', '0.3'),
    ('2.675', '2.675'),
    ('1e15', '1000000000000000.0'),
    ('1e16', '1e+16'),
    ('1e17', '1e+17'),
    ('123456789012345678', '123456789012345678'),
    ('1234567890123456789012', '1.2345678901234568e+21'),
    ('18446744073709551615', '18446744073709551615'),
    ('18446744073709551616', '1.8446744073709552e+19'),
    ('-9223372036854775808', '-9223372036854775808'),
    ('-9223372036854775809', '-9.223372036854776e+18'),
    ('9007199254740993', '9007199254740993'),
    ('9007199254740993.0', '9007199254740992.0'),
    ('0.0001', '0.0001'),
    ('0.00001', '0.00001'),
    ('0.000001', '1e-6'),
    ('0.0000001', '1e-7'),
    ('1e-5', '0.00001'),
    ('1e-6', '1e-6'),
    ('9.99e-5', '0.0000999'),
    ('1.5e-5', '0.000015'),
    ('9.999999e-6', '9.999999e-6'),
    ('1e-7', '1e-7'),
    ('1.2345e-10', '1.2345e-10'),
    ('5e-324', '5e-324'),
    ('1.7976931348623157e308', '1.7976931348623157e+308'),
    ('123456789.123456789', '123456789.12345679'),
    ('0.30000000000000004', '0.30000000000000004'),
    ('1e21', '1e+21'),
    ('1e22', '1e+22'),
    ('1.5e300', '1.5e+300'),
    ('4.9e-324', '5e-324'),
    ('2.2250738585072014e-308', '2.2250738585072014e-308'),
    ('1000000000000000.0', '1000000000000000.0'),
    ('10000000000000000.0', '1e+16'),
    ('999999999999999.9', '999999999999999.9'),
    ('9999999999999998.0', '9999999999999998.0'),
    ('0.000015', '0.000015'),
    ('0.0000150', '0.000015'),
    ('12345678901234567.0', '1.2345678901234568e+16'),
    ('1e0', '1.0'),
    ('1e1', '10.0'),
    ('10', '10'),
    ('10.0', '10.0'),
    ('10.50', '10.5'),
    ('3.0e0', '3.0'),
    ('-1e-5', '-0.00001'),
    ('-1e16', '-1e+16'),
    ('-123.456e2', '-12345.6'),
    ('0e5', '0.0'),
    ('0.0e-5', '0.0'),
    ('-0e0', '-0.0'),
    ('-698.30165', '-698.30165'),
    ('1.9577373031172786e-264', '1.9577373031172786e-264'),
    ('-884.0022', '-884.0022'),
    ('5.745816001913329e+226', '5.745816001913329e+226'),
    ('1.496516389830383e+181', '1.496516389830383e+181'),
    ('5.371515237858201e+211', '5.371515237858201e+211'),
    ('1.1783868422722713e+240', '1.1783868422722713e+240'),
    ('4.986565189284367e-246', '4.986565189284367e-246'),
    ('-2.547040503073357e-156', '-2.547040503073357e-156'),
    ('-1.2180588497424205e-206', '-1.2180588497424205e-206'),
    ('5.1097934998258729e-5', '0.00005109793499825873'),
    ('9.607780235171116e-5', '0.00009607780235171116'),
    ('3.029306041112e-5', '0.00003029306041112'),
    ('-3.771682267503092e-05', '-0.00003771682267503092'),
    ('5.1097934998258729e-5', '0.00005109793499825873'),
    ('3.9339037711492408e-4', '0.00039339037711492406'),
    ('8.335423291762702e-4', '0.0008335423291762702'),
    ('153540110946965095', '153540110946965095'),
    ('909763638706950154', '909763638706950154'),
    ('-1908160640713958', '-1908160640713958'),
    ('5.058e11', '505800000000.0'),
    ('4.266768593e9', '4266768593.0'),
    ('7.1939e10', '71939000000.0'),
]
TEXT_AND_SHAPES = [
    ('"plain"', '"plain"'),
    ('"quote \\" and \\\\ backslash"', '"quote \\" and \\\\ backslash"'),
    ('"tab\\there"', '"tab\\there"'),
    ('"nl\\nx"', '"nl\\nx"'),
    ('"\\u0001\\u001f\\u007f"', '"\\u0001\\u001f\x7f"'),
    ('"caf\\u00e9 \xe9 \xfc \u6f22\u5b57 \U0001f3b2"', '"caf\xe9 \xe9 \xfc \u6f22\u5b57 \U0001f3b2"'),
    ('"\\ud83c\\udfb2"', '"\U0001f3b2"'),
    ('"a/b\\/c"', '"a/b/c"'),
    ('"\\b\\f\\r"', '"\\b\\f\\r"'),
    ('"<>&\'"', '"<>&\'"'),
    ('"\\u2028\\u2029"', '"\u2028\u2029"'),
    ('""', '""'),
    ('{"b":1,"a":2,"\xe9":3,"Z":4,"aa":5,"a b":6,"":7,"B":8,"10":9,"9":10}', '{"":7,"10":9,"9":10,"B":8,"Z":4,"a":2,"a b":6,"aa":5,"b":1,"\xe9":3}'),
    ('{"x":{"z":[1,2.0,{"q":null,"p":true,"o":false}],"y":[]},"w":{}}', '{"w":{},"x":{"y":[],"z":[1,2.0,{"o":false,"p":true,"q":null}]}}'),
    ('{"a":1,"a":2}', '{"a":2}'),
    ('{"k" : [ ] }', '{"k":[]}'),
    ('null', 'null'),
    ('true', 'true'),
    ('[[],[[]],{}]', '[[],[[]],{}]'),
    ('{"\\u00e9":1,"e\\u0301":2,"f":3}', '{"e\u0301":2,"f":3,"\xe9":1}'),
    ('{"\U0001f3b2":1,"\\uffff":2,"z":3}', '{"z":3,"\uffff":2,"\U0001f3b2":1}'),
]

class WrittenAsTheEngineWritesIt(unittest.TestCase):
    def test_every_number_is_written_as_the_crate_wrote_it(self):
        self.assertGreater(len(NUMBERS), 80)
        for given, wrote in NUMBERS:
            with self.subTest(given=given):
                self.assertEqual(rules.written(rules.read(given)), wrote)

    def test_text_keys_and_nesting_are_written_as_the_crate_wrote_them(self):
        for given, wrote in TEXT_AND_SHAPES:
            with self.subTest(given=given):
                self.assertEqual(rules.written(rules.read(given)), wrote)

    def test_the_pairs_cover_each_way_a_number_can_be_laid_out(self):
        wrote = [after for _, after in NUMBERS]
        for shape, example in (
            ("an integer kept as one", "18446744073709551615"),
            ("an integer too large to be one", "1.8446744073709552e+19"),
            ("minus zero", "-0.0"),
            ("the smallest without an exponent", "0.00001"),
            ("the first with a negative exponent", "1e-6"),
            ("sixteen digits before the point", "9999999999999998.0"),
            ("the first with a positive exponent", "1e+16"),
            ("a fraction under an exponent", "1.2345678901234568e+21"),
        ):
            with self.subTest(shape=shape):
                self.assertIn(example, wrote)

    def test_what_is_not_json_is_refused_and_not_guessed(self):
        for given in ("NaN", "[Infinity]", '{"a": -Infinity}'):
            with self.subTest(given=given), self.assertRaises(rules.Unreadable):
                rules.read(given)
        with self.assertRaises(rules.Unreadable):
            rules.written({"a": (1, 2)})

    def test_the_hash_is_fnv_1a_in_64_bits(self):
        """The published test values of the function."""
        self.assertEqual(rules.fnv1a64(b""), "fnv1a64:cbf29ce484222325")
        self.assertEqual(rules.fnv1a64(b"a"), "fnv1a64:af63dc4c8601ec8c")
        self.assertEqual(rules.fnv1a64(b"foobar"), "fnv1a64:85944171f73967e8")


TABLE = """\
pub const EARLIER: [(&str, &str); 1] = [("not_rules", include_str!("../../../data/other.json"))];

pub const DATA_FILES: [(&str, &str); {count}] = [
    ("units", include_str!("../../../data/units.json")),
    ("terrains", include_str!("../../../data/terrains.json")),
    (
        "historic_moments",
        include_str!("../../../data/historic_moments.json"),
    ),
];

pub const OTHER: [(&str, &str); 1] = [("not_rules", include_str!("../../../data/other.json"))];
"""

TESTS = """\
#[test]
fn shipped_ruleset_fingerprint_tracks_the_audited_firaxis_rows() {{
    // Moved again by the Warrior's cost.
    assert_eq!(
        Rules::shipped().source_fingerprint(),
        "{pin}"
    );
}}

#[test]
fn another_ledger_keeps_its_own() {{
    assert_eq!(ledger.source_fingerprint(), "fnv1a64:0000000000000000");
}}
"""

FILES = {
    "units": '{"warrior": {"cost": 40.0, "moves": 2}}',
    "terrains": '{"grass": {"food": 2}}',
    "historic_moments": "[]",
}
#: FNV-1a of the three files above as one document, names in order:
#: {"historic_moments":[],"terrains":{"grass":{"food":2}},"units":{"warrior":{"cost":40.0,"moves":2}}}
DOCUMENT = b'{"historic_moments":[],"terrains":{"grass":{"food":2}},"units":{"warrior":{"cost":40.0,"moves":2}}}'


class ATree(unittest.TestCase):
    def setUp(self):
        scratch = tempfile.TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.root = Path(scratch.name)
        (self.root / "crates" / "civvis-rules" / "src" / "rules").mkdir(parents=True)
        (self.root / "data").mkdir()
        (self.root / "crates" / "civvis-rules" / "src" / "rules.rs").write_text(TABLE.format(count=3))
        for name, text in FILES.items():
            (self.root / "data" / f"{name}.json").write_text(text)
        (self.root / "data" / "other.json").write_text('{"never": "read"}')
        self.now = rules.fnv1a64(DOCUMENT)
        self.pin(self.now)

    def pin(self, value: str) -> None:
        (self.root / "crates" / "civvis-rules" / "src" / "rules" / "tests.rs").write_text(TESTS.format(pin=value))

    def data(self, name: str, text: str) -> None:
        (self.root / "data" / f"{name}.json").write_text(text)

    def run_tool(self, *argv: str):
        out, err = io.StringIO(), io.StringIO()
        with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
            verdict = rules.main(list(argv), root=self.root)
        return verdict, out.getvalue(), err.getvalue()


class TheFingerprint(ATree):
    def test_it_is_the_hash_of_the_named_files_as_one_document_in_order(self):
        self.assertEqual(rules.fingerprint(self.root), (self.now, 3))

    def test_how_a_file_is_laid_out_does_not_move_it(self):
        self.data("units", '{\n  "warrior": {\n    "moves": 2,\n    "cost": 4e1\n  }\n}\n')
        self.assertEqual(rules.fingerprint(self.root)[0], self.now)

    def test_what_a_file_says_does(self):
        for name, text in (("units", '{"warrior": {"cost": 41.0, "moves": 2}}'),
                           # The engine tells 40 from 40.0, so this does too.
                           ("units", '{"warrior": {"cost": 40, "moves": 2}}'),
                           ("terrains", '{"grass": {"food": 2}, "plains": {}}'),
                           ("historic_moments", "[null]")):
            with self.subTest(text=text):
                before = (self.root / "data" / f"{name}.json").read_text()
                self.data(name, text)
                self.assertNotEqual(rules.fingerprint(self.root)[0], self.now)
                self.data(name, before)

    def test_a_file_the_table_does_not_name_is_not_part_of_it(self):
        self.data("other", '{"now": "different"}')
        self.assertEqual(rules.fingerprint(self.root)[0], self.now)

    def test_a_table_it_cannot_read_whole_is_an_error_and_not_a_smaller_hash(self):
        source = self.root / "crates" / "civvis-rules" / "src" / "rules.rs"
        source.write_text(TABLE.format(count=4))
        with self.assertRaisesRegex(rules.Unreadable, "declares 4 data files and this reads 3"):
            rules.fingerprint(self.root)
        source.write_text("pub const FILES: [&str; 0] = [];\n")
        with self.assertRaisesRegex(rules.Unreadable, "no longer has the `DATA_FILES` table"):
            rules.fingerprint(self.root)

    def test_a_missing_or_broken_file_is_named(self):
        self.data("terrains", '{"grass": ')
        with self.assertRaisesRegex(rules.Unreadable, r"data/terrains\.json is not JSON"):
            rules.fingerprint(self.root)
        (self.root / "data" / "terrains.json").unlink()
        with self.assertRaisesRegex(rules.Unreadable, r"cannot read .*terrains\.json"):
            rules.fingerprint(self.root)


class FromTheCommandLine(ATree):
    def test_a_pin_that_agrees_is_said_and_passes(self):
        self.assertEqual(self.run_tool(), (
            0, f"rules fingerprint: {self.now} (3 data files; the pin in {rules.PIN_FILE} agrees)\n", ""))

    def test_a_pin_that_differs_fails_and_says_both_values_and_what_to_run(self):
        self.pin("fnv1a64:1111111111111111")
        verdict, said, errors = self.run_tool()
        self.assertEqual((verdict, errors), (1, ""))
        lines = said.splitlines()
        self.assertEqual(lines[0], f"FAIL: the shipped rules data fingerprints as {self.now}, "
                                   f"and {rules.PIN_FILE} pins fnv1a64:1111111111111111")
        self.assertIn("`python3 tools/rules_fingerprint.py --write`", lines[1])
        self.assertIn("git diff origin/main... -- data/", lines[2])
        self.assertEqual(len(lines), 4)
        # And it wrote nothing.
        self.assertIn("fnv1a64:1111111111111111", (self.root / rules.PIN_FILE).read_text())

    def test_write_puts_the_value_in_that_assertion_and_changes_nothing_else(self):
        self.pin("fnv1a64:1111111111111111")
        verdict, said, _ = self.run_tool("--write")
        self.assertEqual(verdict, 0)
        self.assertEqual(said.splitlines()[0],
                         f"{rules.PIN_FILE} now pins {self.now} (it pinned fnv1a64:1111111111111111)")
        self.assertEqual((self.root / rules.PIN_FILE).read_text(), TESTS.format(pin=self.now))
        self.assertEqual(self.run_tool()[0], 0)

    def test_write_with_nothing_to_write_leaves_the_file_alone(self):
        path = self.root / rules.PIN_FILE
        before = path.stat().st_mtime_ns
        verdict, said, _ = self.run_tool("--write")
        self.assertEqual((verdict, path.stat().st_mtime_ns), (0, before))
        self.assertIn(f"the pin in {rules.PIN_FILE} agrees", said)

    def test_two_pins_or_none_are_an_error_whichever_was_asked(self):
        """A file left with both sides of a merge holds two."""
        tests = self.root / rules.PIN_FILE
        one = TESTS.format(pin="fnv1a64:1111111111111111")
        for text, count in ((one + one, 2), ("#[test]\nfn nothing() {}\n", 0)):
            tests.write_text(text)
            for argv in ((), ("--write",)):
                with self.subTest(count=count, argv=argv):
                    verdict, said, errors = self.run_tool(*argv)
                    self.assertEqual((verdict, said), (2, ""))
                    self.assertIn(f"holds {count} assertions", errors)
                    self.assertEqual(tests.read_text(), text)

    def test_a_tree_it_cannot_read_is_an_error_in_one_line(self):
        (self.root / "data" / "units.json").unlink()
        verdict, said, errors = self.run_tool()
        self.assertEqual((verdict, said, len(errors.splitlines())), (2, "", 1))
        self.assertTrue(errors.startswith("ERROR: cannot read "))
        (self.root / rules.PIN_FILE).unlink()
        self.data("units", FILES["units"])
        self.assertEqual(self.run_tool()[2], f"ERROR: cannot read {rules.PIN_FILE}: No such file or directory\n")

    def test_anything_else_is_a_usage_error(self):
        for argv in (["--check"], ["--write", "--write"], ["data"]):
            with self.subTest(argv=argv):
                verdict, said, errors = self.run_tool(*argv)
                self.assertEqual((verdict, said, errors), (2, "", "usage: rules_fingerprint.py [--write]\n"))


class ThisRepository(unittest.TestCase):
    """The tool still reads the real tree. Whether the pin agrees is not asked
    here: the gate's `repository-ratchets` job asks, on the same run as the
    Rust assertion, and a second refusal of the same change would say nothing
    new."""

    def test_it_finds_every_data_file_the_table_declares_and_one_pin(self):
        value, count = rules.fingerprint(rules.ROOT)
        self.assertRegex(value, r"^fnv1a64:[0-9a-f]{16}$")
        self.assertGreaterEqual(count, 31)
        self.assertRegex(rules.pinned(rules.ROOT)[1], r"^fnv1a64:[0-9a-f]{16}$")

    def test_the_gate_asks_it_before_anything_is_built(self):
        workflow = (rules.ROOT / ".github" / "workflows" / "tests.yml").read_text()
        ratchets = workflow.split("\n  repository-ratchets:\n", 1)[1].split("\n  rust-target-tests:\n", 1)[0]
        self.assertIn("\n        run: python3 tools/rules_fingerprint.py\n", ratchets)
        self.assertNotIn("cargo", "".join(
            line for line in ratchets.splitlines() if line.lstrip().startswith("run:")))


if __name__ == "__main__":
    unittest.main()
