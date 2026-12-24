"""Tests for `wasm_gene_prune.py`: what the browser build may compile out."""

from __future__ import annotations

import bisect
import pathlib
import re
import sys
import tempfile
import textwrap
import unittest
import unittest.mock

sys.path.insert(0, str(pathlib.Path(__file__).resolve().parent))
import wasm_gene_prune as prune  # noqa: E402

ROOT = pathlib.Path(__file__).resolve().parents[1]

# Filler rows: the analysis refuses a registry it read under 100 rows of.
FILLER = 100


def crate(files: dict[str, str]) -> pathlib.Path:
    root = pathlib.Path(tempfile.mkdtemp(prefix="civvis-prune-"))
    for name, text in files.items():
        path = root / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(textwrap.dedent(text), encoding="utf-8")
    (root / "data").mkdir(exist_ok=True)
    (root / "mods").mkdir(exist_ok=True)
    return root


def registry(rows: list[tuple[str, str, str]], deployed: list[str]) -> str:
    lines = [
        f'    Gene {{ tag: "{tag}", field: "{field}", kind: Kind::{kind}, '
        f"enable: AdvancedAi::enable_{field}, disable: AdvancedAi::disable_{field} }},"
        for tag, field, kind in rows
    ]
    lines += [
        f'    Gene {{ tag: "filler-{n}", field: "filler_{n}", kind: Kind::Repair(Axis::War), '
        f"enable: AdvancedAi::enable_filler_{n}, disable: AdvancedAi::disable_filler_{n} }},"
        for n in range(FILLER)
    ]
    genome = ", ".join(f'"{tag}"' for tag in deployed)
    return ("pub const GENES: &[Gene] = &[\n" + "\n".join(lines) + "\n];\n"
            f"pub const DEPLOYMENT_GENOME: &[&str] = &[{genome}];\n")


SITE = 'pub const SITE_EXPERIMENT_GENES: &[&str] = &["site-gene"];\n'

ROWS = [
    ("plain-gene", "plain_gene", "OptIn"),
    ("deployed-gene", "deployed_gene", "OptIn"),
    ("site-gene", "site_gene", "OptIn"),
    ("named-gene", "named_gene", "OptIn"),
    ("runtime-gene", "runtime_gene", "OptIn"),
    ("tuple-gene", "tuple_gene", "OptIn"),
    ("called-gene", "called_gene", "OptIn"),
    ("shared-name", "shared_name", "OptIn"),
    ("borrowed-gene", "borrowed_gene", "OptIn"),
    ("literal-gene", "literal_gene", "OptIn"),
]

ADVANCED = """\
    //! The agent.
    pub struct AdvancedAi {
        pub(crate) plain_gene: bool,
        pub(crate) deployed_gene: bool,
        pub(crate) site_gene: bool,
        pub(crate) named_gene: bool,
        pub(crate) runtime_gene: bool,
        pub(crate) tuple_gene: bool,
        pub(crate) called_gene: bool,
        pub(crate) shared_name: bool,
        pub(crate) borrowed_gene: bool,
        pub(crate) literal_gene: bool,
    }
    pub struct Report {
        pub shared_name: bool,
    }
    macro_rules! toggles {
        ($($($flag:ident).+ => $enable:ident, $disable:ident;)*) => {};
    }
    impl AdvancedAi {
        toggles! {
            base.plain_gene => enable_plain_gene_too, disable_plain_gene_too;
        }
    }
    impl AdvancedAi {
        pub fn new() -> Self {
            AdvancedAi { plain_gene: false, literal_gene: true, ..Default::default() }
        }
        pub fn enable_plain_gene(&mut self) {
            self.plain_gene = true;
        }
        fn turn(&mut self, science: bool) -> u32 {
            let mut score = 0;
            if self.plain_gene && self.deployed_gene {
                score += 1;
            }
            if self.plain_gene.then_some(()).is_some() || !self.site_gene {
                score += 2;
            }
            let note = "self.plain_gene stays in a string";
            // self.plain_gene stays in a comment
            self.runtime_gene = self.runtime_gene || science;
            let saved = (self.tuple_gene, self.plain_gene);
            (self.tuple_gene, self.borrowed_gene) = (saved.0, false);
            std::mem::swap(&mut self.borrowed_gene, &mut true.clone());
            self.enable_called_gene();
            let _ = (note, self.named_gene, self.shared_name, self.literal_gene);
            score
        }
    }
    #[cfg(test)]
    mod tests {
        fn reads(ai: &super::AdvancedAi) -> bool {
            ai.plain_gene
        }
    }
"""

