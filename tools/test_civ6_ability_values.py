"""The ability audit on small tables of its own, and the committed pairs."""

from __future__ import annotations

import json
import re
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_ability_values as values  # noqa: E402
import civ6_fidelity as fidelity  # noqa: E402

ERAS = fidelity.ERAS


def tables(
    given: dict[str, tuple[str, str]], amounts: dict[str, dict[str, str]],
    asks: dict[str, tuple] | None = None,
) -> dict:
    """A database of its own: ``given`` is who has each modifier, ``amounts`` its
    arguments, ``asks`` the one requirement a modifier has: its type, its arguments
    and, if it matters, its name."""
    out = {name: {} for name in (*values.TABLES, "Modifiers", "ModifierArguments",
                                 "Requirements", "RequirementArguments",
                                 "RequirementSetRequirements")}
    for modifier, (table, owner) in given.items():
        columns = values.TABLES[table]
        row = {columns[0]: owner, columns[1]: modifier}
        out[table][owner, modifier] = row
    for modifier, arguments in amounts.items():
        out["Modifiers"][(modifier,)] = {"ModifierId": modifier, "ModifierType": "DOES"}
        for name, value in arguments.items():
            out["ModifierArguments"][modifier, name] = {
                "ModifierId": modifier, "Name": name, "Value": value,
            }
    for modifier, (kind, arguments, *name) in (asks or {}).items():
        requirement = name[0] if name else f"{modifier}_ASKS"
        out["Modifiers"][(modifier,)]["SubjectRequirementSetId"] = f"{modifier}_SET"
        out["RequirementSets"][(f"{modifier}_SET",)] = {"RequirementSetType": "ALL"}
        out["RequirementSetRequirements"][f"{modifier}_SET", requirement] = {
            "RequirementSetId": f"{modifier}_SET", "RequirementId": requirement,
        }
        out["Requirements"][(requirement,)] = {"RequirementType": kind}
        for argument, value in arguments.items():
            out["RequirementArguments"][requirement, argument] = {"Value": value}
    return out


def worth(database: dict, *modifiers: str, **how):
    pair = values.by(*modifiers, **how)
    return values.worth(database, values.attachments(database), pair, ERAS)


CARD = ("PolicyModifiers", "POLICY_LIMES")


