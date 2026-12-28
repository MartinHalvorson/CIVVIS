#!/usr/bin/env python3
"""The audits in civvis_inert.py find what they say they find.

Each of these is a scrape, and a scrape that quietly stops matching reports a
clean repository. So each is tested on a planted defect, and the real tree is
checked for the floor a working scrape must clear.
"""

from __future__ import annotations

import json
import tempfile
import unittest
from pathlib import Path

import civvis_inert as inert


def tree(files: dict[str, str]) -> tempfile.TemporaryDirectory:
    holder = tempfile.TemporaryDirectory()
    for name, text in files.items():
        path = Path(holder.name) / name
        path.parent.mkdir(parents=True, exist_ok=True)
        path.write_text(text, encoding="utf-8")
    return holder


class DuplicateKeys(unittest.TestCase):
    def test_a_key_written_twice_is_named_with_its_file(self):
        with tree({"a.json": '{"moai": {"x": 1}, "moai": {"x": 2}}'}) as root:
            self.assertEqual(inert.duplicate_keys(Path(root)), ["a.json: moai"])

    def test_a_nested_duplicate_counts(self):
        with tree({"a.json": '{"moai": {"x": 1, "x": 2}}'}) as root:
            self.assertEqual(inert.duplicate_keys(Path(root)), ["a.json: x"])

    def test_the_same_key_in_two_objects_is_fine(self):
        with tree({"a.json": '{"a": {"x": 1}, "b": {"x": 2}}'}) as root:
            self.assertEqual(inert.duplicate_keys(Path(root)), [])

    def test_no_files_is_a_broken_check_not_a_clean_one(self):
        with tempfile.TemporaryDirectory() as root:
            with self.assertRaises(SystemExit):
                inert.duplicate_keys(Path(root))


class ProductionSources(unittest.TestCase):
    def sources(self, files):
        with tree({f"src/{name}": text for name, text in files.items()}) as root:
            return inert.production_sources(Path(root))

    def test_a_crate_ships_too_and_its_test_modules_are_its_own(self):
        with tree({
            "src/a.rs": "#[cfg(test)]\nmod wall;\n",
            "src/wall.rs": "fn w() {}\n",
            "crates/rules/src/lib.rs": "fn r() {}\n",
            "crates/rules/src/wall.rs": "fn w() {}\n",
            "crates/rules/tests/all.rs": "fn t() {}\n",
        }) as root:
            self.assertEqual(
                sorted(inert.production_sources(Path(root))),
                ["crates/rules/src/lib.rs", "crates/rules/src/wall.rs", "src/a.rs"],
            )

    def test_every_shape_of_test_code_is_dropped(self):
        found = self.sources(
            {
                "lib.rs": 'mod shipped;\n#[cfg(test)]\nmod declared;\n#[cfg(test)]\n#[path = "elsewhere/pathed.rs"]\nmod pathed;\n',
                "elsewhere/pathed.rs": 'name!("g");\n',
                "shipped.rs": 'name!("a");\n#[cfg(test)]\nmod inner {\n    name!("b");\n}\n',
                "declared.rs": 'name!("c");\n',
                "game/tests.rs": 'name!("d");\n',
                "game/thing_tests.rs": 'name!("e");\n',
                "game/tests/deep.rs": 'name!("f");\n',
            }
        )
        self.assertEqual(sorted(inert.name_literals(found)), ["a"])

    def test_a_comment_is_not_a_read(self):
        found = self.sources({"lib.rs": '// name!("gone");\nname!("kept");\n'})
        self.assertEqual(sorted(inert.name_literals(found)), ["kept"])


class EffectReads(unittest.TestCase):
    def reads(self, text):
        return sorted(inert.effect_reads({"src/x.rs": text}))

    def test_a_map_lookup_across_lines(self):
        self.assertEqual(self.reads('spec.effects\n    .get("gold")\n'), ["gold"])

    def test_contains_key(self):
        self.assertEqual(self.reads('spec.effects.contains_key("gold")'), ["gold"])

    def test_an_accessor_with_earlier_arguments(self):
        self.assertEqual(self.reads('self.policy_effect(city.owner, "gold_pct")'), ["gold_pct"])

    def test_an_accessor_nobody_listed(self):
        self.assertEqual(self.reads('g.brand_new_effect_lookup(1, "food")'), ["food"])

    def test_a_definition_is_not_a_read(self):
        self.assertEqual(self.reads('fn policy_effect(pid: usize, key: &str) {}'), [])

    def test_a_text_argument_of_a_nested_call_is_not_the_key(self):
        self.assertEqual(self.reads('self.policy_effect(lookup("nope"), other)'), [])

    def test_a_resolution_id_is_not_an_effect(self):
        self.assertEqual(self.reads('g.congress_effect_active("world_ideology")'), [])

    def test_a_format_string_is_skipped_not_misread(self):
        self.assertEqual(self.reads('g.policy_effect(0, "{} bonus")'), [])

    def test_a_key_interned_at_the_call_site(self):
        self.assertEqual(
            self.reads('self.governor_effect(o, id,\n    crate::name!("canal_dam_amenity"),\n)'),
            ["canal_dam_amenity"],
        )

    def test_a_name_inside_a_nested_call_is_not_the_key(self):
        self.assertEqual(self.reads('self.policy_effect(lookup(name!("nope")), other)'), [])

    def test_a_table_of_keys(self):
        table = (
            'fn effect(self) -> Name {\n    match self {\n        Self::Food => name!("trade_food"),\n'
            '        Self::Gold => {\n            name!("trade_gold")\n        }\n    }\n}\n'
        )
        after = 'fn district() -> Name {\n    name!("campus")\n}\n'
        self.assertEqual(self.reads(table + after), ["trade_food", "trade_gold"])
        self.assertEqual(sorted(inert.name_literals({"src/x.rs": table + after})), ["campus"])