OTHER = """\
    //! Something that seats a gene by name.
    pub fn roster() -> &'static [&'static str] {
        &["named-gene"]
    }
"""


class PruneRules(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        cls.root = crate({
            "src/ai/advanced/genes.rs": registry(ROWS, ["deployed-gene"]),
            "src/ai/advanced/site_deployment.rs": SITE,
            "src/ai/advanced.rs": ADVANCED,
            "src/strategies.rs": OTHER,
        })
        cls.result = prune.analyse(cls.root)
        cls.pruned = set(cls.result["pruned"])
        cls.kept = cls.result["kept"]

    def test_a_gene_nothing_can_turn_on_is_pruned(self):
        self.assertEqual(self.pruned, {"plain_gene"}, self.kept)

    def test_every_other_way_on_keeps_the_gene(self):
        expected = {
            "deployed_gene": "DEPLOYMENT_GENOME",
            "site_gene": "SITE_EXPERIMENT_GENES",
            "named_gene": "named elsewhere",
            "runtime_gene": "written outside its toggle",
            "tuple_gene": "assigned through a tuple",
            "called_gene": "called outside the registry",
            "shared_name": "also a field of Report",
            "borrowed_gene": "assigned through a tuple",
            "literal_gene": "`literal_gene: true`",
        }
        for field, reason in expected.items():
            with self.subTest(field=field):
                self.assertIn(reason, self.kept.get(field, ""), self.kept.get(field))

    def test_only_shipping_reads_become_false(self):
        changed, reads = prune.rewrite(self.root, self.result["pruned"])
        text = changed[self.root / "src/ai/advanced.rs"]
        self.assertEqual(reads, 3)
        self.assertIn("if false && self.deployed_gene {", text)
        self.assertIn("if false.then_some(()).is_some() || !self.site_gene {", text)
        self.assertIn("let saved = (self.tuple_gene, false);", text)
        # The toggle still sets it; strings, comments and tests are untouched.
        self.assertIn("self.plain_gene = true;", text)
        self.assertIn('"self.plain_gene stays in a string"', text)
        self.assertIn("// self.plain_gene stays in a comment", text)
        self.assertIn("        ai.plain_gene\n", text)
        self.assertIn("plain_gene: false,", text)
        # A `toggles!` entry names the flag; it is not a read.
        self.assertIn("base.plain_gene => enable_plain_gene_too", text)

    def test_an_unreadable_registry_changes_nothing(self):
        root = crate({"src/ai/advanced/genes.rs": "pub const GENES: &[Gene] = &[];\n",
                      "src/ai/advanced/site_deployment.rs": SITE,
                      "src/ai/advanced.rs": ADVANCED})
        before = (root / "src/ai/advanced.rs").read_text()
        self.assertEqual(prune.main([str(root)]), 0)
        self.assertEqual((root / "src/ai/advanced.rs").read_text(), before)


class TheRealCrate(unittest.TestCase):
    """The rules hold on the source this checkout would publish."""

    @classmethod
    def setUpClass(cls):
        cls.result = prune.analyse(ROOT)

    def test_most_genes_no_browser_seat_turns_on_are_pruned(self):
        # A share, because each publication and each removed gene moves the
        # count: at "more than 300" a batch that turned three more genes on
        # than off failed here (#8459, 2026-12-22: 299). It was 303 of 328.
        genes = (ROOT / "src/ai/advanced/genes.rs").read_text(encoding="utf-8")
        site = (ROOT / "src/ai/advanced/site_deployment.rs").read_text(encoding="utf-8")
        seated = prune.string_list(genes, "DEPLOYMENT_GENOME") | prune.string_list(
            site, "SITE_EXPERIMENT_GENES")
        free = [tag for tag, _, kind, _ in prune.registry(ROOT) if kind == "OptIn" and tag not in seated]
        self.assertGreater(len(free), 0)
        self.assertGreater(len(self.result["pruned"]), 0.8 * len(free))

    def test_flags_a_seat_switches_on_mid_turn_are_kept(self):
        # Both are set in `take_turn_inner` from the seat's specialization;
        # pruning them changed six-civ games on 2026-11-18.
        for field in ("science_building_first", "first_research_building_reserve"):
            with self.subTest(field=field):
                self.assertNotIn(field, self.result["pruned"])

    def test_nothing_the_browser_seats_is_pruned(self):
        genes = (ROOT / "src/ai/advanced/genes.rs").read_text(encoding="utf-8")
        site = (ROOT / "src/ai/advanced/site_deployment.rs").read_text(encoding="utf-8")
        seated = prune.string_list(genes, "DEPLOYMENT_GENOME") | prune.string_list(
            site, "SITE_EXPERIMENT_GENES")
        pruned_tags = {tag for tag, _ in self.result["pruned"].values()}
        self.assertFalse(seated & pruned_tags, sorted(seated & pruned_tags))

    def test_only_opt_in_rows_are_candidates(self):
        kinds = {tag: kind for tag, _, kind, _ in prune.registry(ROOT)}
        for tag, _ in self.result["pruned"].values():
            self.assertEqual(kinds[tag], "OptIn", tag)


LEDGER_ROWS = [
    ("cleared-new", "cleared_new", "OptIn"),
    ("cleared-old", "cleared_old", "OptIn"),
    ("family-gene", "family_gene", "OptIn"),
    ("ledger-named", "ledger_named", "OptIn"),
    ("both-named", "both_named", "OptIn"),
    ("deployed-old", "deployed_old", "OptIn"),
]

LEDGER_SEAT = """\
    pub struct AdvancedAi {
        pub(crate) cleared_new: bool,
        pub(crate) cleared_old: bool,
        pub(crate) family_gene: bool,
        pub(crate) ledger_named: bool,
        pub(crate) both_named: bool,
        pub(crate) deployed_old: bool,
    }
    impl AdvancedAi {
        fn turn(&self) -> bool {
            self.cleared_new || self.cleared_old || self.family_gene || self.ledger_named
                || self.both_named || self.deployed_old
        }
    }
"""

LEDGER = """\
    //! The ledger: which genes a gene switches off, and one that it seats.
    const MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES: &[&str] = &[
        "family-gene", // one version at a time
    ];

    pub fn mutually_exclusive_family(tag: &str) -> Option<&'static str> {
        MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES.iter().copied().find(|family| *family == tag)
    }

    pub(crate) fn cleared_treatments(tag: &str) -> &'static [&'static str] {
        match tag {
            "cleared-new" => &["cleared-old", "both-named"],
            "deployed-old" => {
                &["cleared-old"]
            }
            _ => &[],
        }
    }

    pub fn operator_pins() -> &'static [&'static str] {
        &["ledger-named"]
    }
"""

ROSTER = """\
    //! Something that seats a gene by name. This file is not the ledger, so
    //! where the ledger's tables begin and end says nothing about it: the
    //! name below sits at an offset that is inside a table over there, and
    //! this paragraph is as long as it is to put it there. A roster row is
    //! how a rated agent is seated on civvis.ai, so what it names stays.
    pub fn roster() -> &'static [&'static str] {
        &["both-named"]
    }
"""


def ledger_crate(ledger: str = LEDGER, **more: str) -> dict:
    root = crate({
        "src/ai/advanced/genes.rs": registry(LEDGER_ROWS, ["deployed-old"]),
        "src/ai/advanced/site_deployment.rs": SITE,
        "src/ai/advanced.rs": LEDGER_SEAT,
        "src/ai/advanced/gene_ledger.rs": ledger,
        "src/strategies.rs": ROSTER,
        **more,
    })
    return prune.analyse(root)


class NamedOnlyWhereAGeneIsSwitchedOff(unittest.TestCase):
    """`OFF_ONLY_ITEMS`: a gene the two off-only tables name, and nothing
    else does, is as unreachable in a browser as one nothing names."""

    OFF_ONLY = {"cleared_new", "cleared_old", "family_gene"}

    def test_such_a_gene_is_pruned_and_one_named_anywhere_else_is_kept(self):
        result = ledger_crate()
        # In a match arm, in what an arm answers, in the family list.
        self.assertEqual(set(result["pruned"]), self.OFF_ONLY, result["kept"])
        # Named in the same file, outside the two items.
        self.assertIn("named elsewhere", result["kept"]["ledger_named"])
        # Named in a table and by a roster: the roster may seat it.
        self.assertIn("named elsewhere", result["kept"]["both_named"])
        at = textwrap.dedent(ROSTER).index('"both-named"')
        start, end = prune.item_span(prune.blank(textwrap.dedent(LEDGER)), "fn cleared_treatments")
        self.assertTrue(start <= at < end, (start, at, end))
        # Named in a table and deployed.
        self.assertIn("DEPLOYMENT_GENOME", result["kept"]["deployed_old"])

    def test_before_the_exception_every_one_of_them_was_kept(self):
        with unittest.mock.patch.object(prune, "OFF_ONLY_ITEMS", {}):
            result = ledger_crate()
        self.assertEqual(set(result["pruned"]), set())
        for field in self.OFF_ONLY:
            self.assertIn("named elsewhere", result["kept"][field])

    def test_a_table_that_is_not_where_it_was_excepts_nothing(self):
        cases = {
            "the function was renamed": LEDGER.replace("fn cleared_treatments(", "fn cleared_versions("),
            "there are two of that name": LEDGER + (
                "    pub struct Other;\n    impl Other {\n"
                "        fn cleared_treatments(&self) -> u8 { 0 }\n    }\n"),
            "the function does not close": LEDGER.replace("        _ => &[],\n        }\n    }\n", "        _ => &[],\n        }\n", 1),
        }
        for label, ledger in cases.items():
            with self.subTest(label):
                result = ledger_crate(ledger)
                for field in ("cleared_new", "cleared_old"):
                    self.assertIn("named elsewhere", result["kept"].get(field, ""), result["pruned"])
                # The other table is still where it was.
                if label != "the function does not close":
                    self.assertIn("family_gene", result["pruned"])
        renamed = ledger_crate(LEDGER.replace(
            "MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES", "ONE_VERSION_AT_A_TIME"))
        self.assertIn("named elsewhere", renamed["kept"]["family_gene"])
        self.assertIn("cleared_new", renamed["pruned"])

    def test_a_table_of_that_name_in_another_file_is_not_the_table(self):
        elsewhere = LEDGER.replace('&["ledger-named"]', "&[]")
        result = ledger_crate("//! Nothing here.\n", **{"src/ai/advanced/other_ledger.rs": elsewhere})
        self.assertEqual(set(result["pruned"]), {"ledger_named"})
        for field in self.OFF_ONLY:
            self.assertIn("named elsewhere", result["kept"][field])

    def test_where_an_item_ends(self):
        code = prune.blank(textwrap.dedent(LEDGER))
        text = textwrap.dedent(LEDGER)
        start, end = prune.item_span(code, "fn cleared_treatments")
        self.assertTrue(text[start:].startswith("fn cleared_treatments(tag: &str)"))
        # The brace that closes the body: past the signature's brackets, the
        # match and the arm that has a block of its own.
        self.assertTrue(text[start:end].endswith("        _ => &[],\n    }\n}"), text[start:end][-40:])
        start, end = prune.item_span(code, "const MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES")
        self.assertTrue(text[start:end].endswith('"family-gene", // one version at a time\n];'))
        # The use of the constant's name inside a function is not a second one.
        self.assertEqual(text.count("MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES"), 2)
        for head, source in (
                ("fn cleared", "fn cleared_treatments() {}"),            # A longer name.
                ("fn gone", "fn here() {}"),
                ("fn twice", "fn twice() {} fn twice() {}"),
                ("fn open", "fn open() { if x { y }"),
                ("const OPEN", "const OPEN: &[&str] = &[\"a\""),
                ("fn shut", "fn shut() ) (;")):
            with self.subTest(head=head):
                self.assertIsNone(prune.item_span(prune.blank(source), head))
        self.assertEqual(prune.item_span("fn declared(a: [u8; 2]);", "fn declared"), (0, 24))


class TheRealTablesAreOffOnly(unittest.TestCase):
    """What makes `OFF_ONLY_ITEMS` sound, held on the source this checkout
    would publish. If one of these fails, the exception has to be thought
    through again before the test is changed: a table that can put a tag
    INTO a genome is a way to switch a gene on by name, and every gene it
    names must go back to being kept."""

    @classmethod
    def setUpClass(cls):
        cls.source = prune.Source(ROOT)
        cls.ledger = ROOT / "src/ai/advanced/gene_ledger.rs"
        cls.strategies = ROOT / "src/strategies.rs"

    def callers(self, pattern: str) -> set[tuple[str, str]]:
        """(file, enclosing function) of every match in shipping code, the
        two tables' own text apart."""
        found = set()
        tables = prune.off_only_spans(self.source)
        for path, code in self.source.code.items():
            fns = [(match.start(), match.group(1)) for match in re.finditer(r"\bfn\s+(\w+)", code)]
            starts = [start for start, _ in fns]
            for match in re.finditer(pattern, code):
                if any(start <= match.start() < end for start, end in tables.get(path, ())):
                    continue
                at = bisect.bisect_right(starts, match.start()) - 1
                found.add((path.relative_to(ROOT / "src").as_posix(), fns[at][1] if at >= 0 else ""))
        return found

    def test_both_tables_are_where_the_tool_looks(self):
        spans = prune.off_only_spans(self.source)
        self.assertEqual(list(spans), [self.ledger])
        text = self.source.files[self.ledger]
        pieces = sorted(text[start:end] for start, end in spans[self.ledger])
        self.assertEqual(len(pieces), sum(len(heads) for heads in prune.OFF_ONLY_ITEMS.values()))
        self.assertTrue(pieces[0].startswith("const MUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES: &[&str] = &["))
        self.assertTrue(pieces[0].endswith("];"))
        self.assertTrue(pieces[1].startswith("fn cleared_treatments(tag: &str) -> &'static [&'static str] {"))
        self.assertIn("    match tag {\n", pieces[1])
        self.assertTrue(pieces[1].endswith("\n}"))
        for piece in pieces:
            self.assertGreater(len(re.findall(r'"[a-z0-9][a-z0-9-]*"', piece)), 20)
            self.assertNotIn("\nfn ", piece[1:])        # One item, not the rest of the file.
            self.assertNotIn("\npub ", piece)

    def test_only_two_functions_read_them(self):
        ledger = "ai/advanced/gene_ledger.rs"
        self.assertEqual(self.callers(r"\bcleared_treatments\b"), {
            (ledger, "active_treatment_versions"),
            ("strategies.rs", "genes_on")})
        self.assertEqual(self.callers(r"\bMUTUALLY_EXCLUSIVE_TREATMENT_FAMILY_BASES\b"), {
            (ledger, "mutually_exclusive_family")})
        self.assertEqual(self.callers(r"\bmutually_exclusive_family\("), {
            (ledger, "mutually_exclusive_family"),
            (ledger, "active_treatment_versions"),
            ("strategies.rs", "genes_on")})

    def test_and_those_two_only_take_tags_out_of_a_list(self):
        ledger = self.source.files[self.ledger]
        settle = ledger[ledger.index("pub fn active_treatment_versions<"):]
        settle = settle[:settle.index("\n}\n") + 3]
        # What the tables answer goes into `inactive`, and `inactive` is only
        # ever what is taken out of the tags that came in.
        self.assertIn("        inactive.extend(cleared_treatments(tag).iter().copied());\n", settle)
        self.assertIn("            if let Some(old) = winners.insert(family, tag) {\n"
                      "                inactive.insert(old);\n", settle)
        self.assertTrue(settle.endswith("    tags.retain(|tag| !inactive.contains(tag));\n    tags\n}\n"),
                        settle[-80:])
        self.assertEqual(settle.count("tags.push("), 0)
        self.assertEqual(settle.count("tags.extend("), 0)
        strategies = self.source.files[self.strategies]
        seat = strategies[strategies.index("pub fn genes_on("):]
        seat = seat[:seat.index("\n}\n") + 3]
        self.assertIn("                on.retain(|held| mutually_exclusive_family(held) != Some(family));\n", seat)
        self.assertIn("                let cleared = cleared_treatments(tag);\n"
                      "                if !cleared.is_empty() {\n"
                      "                    on.retain(|held| !cleared.contains(held));\n", seat)
        # The one tag that is switched on is the one that was asked for.
        self.assertEqual(seat.count("on.push("), 1)
        self.assertIn("            if !on.contains(&tag) {\n                on.push(tag);\n", seat)
        self.assertEqual(seat.count("on.extend("), 0)

    def test_what_the_exception_leaves_out_of_the_browser(self):
        with unittest.mock.patch.object(prune, "OFF_ONLY_ITEMS", {}):
            before = prune.analyse(ROOT)
        after = prune.analyse(ROOT)
        self.assertLessEqual(set(before["pruned"]), set(after["pruned"]))
        more = set(after["pruned"]) - set(before["pruned"])
        # Some fields only the tables name; the count falls as genes are cut.
        self.assertGreaterEqual(len(more), 10, sorted(more))
        # Every one of them was kept for being named, and for nothing else.
        for field in more:
            self.assertEqual(before["kept"][field], "named elsewhere in shipping code or data")
        # And is named in one of the two tables.
        text = self.source.files[self.ledger]
        tables = "".join(text[start:end] for start, end in prune.off_only_spans(self.source)[self.ledger])
        for field in more:
            tag = after["pruned"][field][0]
            self.assertIn(f'"{tag}"', tables, tag)


class Scanner(unittest.TestCase):
    def test_literals_and_comments_blank_but_keep_offsets(self):
        text = 'let a = "x { y"; let c = \'{\'; // }\nlet r = r#"q"#; fn f<\'a>() {}\n'
        code = prune.blank(text)
        self.assertEqual(len(code), len(text))
        self.assertEqual(code.count("\n"), text.count("\n"))
        self.assertEqual(code.count("{"), 1)
        self.assertIn("fn f<'a>() {}", code)

    def test_a_test_item_is_not_shipping_code(self):
        code = prune.shipping(prune.blank(
            "fn a() { x.f }\n#[cfg(test)]\nmod tests;\n#[cfg(test)]\nmod t { fn b() { x.f } }\n"))
        self.assertEqual(len(re.findall(r"x\.f", code)), 1)

    def test_tags_quoted_only_in_comments_or_cfg_test_are_pruned(self):
        rows = [
            ("comment-gene", "comment_gene", "OptIn"),
            ("block-comment-gene", "block_comment_gene", "OptIn"),
            ("test-only-gene", "test_only_gene", "OptIn"),
            ("raw-lit-gene", "raw_lit_gene", "OptIn"),
            ("shipping-gene", "shipping_gene", "OptIn"),
        ]
        seat = """\
            pub struct AdvancedAi {
                pub(crate) comment_gene: bool,
                pub(crate) block_comment_gene: bool,
                pub(crate) test_only_gene: bool,
                pub(crate) raw_lit_gene: bool,
                pub(crate) shipping_gene: bool,
            }
            impl AdvancedAi {
                fn turn(&self) -> bool {
                    self.comment_gene || self.block_comment_gene || self.test_only_gene
                        || self.raw_lit_gene || self.shipping_gene
                }
            }
        """
        other = """\
            //! Doc comment mentioning "comment-gene" does not enable it.
            /* Block comment mentioning "block-comment-gene" does not enable it. */
            pub fn active() -> (&'static str, &'static str) {
                // Inline comment mentioning "comment-gene".
                ("shipping-gene", r#"{"tag":"raw-lit-gene"}"#)
            }
            #[cfg(test)]
            mod tests {
                const TAG: &str = "test-only-gene";
            }
        """
        root = crate({
            "src/ai/advanced/genes.rs": registry(rows, []),
            "src/ai/advanced/site_deployment.rs": SITE,
            "src/ai/advanced.rs": seat,
            "src/strategies.rs": other,
        })
        result = prune.analyse(root)
        self.assertEqual(
            set(result["pruned"]),
            {"comment_gene", "block_comment_gene", "test_only_gene"},
            result["kept"],
        )
        self.assertIn("named elsewhere", result["kept"]["shipping_gene"])
        self.assertIn("named elsewhere", result["kept"]["raw_lit_gene"])


if __name__ == "__main__":
    unittest.main()