class WhatAnAbilityIsWorth(unittest.TestCase):
    def test_the_amount_in_our_terms(self):
        database = tables(
            {name: CARD for name in ("WALLS", "WEARY", "ENDS", "UNIT", "SIX")},
            {
                "WALLS": {"Amount": "50"}, "WEARY": {"Amount": "-25"},
                "ENDS": {"EndEra": "ERA_CLASSICAL"}, "UNIT": {"UnitType": "UNIT_MUSKETMAN"},
                "SIX": {"Amount": "10,10, 10"},
            },
        )
        self.assertEqual(worth(database, "WALLS"), 50)
        self.assertEqual(worth(database, "WEARY", scale=-1), 25)
        self.assertEqual(worth(database, "ENDS", argument="EndEra"), 1)
        self.assertEqual(worth(database, "UNIT", argument="UnitType"), "musketman")
        self.assertEqual(worth(database, "SIX"), 10)

    def test_several_modifiers_add_up_or_agree(self):
        database = tables(
            {"A": CARD, "B": CARD, "C": CARD},
            {"A": {"Amount": "50"}, "B": {"Amount": "50"}, "C": {"Amount": "25"}},
        )
        self.assertEqual(worth(database, "A", "B", add=True), 100)
        self.assertEqual(worth(database, "A", "B"), 50)
        with self.assertRaisesRegex(ValueError, "A, C differ"):
            worth(database, "A", "C")

    def test_what_nobody_has_is_worth_nothing(self):
        database = tables({"KEPT": CARD}, {"KEPT": {"Amount": "5"}, "LEFT": {"Amount": "5"}})
        self.assertEqual(worth(database, "LEFT"), 0)
        self.assertEqual(worth(database, "KEPT", argument=values.THERE), 1)
        self.assertEqual(worth(database, "LEFT", argument=values.THERE), 0)

    def test_a_modifier_given_by_another_belongs_to_the_same_owner(self):
        database = tables(
            {"GIVES": ("BuildingModifiers", "BUILDING_ORDU")},
            {"GIVES": {"ModifierId": "GIVEN"}, "GIVEN": {"Amount": "3"}},
        )
        self.assertEqual(
            values.attachments(database)["GIVEN"], {("BuildingModifiers", "BUILDING_ORDU")}
        )
        self.assertEqual(worth(database, "GIVEN"), 3)

    def test_one_part_of_the_scale_for_each_modifier(self):
        database = tables(
            {"ONE": CARD, "TWO": CARD}, {"ONE": {"Amount": "2"}, "TWO": {"Amount": "4"}},
        )
        self.assertEqual(worth(database, "ONE", "TWO", scale=(1, 1 / 2)), 2)

    def test_a_number_for_one_condition_is_nothing_without_it(self):
        unasked = tables({"A": CARD}, {"A": {"Amount": "7"}})
        asked = tables(
            {"A": CARD}, {"A": {"Amount": "7"}}, {"A": ("OPPONENT_TAG", {"Tag": "UNIQUE"})}
        )
        for whom in ("OPPONENT_TAG", "UNIQUE"):
            self.assertEqual(worth(unasked, "A", whom=whom), 0)
            self.assertEqual(worth(asked, "A", whom=whom), 7)

    def test_an_ability_nobody_hands_out_is_worth_nothing(self):
        ability = ("UnitAbilityModifiers", "ABILITY_HILLS")
        trait = ("TraitModifiers", "TRAIT_MENELIK")
        amounts = {"HILLS": {"Amount": "4"}, "GIVES": {"AbilityType": "ABILITY_HILLS"}}
        had = tables({"HILLS": ability, "GIVES": trait}, amounts)
        gone = tables({"HILLS": ability}, amounts)
        self.assertEqual(worth(had, "HILLS", given_by="GIVES"), 4)
        self.assertEqual(worth(gone, "HILLS", given_by="GIVES"), 0)
        self.assertEqual(worth(had, "HILLS", owner="ABILITY_HILLS"), 4)
        self.assertEqual(worth(had, "HILLS", owner="ABILITY_OTHER"), 0)

    def test_which_units_an_ability_reaches(self):
        database = tables({}, {})
        for ability in ("A", "B"):
            database["TypeTags"][ability, "CLASS_MELEE"] = {}
        database["TypeTags"]["A", "CLASS_RECON"] = {}
        self.assertEqual(worth(database, "A", "B", tagged="CLASS_MELEE"), 1)
        self.assertEqual(worth(database, "A", "B", tagged="CLASS_RANGED"), 0)
        with self.assertRaisesRegex(ValueError, "A, B differ about CLASS_RECON"):
            worth(database, "A", "B", tagged="CLASS_RECON")

    def test_a_renamed_argument_is_an_error_and_not_a_zero(self):
        database = tables({"A": CARD}, {"A": {"Percent": "50"}})
        with self.assertRaisesRegex(KeyError, "A has no Amount"):
            worth(database, "A")