class NameLiterals(unittest.TestCase):
    def names(self, text):
        return sorted(inert.name_literals({"src/x.rs": text}))

    def test_a_name_is_read(self):
        self.assertEqual(self.names('g.building_is_family(b, crate::name!("library"))'), ["library"])

    def test_an_effect_key_is_left_to_the_effect_audit(self):
        self.assertEqual(self.names('self.policy_effect(pid, crate::name!("city_amenities"))'), [])

    def test_a_name_beside_a_call_to_a_resolution_is_still_a_name(self):
        self.assertEqual(
            self.names('g.congress_effect_active(name!("luxury_policy"))'), ["luxury_policy"]
        )


class AuditNames(unittest.TestCase):
    def test_an_unknown_name_is_a_problem(self):
        self.assertEqual(
            inert.audit_names("x", {"theater": ["a:1"]}, {"theater_square"}, {}), ["theater"]
        )

    def test_a_waived_name_is_not(self):
        self.assertEqual(inert.audit_names("x", {"unknown": ["a:1"]}, set(), {"unknown": "y"}), [])

    def test_a_waiver_for_a_name_nothing_reads_is_a_problem(self):
        self.assertEqual(inert.audit_names("x", {}, set(), {"gone": "y"}), ["gone"])


class BothRulesets(unittest.TestCase):
    """The game's rules and what others change in them ship together."""

    def test_a_folder_is_read_without_its_manifest(self):
        card = '{"siege": {"effects": {"siege_production_pct": 50}}}'
        manifest = '{"effects": {"name": 1}}'
        with tree({"league/policies.json": card, "league/mod.json": manifest}) as root:
            keys = inert.effect_keys(Path(root) / "league")
            self.assertEqual(keys, {"siege_production_pct": {"league/policies.json"}})
            self.assertIn("siege", inert.data_strings(Path(root) / "league"))

    def test_premier_practice_ships_tree_effects(self):
        tree_file = inert.REPO / "mods/cpl-practice/tree_effects.json"
        self.assertIn(tree_file, inert.rules_files())
        self.assertIn("art_tourism_pct", inert.data_strings())

    def test_the_league_ships_effects_of_its_own(self):
        game, league, *_ = (set(inert.effect_keys(root)) for root in inert.SHIPPED_RULES)
        self.assertGreater(len(game), 500)
        self.assertIn("siege_production_pct", league - game)

    def test_a_prefix_in_a_constant_is_a_consumer(self):
        source = '''
            pub const BUILDING: &str = "building_yield:";
            pub const DISTRICT: &str = "city_yield_with:";
            pub const NOBODYS: &str = "nobody_reads:";
            format!("{BUILDING}{building}:{kind}");
            key.strip_prefix(crate::rules::DISTRICT)?;
        '''
        templates = inert.format_templates(source)
        for key, read in (
            ("building_yield:armory:science", True),
            ("city_yield_with:campus:food", True),
            ("nobody_reads:campus:food", False),
            ("yield_with:campus:food", False),
        ):
            self.assertEqual(any(at.match(key) for at in templates), read, key)


class TheRealTree(unittest.TestCase):
    """Floors: a scrape that broke would otherwise look like a clean tree."""

    @classmethod
    def setUpClass(cls):
        cls.sources = inert.production_sources()

    def test_no_data_file_writes_a_key_twice(self):
        self.assertEqual(inert.duplicate_keys(), [])

    def test_the_name_scrape_still_sees_the_engine(self):
        self.assertGreater(len(inert.name_literals(self.sources)), 100)

    def test_the_effect_scrape_still_sees_the_engine(self):
        self.assertGreater(len(inert.effect_reads(self.sources)), 500)

    def test_the_rules_crate_is_read(self):
        self.assertIn("crates/civvis-rules/src/rules.rs", self.sources)

    def test_test_only_modules_are_not_scanned(self):
        self.assertNotIn("src/game/victory_conditions.rs", self.sources)

    def test_every_waiver_gives_a_reason(self):
        sections = json.loads(inert.WAIVERS.read_text(encoding="utf-8"))
        for section in ("waivers", "names", "effect_reads"):
            for name, reason in sections[section].items():
                self.assertTrue(reason.strip(), f"{section}/{name} has no reason")


if __name__ == "__main__":
    unittest.main()