class MoreThanTheAmount(unittest.TestCase):
    """``LIMES_WALLSPRODUCTION`` and its three sisters are one number of ours."""

    PATH = "policies/limes/effects/wall_production_pct"
    ROWS = values.KEYED[PATH].modifiers

    def database(self, amount="100", owner=CARD, ask=None):
        return tables(
            {name: owner for name in self.ROWS},
            {name: {"Amount": amount, "Kind": "WALL"} for name in self.ROWS},
            {self.ROWS[0]: ask} if ask else None,
        )

    def unlike(self, before, after):
        return values.told_apart(before, after, fidelity.load_ours).get(self.PATH)

    def test_another_amount_alone_is_not_a_difference(self):
        self.assertIsNone(self.unlike(self.database("100"), self.database("50")))

    def test_another_condition_or_owner_is_one(self):
        attacking = self.database("50", ask=("PLAYER_IS_ATTACKING", {}))
        self.assertEqual(
            self.unlike(self.database(), attacking), [f"{self.ROWS[0]}: to what"]
        )
        moved = self.database(owner=("TraitModifiers", "TRAIT_ROME"))
        self.assertIsNone(self.unlike(self.database(), moved), "the card has a 0")
        garrison = "promotions/garrison/effects/district_defense"
        rows = values.KEYED[garrison].modifiers
        had, has = (
            tables({name: owner for name in rows}, {name: {"Amount": "4"} for name in rows})
            for owner in (("UnitPromotionModifiers", "PROMOTION_A"), ("TraitModifiers", "TRAIT_ROME"))
        )
        self.assertEqual(
            values.told_apart(had, has, fidelity.load_ours)[garrison],
            [f"{name}: owner" for name in rows],
        )
        self.assertIsNone(self.unlike(self.database(), tables({}, {})), "that is a 0")

    def test_a_threshold_with_a_number_of_its_own_is_not_repeated(self):
        """Rationalism asks for 15 Population in a requirement that the audit has
        as ``requires_city_has_high_population``."""
        for name, unlike in (
            ("REQUIRES_CITY_HAS_HIGH_POPULATION", False), ("REQUIRES_SOMETHING_ELSE", True),
        ):
            before, after = (
                self.database(ask=("CITY_HAS_X_POPULATION", {"Amount": least}, name))
                for least in ("15", "13")
            )
            self.assertEqual(self.unlike(before, after) is not None, unlike, name)


class CardsAndTheirConditions(unittest.TestCase):
    def test_a_number_can_be_of_one_condition(self):
        """Insulae's Housing is one modifier: the game asks for two districts
        and the league for one, which are two effects of ours."""
        def housing(districts):
            database = tables(
                {"HOUSING": CARD}, {"HOUSING": {"Amount": "1"}},
                {"HOUSING": ("CITY_HAS_X_DISTRICTS", {"Amount": districts})},
            )
            return [worth(database, "HOUSING", asks=(least,)) for least in ("1", "2")]

        self.assertEqual(housing("2"), [0, 1])
        self.assertEqual(housing("1"), [1, 0])

    def test_a_card_is_paid_by_its_own_modifiers(self):
        """The game gives one modifier to several cards. A card that does not
        hold it any more is worth nothing."""
        pair = values.by("SHARED")
        database = tables({"SHARED": CARD}, {"SHARED": {"Amount": "4"}})
        for card, amount in (("POLICY_LIMES", 4), ("POLICY_RAJ", 0)):
            card = "PolicyModifiers", card
            have = values.worth(database, values.attachments(database), pair, ERAS, card)
            self.assertEqual(have, amount, card)
        self.assertEqual(
            values.card_of("policies/limes/effects/x"), ("PolicyModifiers", "POLICY_LIMES")
        )
        self.assertEqual(
            values.card_of("governments/fascism/effects/x"),
            ("GovernmentModifiers", "GOVERNMENT_FASCISM"),
        )
        self.assertEqual(
            values.card_of("beliefs/founder/tithe/effects/x"), ("BeliefModifiers", "BELIEF_TITHE")
        )
        self.assertEqual(
            values.card_of("beliefs/enhancer/defender_of_the_faith/effects/x"),
            ("BeliefModifiers", "BELIEF_DEFENDER_OF_FAITH"),
        )
        self.assertIsNone(values.card_of("promotions/battlecry/effects/x"))

    def test_a_government_is_paid_for_the_abilities_it_hands_out(self):
        database = tables(
            {
                "BUFF": ("UnitAbilityModifiers", "ABILITY_BUFF"),
                "HANDS_OUT": ("GovernmentModifiers", "GOVERNMENT_FASCISM"),
            },
            {"BUFF": {"Amount": "5"}, "HANDS_OUT": {"AbilityType": "ABILITY_BUFF"}},
        )
        held = values.attachments(database)
        pair = values.by("BUFF", given_by="HANDS_OUT")
        for government, amount in (("FASCISM", 5), ("MONARCHY", 0)):
            of = "GovernmentModifiers", f"GOVERNMENT_{government}"
            self.assertEqual(values.worth(database, held, pair, ERAS, of), amount)

    def test_one_name_for_favor_and_then_for_culture(self):
        favor = tables({"WALLS": CARD}, {"WALLS": {"Amount": "2"}})
        culture = tables(
            {"WALLS": CARD}, {"WALLS": {"Amount": "3", "YieldType": "YIELD_CULTURE"}}
        )
        for pays, amounts in (("", (2, 0)), ("YIELD_CULTURE", (0, 3)), ("YIELD_FAITH", (0, 0))):
            have = tuple(worth(database, "WALLS", pays=pays) for database in (favor, culture))
            self.assertEqual(have, amounts, pays)

    def test_a_strength_with_a_condition_and_one_without(self):
        always = tables({"A": CARD}, {"A": {"Amount": "5"}})
        attacking = tables({"A": CARD}, {"A": {"Amount": "5"}}, {"A": (values.ATTACKING, {})})
        self.assertEqual(worth(always, "A", unasked=True), 5)
        self.assertEqual(worth(attacking, "A", unasked=True), 0)
        self.assertEqual(worth(attacking, "A", whom=values.ATTACKING), 5)

    def hurried(self, *rows):
        database = tables(
            {f"M{i}": ("PolicyModifiers", card) for i, (card, *_) in enumerate(rows)},
            {
                f"M{i}": {
                    "Amount": amount, "EraType": f"ERA_{era}",
                    "UnitPromotionClass": f"PROMOTION_CLASS_{kind}",
                }
                for i, (_, kind, era, amount) in enumerate(rows)
            },
        )
        for row in database["Modifiers"].values():
            row["ModifierType"] = values.UNIT_PRODUCTION
        return values.project_unit_production(database, ERAS)

    def test_a_production_card_by_class_and_era(self):
        self.assertEqual(
            self.hurried(
                ("POLICY_SIEGE", "SIEGE", "CLASSICAL", "50"),
                ("POLICY_SIEGE", "SIEGE", "ANCIENT", "50"),
            ),
            {"siege": {"classes": {"siege": [50, [0, 1]]}}},
        )
        with self.assertRaisesRegex(ValueError, "siege hurries siege by different amounts"):
            self.hurried(
                ("POLICY_SIEGE", "SIEGE", "CLASSICAL", "50"),
                ("POLICY_SIEGE", "SIEGE", "ANCIENT", "30"),
            )

    def test_what_is_written_for_a_card_reads_back_the_same(self):
        air = {"air_fighter": [50, [5, 6, 7]], "air_bomber": [50, [6, 7]]}
        card = {"effects": {"cavalry_production_pct": 50, "gold": 1}, "unit_eras": [1]}
        values.write_unit_production(card, air)
        self.assertEqual(card, {
            "effects": {"gold": 1, "air_production_pct": 50},
            "unit_eras": [5, 6, 7], "unit_era_gaps": {"air_bomber": [5]},
        })
        back = values.ours_unit_production(lambda _: {"card": card})
        self.assertEqual(back, {"card": {"classes": dict(sorted(air.items()))}})
        with self.assertRaisesRegex(ValueError, "no effect hurries .'air_bomber'. alone"):
            values.write_unit_production({}, {"air_bomber": [50, [6]]})

    def test_a_part_of_a_card_or_a_government_nothing_of_ours_says_is_reported(self):
        limes = values.KEYED["policies/limes/effects/wall_production_pct"].modifiers[0]
        before = tables({limes: CARD}, {limes: {"Amount": "100"}})
        after = tables(
            {
                limes: CARD, "EXTRA": CARD,
                "LEGACY": ("PolicyModifiers", "POLICY_GOV_DEMOCRACY"),
                "OFFICE": ("GovernmentModifiers", "GOVERNMENT_DEMOCRACY"),
                "DEMOCRACY_ALLIANCEPOINTS": ("GovernmentModifiers", "GOVERNMENT_DEMOCRACY"),
                f"{values.FOR_GORGO}DEMOCRACY": ("GovernmentModifiers", "GOVERNMENT_DEMOCRACY"),
                f"{values.FOR_PROMOTIONS}AMBUSH_GIVER":
                    ("GovernmentModifiers", "GOVERNMENT_OLIGARCHY"),
            },
            {name: {"Amount": "50"} for name in (limes, "EXTRA", "LEGACY", "OFFICE")},
        )
        self.assertEqual(
            values.card_parts_left_out(before, after, fidelity.load_ours),
            {
                ("POLICY_LIMES", "EXTRA"), ("POLICY_GOV_DEMOCRACY", "LEGACY"),
                ("GOVERNMENT_DEMOCRACY", "OFFICE"),
            },
        )
        self.assertEqual(
            values.card_parts_left_out(before, before, fidelity.load_ours), set()
        )

    def test_a_belief_handed_out_under_another_condition_is_reported(self):
        """Choral Music has no number of ours in the table: what it hands to the
        cities is the same in both, and whom it hands it to is not."""
        def database(asks, extra=()):
            belief = "BeliefModifiers", "BELIEF_CHORAL_MUSIC"
            return tables(
                {"GIVES": belief, **{name: belief for name in extra}},
                {"GIVES": {"ModifierId": "GIVEN"}, "GIVEN": {"Amount": "1"}},
                {"GIVES": (asks, {})},
            )

        before = database("CITY_FOLLOWS_RELIGION")
        self.assertEqual(
            values.card_parts_left_out(before, database("CITY_HAS_TEMPLE"), fidelity.load_ours),
            {("BELIEF_CHORAL_MUSIC", "GIVES")},
        )
        kongo = database("CITY_FOLLOWS_RELIGION", (f"{values.FOR_KONGO}GOLD", "MORE"))
        self.assertEqual(
            values.card_parts_left_out(before, kongo, fidelity.load_ours),
            {("BELIEF_CHORAL_MUSIC", "MORE")},
        )


class ThePairs(unittest.TestCase):
    def test_every_path_is_a_number_of_ours_or_of_the_leagues(self):
        league = fidelity.REPO / "mods/better-balanced-game"

        def number(path):
            name, *keys = path.split("/")
            for files in (fidelity.REPO / "data", league):
                here = json.loads((files / f"{name}.json").read_text(encoding="utf-8"))
                for key in keys:
                    here = here.get(key) if isinstance(here, dict) else None
                if here is not None:
                    return here

        for path in values.abilities(fidelity.load_ours):
            self.assertIsInstance(number(path), (int, float, str), path)

    def test_the_engine_reads_every_amount_it_was_given(self):
        """A field nobody reads would pass the audit and change nothing."""
        source = "\n".join(
            path.read_text(encoding="utf-8")
            for path in (fidelity.REPO / "src").rglob("*.rs")
            if "tests" not in path.as_posix()
        )
        read = set(re.findall(r"\.\s*(\w+)", source))
        unread = sorted(set(fidelity.load_ours("abilities")) - read)
        self.assertEqual(unread, [])

    def test_a_database_without_modifiers_measures_nothing(self):
        self.assertEqual(values.project_abilities({}, ERAS, fidelity.load_ours), {})


if __name__ == "__main__":
    unittest.main()
