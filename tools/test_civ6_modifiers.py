#!/usr/bin/env python3
"""Regression tests for the live Gathering Storm modifier census."""

from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_modifiers  # noqa: E402


def apply_xml(modifiers: civ6_modifiers.Modifiers, text: str) -> None:
    with tempfile.TemporaryDirectory() as directory:
        path = Path(directory) / "fixture.xml"
        path.write_text(text, encoding="utf-8")
        modifiers.apply_file(path)


class ActiveModifiers(unittest.TestCase):
    def test_expansion_remove_data_runs_before_its_replacements(self):
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            base = root / "Base/Assets/Gameplay/Data"
            expansion = root / "DLC/Expansion1/Data"
            base.mkdir(parents=True)
            expansion.mkdir(parents=True)
            (base / "Base.xml").write_text("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="TYPE" EffectType="EFFECT_LIVE" CollectionType="COLLECTION_OWNER" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="retired" ModifierType="TYPE" />
  </Modifiers>
  <PolicyModifiers>
    <Row PolicyType="POLICY_RETIRED" ModifierId="retired" />
  </PolicyModifiers>
</GameInfo>
""", encoding="utf-8")
            (expansion / "Expansion1_RemoveData.xml").write_text("""\
<GameInfo>
  <PolicyModifiers>
    <Delete ModifierId="retired" />
  </PolicyModifiers>
</GameInfo>
""", encoding="utf-8")
            (expansion / "Expansion1_Policies.xml").write_text("""\
<GameInfo>
  <Modifiers>
    <Row ModifierId="replacement" ModifierType="TYPE" />
  </Modifiers>
  <PolicyModifiers>
    <Row PolicyType="POLICY_LIVE" ModifierId="replacement" />
  </PolicyModifiers>
</GameInfo>
""", encoding="utf-8")
            previous = civ6_modifiers.LOAD_ORDER
            civ6_modifiers.LOAD_ORDER = [
                "Base/Assets/Gameplay/Data",
                "DLC/Expansion1/Data",
            ]
            try:
                modifiers = civ6_modifiers.load(root)
            finally:
                civ6_modifiers.LOAD_ORDER = previous

        self.assertEqual(modifiers.active_modifier_ids(), {"replacement"})

    def test_deleted_owner_binding_cannot_resurrect_a_retired_modifier(self):
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="LIVE_TYPE" EffectType="EFFECT_LIVE" CollectionType="COLLECTION_OWNER" />
    <Row ModifierType="RETIRED_TYPE" EffectType="EFFECT_RETIRED" CollectionType="COLLECTION_OWNER" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="live" ModifierType="LIVE_TYPE" />
    <Row ModifierId="retired" ModifierType="RETIRED_TYPE" />
  </Modifiers>
  <PolicyModifiers>
    <Row PolicyType="POLICY_LIVE" ModifierId="live" />
    <Row PolicyType="POLICY_RETIRED" ModifierId="retired" />
  </PolicyModifiers>
</GameInfo>
""")
        apply_xml(modifiers, """\
<GameInfo>
  <PolicyModifiers>
    <Delete ModifierId="retired" />
  </PolicyModifiers>
</GameInfo>
""")

        self.assertEqual(modifiers.active_modifier_ids(), {"live"})
        self.assertNotIn("retired", modifiers.attachments)
        self.assertEqual(
            [entry["effect"] for entry in civ6_modifiers.census(modifiers)], ["LIVE"]
        )

    def test_nested_modifier_stays_live_through_its_parent_attachment(self):
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="ATTACH_TYPE" EffectType="EFFECT_ATTACH_MODIFIER" CollectionType="COLLECTION_OWNER" />
    <Row ModifierType="CHILD_TYPE" EffectType="EFFECT_CHILD" CollectionType="COLLECTION_OWNER" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="parent" ModifierType="ATTACH_TYPE" />
    <Row ModifierId="child" ModifierType="CHILD_TYPE" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="parent" Name="ModifierId" Value="child" />
  </ModifierArguments>
  <TraitModifiers>
    <Row TraitType="TRAIT_LIVE" ModifierId="parent" />
  </TraitModifiers>
</GameInfo>
""")

        self.assertEqual(modifiers.active_modifier_ids(), {"parent", "child"})
        entries = {entry["effect"]: entry for entry in civ6_modifiers.census(modifiers)}
        self.assertEqual(entries["CHILD"]["rows"], 1)
        self.assertEqual(entries["CHILD"]["owners"], {"(nested modifier)": 1})

    def test_delete_only_detaches_the_named_owner_table(self):
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="LIVE_TYPE" EffectType="EFFECT_LIVE" CollectionType="COLLECTION_OWNER" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="shared" ModifierType="LIVE_TYPE" />
  </Modifiers>
  <PolicyModifiers>
    <Row PolicyType="POLICY_LIVE" ModifierId="shared" />
    <Row PolicyType="POLICY_LIVE" ModifierId="shared" />
  </PolicyModifiers>
  <TraitModifiers>
    <Row TraitType="TRAIT_LIVE" ModifierId="shared" />
  </TraitModifiers>
</GameInfo>
""")
        apply_xml(modifiers, """\
<GameInfo>
  <PolicyModifiers>
    <Delete ModifierId="shared" />
  </PolicyModifiers>
</GameInfo>
""")

        self.assertEqual(modifiers.attachments["shared"], ["TraitModifiers"])
        self.assertEqual(modifiers.owners["shared"], ["TRAIT_LIVE"])
        self.assertEqual(modifiers.active_modifier_ids(), {"shared"})

    def test_deleted_modifier_row_does_not_leave_an_active_owner_reference(self):
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="LIVE_TYPE" EffectType="EFFECT_LIVE" CollectionType="COLLECTION_OWNER" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="removed" ModifierType="LIVE_TYPE" />
  </Modifiers>
  <ProjectCompletionModifiers>
    <Row ProjectType="PROJECT_LIVE" ModifierId="removed" />
  </ProjectCompletionModifiers>
</GameInfo>
""")
        apply_xml(modifiers, """\
<GameInfo>
  <Modifiers>
    <Delete ModifierId="removed" />
  </Modifiers>
</GameInfo>
""")

        self.assertEqual(modifiers.active_modifier_ids(), set())


class ExpansionUpdates(unittest.TestCase):
    """`<Update>` is how an expansion rebalances a row it does not replace."""

    def test_an_expansion_update_rewrites_a_modifier_argument(self):
        # Gathering Storm's own shape: the base row stays and its Amount is
        # updated in place. Ignoring this reported 100 where the game runs 25.
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <ModifierArguments>
    <Row>
      <ModifierId>COMPUTERS_BOOST_ALL_TOURISM</ModifierId>
      <Name>Amount</Name>
      <Value>100</Value>
    </Row>
  </ModifierArguments>
</GameInfo>
""")
        apply_xml(modifiers, """\
<GameInfo>
  <ModifierArguments>
    <Update>
      <Where ModifierId="COMPUTERS_BOOST_ALL_TOURISM" Name="Amount"/>
      <Set>
        <Value>25</Value>
      </Set>
    </Update>
  </ModifierArguments>
</GameInfo>
""")
        self.assertEqual(
            modifiers.arguments["COMPUTERS_BOOST_ALL_TOURISM"], {"Amount": "25"}
        )

    def test_an_update_may_name_the_column_in_its_set_half(self):
        # The Airport and Hangar air slots use the other spelling: `Where` names
        # only the modifier, and `Set` supplies both Name and Value.
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <ModifierArguments>
    <Row>
      <ModifierId>AIRPORT_BONUS_AIR_SLOTS</ModifierId>
      <Name>Amount</Name>
      <Value>2</Value>
    </Row>
    <Row>
      <ModifierId>OTHER_MODIFIER</ModifierId>
      <Name>Amount</Name>
      <Value>2</Value>
    </Row>
  </ModifierArguments>
</GameInfo>
""")
        apply_xml(modifiers, """\
<GameInfo>
  <ModifierArguments>
    <Update>
      <Where ModifierId="AIRPORT_BONUS_AIR_SLOTS"/>
      <Set>
        <Name>Amount</Name>
        <Value>1</Value>
      </Set>
    </Update>
  </ModifierArguments>
</GameInfo>
""")
        self.assertEqual(modifiers.arguments["AIRPORT_BONUS_AIR_SLOTS"], {"Amount": "1"})
        self.assertEqual(modifiers.arguments["OTHER_MODIFIER"], {"Amount": "2"})

    def test_an_update_repoints_a_dynamic_modifier(self):
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, """\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="SOME_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_OLD" />
  </DynamicModifiers>
  <ModifierArguments />
</GameInfo>
""")
        apply_xml(modifiers, """\
<GameInfo>
  <DynamicModifiers>
    <Update>
      <Where ModifierType="SOME_TYPE"/>
      <Set>
        <EffectType>EFFECT_NEW</EffectType>
      </Set>
    </Update>
  </DynamicModifiers>
</GameInfo>
""")
        self.assertEqual(modifiers.dynamic["SOME_TYPE"]["EffectType"], "EFFECT_NEW")


class CatalogImport(unittest.TestCase):
    """The refusals, because a wrongly imported row is worse than a missing one.

    These run on hermetic fixtures rather than the game database, so they gate
    the translation rules on a CI runner that has no Civilization VI install.
    """

    def build(self, xml: str):
        modifiers = civ6_modifiers.Modifiers()
        apply_xml(modifiers, xml)
        return civ6_modifiers.build_catalog(modifiers, civ6_modifiers.REPO / "data")

    def test_the_opponent_mods_bundles_survive_an_import(self):
        """`--emit-catalog` writes the whole file, so it has to carry them."""
        data = civ6_modifiers.REPO / "data"
        committed = (data / "modifiers.json").read_text(encoding="utf-8")
        kept = civ6_modifiers.hand_written(data)
        self.assertIn("unit_purchase_discount_pct", kept["rhai5"])
        imported = {name: spec for name, spec in json.loads(committed).items()
                    if name not in kept}
        self.assertEqual(civ6_modifiers.catalog_json(imported, kept), committed)

    def test_a_declared_effect_on_a_modelled_owner_is_translated(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="SIGHT_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_SIGHT" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="fixture_sight" ModifierType="SIGHT_TYPE" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="fixture_sight" Name="Amount" Value="2" />
  </ModifierArguments>
  <UnitPromotionModifiers>
    <Row UnitPromotionType="PROMOTION_SPYGLASS" ModifierId="fixture_sight" />
  </UnitPromotionModifiers>
</GameInfo>
""")
        self.assertEqual(catalog, {"fixture_sight": {"effects": {"sight": 2}}})
        self.assertEqual(wiring, {"promotions": {"spyglass": ["fixture_sight"]}})
        self.assertEqual(skipped, [])

    def test_a_row_with_an_unsupported_requirement_set_is_refused(self):
        catalog, _, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="ENVOY_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_GRANT_INFLUENCE_TOKEN" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="fixture_envoy" ModifierType="ENVOY_TYPE"
         SubjectRequirementSetId="ADJACENT_CITY_CENTER" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="fixture_envoy" Name="Amount" Value="1" />
  </ModifierArguments>
  <RequirementSets>
    <Row RequirementSetId="ADJACENT_CITY_CENTER" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
  </RequirementSets>
  <RequirementSetRequirements>
    <Row RequirementSetId="ADJACENT_CITY_CENTER" RequirementId="ADJACENT_CC" />
  </RequirementSetRequirements>
  <Requirements>
    <Row RequirementId="ADJACENT_CC" RequirementType="REQUIREMENT_PLOT_ADJACENT_DISTRICT_TYPE_MATCHES" />
  </Requirements>
  <DistrictModifiers>
    <Row DistrictType="DISTRICT_DIPLOMATIC_QUARTER" ModifierId="fixture_envoy" />
  </DistrictModifiers>
</GameInfo>
""")
        self.assertEqual(catalog, {})
        self.assertEqual(len(skipped), 1)
        self.assertIn("requirement set cannot express", skipped[0])

    def test_unit_ability_sight_with_embarked_requirement_maps_to_contextual_civ_modifier(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="GRANT_TYPE" CollectionType="COLLECTION_PLAYER_UNITS"
         EffectType="EFFECT_GRANT_ABILITY" />
    <Row ModifierType="SIGHT_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_SIGHT" />
  </DynamicModifiers>
  <CivilizationTraits>
    <Row CivilizationType="CIVILIZATION_PHOENICIA" TraitType="TRAIT_CIVILIZATION_MEDITERRANEAN_COLONIES" />
  </CivilizationTraits>
  <TypeTags>
    <Row Type="ABILITY_MEDITERRANEAN_COLONIES" Tag="CLASS_SETTLER" />
  </TypeTags>
  <Modifiers>
    <Row ModifierId="grant_ability" ModifierType="GRANT_TYPE" />
    <Row ModifierId="fixture_embarked_sight" ModifierType="SIGHT_TYPE"
         SubjectRequirementSetId="REQUIREMENTS_UNIT_IS_EMBARKED" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="grant_ability" Name="AbilityType" Value="ABILITY_MEDITERRANEAN_COLONIES" />
    <Row ModifierId="fixture_embarked_sight" Name="Amount" Value="2" />
  </ModifierArguments>
  <RequirementSets>
    <Row RequirementSetId="REQUIREMENTS_UNIT_IS_EMBARKED" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
  </RequirementSets>
  <RequirementSetRequirements>
    <Row RequirementSetId="REQUIREMENTS_UNIT_IS_EMBARKED" RequirementId="UNIT_EMBARKED" />
  </RequirementSetRequirements>
  <Requirements>
    <Row RequirementId="UNIT_EMBARKED" RequirementType="REQUIREMENT_UNIT_EMBARKED" />
  </Requirements>
  <TraitModifiers>
    <Row TraitType="TRAIT_CIVILIZATION_MEDITERRANEAN_COLONIES" ModifierId="grant_ability" />
  </TraitModifiers>
  <UnitAbilityModifiers>
    <Row UnitAbilityType="ABILITY_MEDITERRANEAN_COLONIES" ModifierId="fixture_embarked_sight" />
  </UnitAbilityModifiers>
</GameInfo>
""")
        self.assertEqual(skipped, [])
        self.assertEqual(
            catalog,
            {
                "fixture_embarked_sight": {
                    "collection": "player_units",
                    "effects": {"sight": 2},
                    "requirements": {
                        "all": [
                            {"unit_embarked": True},
                            {"unit_tag": "class_settler"},
                        ]
                    },
                }
            },
        )
        self.assertEqual(wiring, {"civs": {"Phoenicia": ["fixture_embarked_sight"]}})

    def test_leader_trait_matches_only_the_configured_leader_and_not_alternates(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="SPY_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_GRANT_SPY" />
  </DynamicModifiers>
  <LeaderTraits>
    <Row LeaderType="LEADER_CATHERINE_DE_MEDICI" TraitType="FLYING_SQUADRON_TRAIT" />
    <Row LeaderType="LEADER_WU_ZETIAN" TraitType="TRAIT_LEADER_WU_ZETIAN" />
  </LeaderTraits>
  <Modifiers>
    <Row ModifierId="france_spy" ModifierType="SPY_TYPE"
         SubjectRequirementSetId="HAS_CASTLES" />
    <Row ModifierId="wu_spy" ModifierType="SPY_TYPE"
         SubjectRequirementSetId="HAS_CASTLES" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="france_spy" Name="Amount" Value="1" />
    <Row ModifierId="wu_spy" Name="Amount" Value="1" />
  </ModifierArguments>
  <RequirementSets>
    <Row RequirementSetId="HAS_CASTLES" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
  </RequirementSets>
  <RequirementSetRequirements>
    <Row RequirementSetId="HAS_CASTLES" RequirementId="REQ_CASTLES" />
  </RequirementSetRequirements>
  <Requirements>
    <Row RequirementId="REQ_CASTLES" RequirementType="REQUIREMENT_PLAYER_HAS_TECHNOLOGY" />
  </Requirements>
  <RequirementArguments>
    <Row RequirementId="REQ_CASTLES" Name="TechnologyType" Value="TECH_CASTLES" />
  </RequirementArguments>
  <TraitModifiers>
    <Row TraitType="FLYING_SQUADRON_TRAIT" ModifierId="france_spy" />
    <Row TraitType="TRAIT_LEADER_WU_ZETIAN" ModifierId="wu_spy" />
  </TraitModifiers>
</GameInfo>
""")
        self.assertEqual(skipped, [])
        self.assertEqual(
            catalog,
            {
                "france_spy": {
                    "effects": {"spy_capacity": 1},
                    "requirements": {"all": [{"technology": "castles"}]},
                }
            },
        )
        self.assertEqual(wiring, {"civs": {"France": ["france_spy"]}})

    def test_rock_band_district_and_improvement_selectors_translate_cleanly(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="LVL_DIST" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_ROCK_BAND_LEVEL_DISTRICT" />
    <Row ModifierType="BOMB_DIST" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_TOURISM_BOMB_DISTRICT" />
    <Row ModifierType="LVL_IMP" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_ROCK_BAND_LEVEL_IMPROVEMENT" />
    <Row ModifierType="BOMB_IMP" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_TOURISM_BOMB_IMPROVEMENT" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="rb_glam" ModifierType="LVL_DIST" />
    <Row ModifierId="rb_space_bomb" ModifierType="BOMB_DIST" />
    <Row ModifierId="rb_surf_lvl" ModifierType="LVL_IMP" />
    <Row ModifierId="rb_surf_bomb" ModifierType="BOMB_IMP" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="rb_glam" Name="DistrictType" Value="DISTRICT_THEATER" />
    <Row ModifierId="rb_glam" Name="Amount" Value="2" />
    <Row ModifierId="rb_space_bomb" Name="DistrictType" Value="DISTRICT_SEOWON" />
    <Row ModifierId="rb_space_bomb" Name="Amount" Value="500" />
    <Row ModifierId="rb_surf_lvl" Name="ImprovementType" Value="IMPROVEMENT_BEACH_RESORT" />
    <Row ModifierId="rb_surf_lvl" Name="Amount" Value="1" />
    <Row ModifierId="rb_surf_bomb" Name="ImprovementType" Value="IMPROVEMENT_BEACH_RESORT" />
    <Row ModifierId="rb_surf_bomb" Name="Amount" Value="500" />
  </ModifierArguments>
  <UnitPromotionModifiers>
    <Row UnitPromotionType="PROMOTION_GLAM_ROCK" ModifierId="rb_glam" />
    <Row UnitPromotionType="PROMOTION_SPACE_ROCK" ModifierId="rb_space_bomb" />
    <Row UnitPromotionType="PROMOTION_SURF_ROCK" ModifierId="rb_surf_lvl" />
    <Row UnitPromotionType="PROMOTION_SURF_ROCK" ModifierId="rb_surf_bomb" />
  </UnitPromotionModifiers>
</GameInfo>
""")
        self.assertEqual(skipped, [])
        self.assertEqual(
            catalog,
            {
                "rb_glam": {"rock_band_level_district": {"theater_square": 2}},
                "rb_space_bomb": {"tourism_bomb_district": {"seowon": 500}},
                "rb_surf_lvl": {"rock_band_level_improvement": {"seaside_resort": 1}},
                "rb_surf_bomb": {"tourism_bomb_improvement": {"seaside_resort": 500}},
            },
        )
        self.assertEqual(
            wiring,
            {
                "promotions": {
                    "glam_rock": ["rb_glam"],
                    "space_rock": ["rb_space_bomb"],
                    "surf_band": ["rb_surf_bomb", "rb_surf_lvl"],
                }
            },
        )

    def test_tree_effects_structural_check_passes_on_repo_and_catches_duplicates(self):
        self.assertEqual(
            civ6_modifiers.check_tree_effects_structural(civ6_modifiers.REPO / "data"),
            [],
        )
        with tempfile.TemporaryDirectory() as directory:
            root = Path(directory)
            (root / "modifiers.json").write_text(
                json.dumps({"tech_grant_spy": {"effects": {"spy_capacity": 1}}}),
                encoding="utf-8",
            )
            (root / "techs.json").write_text(
                json.dumps({"computers": {"modifiers": ["tech_grant_spy"]}}),
                encoding="utf-8",
            )
            (root / "civics.json").write_text(
                json.dumps({"near_future_governance": {"governor_title": 1}}),
                encoding="utf-8",
            )
            (root / "tree_effects.json").write_text(
                json.dumps(
                    {
                        "techs": {"computers": {"spy_capacity": 1}},
                        "civics": {"near_future_governance": {"governor_titles": 1}},
                    }
                ),
                encoding="utf-8",
            )
            problems = civ6_modifiers.check_tree_effects_structural(root)
            self.assertEqual(len(problems), 2)
            self.assertTrue(any("spy_capacity" in p for p in problems))
            self.assertTrue(any("governor_titles" in p for p in problems))

    def test_a_collection_the_static_fold_cannot_scope_is_refused(self):
        catalog, _, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="SIGHT_TYPE" CollectionType="COLLECTION_PLAYER_UNITS"
         EffectType="EFFECT_ADJUST_UNIT_SIGHT" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="fixture_sight" ModifierType="SIGHT_TYPE" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="fixture_sight" Name="Amount" Value="2" />
  </ModifierArguments>
  <UnitPromotionModifiers>
    <Row UnitPromotionType="PROMOTION_SPYGLASS" ModifierId="fixture_sight" />
  </UnitPromotionModifiers>
</GameInfo>
""")
        self.assertEqual(catalog, {})
        self.assertIn("not a flattenable collection", skipped[0])

    def test_an_undeclared_effect_is_left_in_the_backlog(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="MYSTERY_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_SOMETHING_CIVVIS_DOES_NOT_MODEL" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="fixture_mystery" ModifierType="MYSTERY_TYPE" />
  </Modifiers>
  <UnitPromotionModifiers>
    <Row UnitPromotionType="PROMOTION_SPYGLASS" ModifierId="fixture_mystery" />
  </UnitPromotionModifiers>
</GameInfo>
""")
        self.assertEqual((catalog, wiring, skipped), ({}, {}, []))

    def test_an_owner_civvis_does_not_model_emits_nothing(self):
        catalog, wiring, _ = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="SIGHT_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_SIGHT" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="fixture_sight" ModifierType="SIGHT_TYPE" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="fixture_sight" Name="Amount" Value="2" />
  </ModifierArguments>
  <UnitPromotionModifiers>
    <Row UnitPromotionType="PROMOTION_NOT_IN_CIVVIS" ModifierId="fixture_sight" />
  </UnitPromotionModifiers>
</GameInfo>
""")
        self.assertEqual((catalog, wiring), ({}, {}))

    def test_one_row_two_consumer_keys_becomes_two_bundles(self):
        # GRANT_INFLUENCE_TOKEN's single-Envoy award is attached to five civics
        # and to the Greek Acropolis. A tree node reads `free_envoys` and a
        # district reads `envoys`, so one bundle carrying both would put a key
        # on each owner that the other's consumer reads.
        catalog, wiring, _ = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="ENVOY_TYPE" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_GRANT_INFLUENCE_TOKEN" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="fixture_envoy" ModifierType="ENVOY_TYPE" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="fixture_envoy" Name="Amount" Value="1" />
  </ModifierArguments>
  <CivicModifiers>
    <Row CivicType="CIVIC_MYSTICISM" ModifierId="fixture_envoy" />
  </CivicModifiers>
  <DistrictModifiers>
    <Row DistrictType="DISTRICT_ACROPOLIS" ModifierId="fixture_envoy" />
  </DistrictModifiers>
</GameInfo>
""")
        self.assertEqual(
            catalog,
            {
                "fixture_envoy__envoys": {"effects": {"envoys": 1}},
                "fixture_envoy__free_envoys": {"effects": {"free_envoys": 1}},
            },
        )
        self.assertEqual(
            wiring,
            {
                "civics": {"mysticism": ["fixture_envoy__free_envoys"]},
                "districts": {"acropolis": ["fixture_envoy__envoys"]},
            },
        )

    def test_grant_promotion_tech_and_wonder_emit_player_units_bundles(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="GRANT_PROMO" CollectionType="COLLECTION_PLAYER_UNITS"
         EffectType="EFFECT_GRANT_PROMOTION" />
  </DynamicModifiers>
  <Modifiers>
    <Row ModifierId="gdr_armor_upgrade" ModifierType="GRANT_PROMO"
         SubjectRequirementSetId="GDR_REQ" />
    <Row ModifierId="mont_st_michel_grant_martyr" ModifierType="GRANT_PROMO" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="gdr_armor_upgrade" Name="PromotionType" Value="PROMOTION_GDR_ARMOR_UPGRADE" />
    <Row ModifierId="mont_st_michel_grant_martyr" Name="PromotionType" Value="PROMOTION_MARTYR" />
  </ModifierArguments>
  <RequirementSets>
    <Row RequirementSetId="GDR_REQ" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
  </RequirementSets>
  <RequirementSetRequirements>
    <Row RequirementSetId="GDR_REQ" RequirementId="REQ_GDR" />
  </RequirementSetRequirements>
  <Requirements>
    <Row RequirementId="REQ_GDR" RequirementType="REQUIREMENT_UNIT_TAG_MATCHES" />
  </Requirements>
  <RequirementArguments>
    <Row RequirementId="REQ_GDR" Name="Tag" Value="CLASS_GIANT_DEATH_ROBOT" />
  </RequirementArguments>
  <TechnologyModifiers>
    <Row TechnologyType="TECH_SMART_MATERIALS" ModifierId="gdr_armor_upgrade" />
  </TechnologyModifiers>
  <BuildingModifiers>
    <Row BuildingType="BUILDING_MONT_ST_MICHEL" ModifierId="mont_st_michel_grant_martyr" />
  </BuildingModifiers>
</GameInfo>
""")
        self.assertEqual(skipped, [])
        self.assertEqual(
            catalog,
            {
                "gdr_armor_upgrade": {
                    "collection": "player_units",
                    "promotions": ["gdr_armor_upgrade"],
                    "requirements": {"all": [{"unit_tag": "class_giant_death_robot"}]},
                },
                "mont_st_michel_grant_martyr": {
                    "collection": "player_units",
                    "promotions": ["martyr"],
                },
            },
        )
        self.assertEqual(
            wiring,
            {
                "techs": {"smart_materials": ["gdr_armor_upgrade"]},
                "wonders": {"mont_st_michel": ["mont_st_michel_grant_martyr"]},
            },
        )

    def test_ignore_terrain_and_shores_separate_innate_units_from_inactive_and_trait_abilities(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="GRANT_AB" CollectionType="COLLECTION_PLAYER_UNITS"
         EffectType="EFFECT_GRANT_ABILITY" />
    <Row ModifierType="IGN_TERRAIN" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_IGNORE_TERRAIN_COST" />
    <Row ModifierType="IGN_SHORES_OWNER" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_IGNORE_SHORES" />
    <Row ModifierType="IGN_SHORES_PLAYER_UNITS" CollectionType="COLLECTION_PLAYER_UNITS"
         EffectType="EFFECT_ADJUST_UNIT_IGNORE_SHORES" />
  </DynamicModifiers>
  <UnitAbilities>
    <Row UnitAbilityType="ABILITY_GEORGIAN_KHEVSURETI" Inactive="false" />
    <Row UnitAbilityType="ABILITY_REDCOAT" Inactive="false" />
    <Row UnitAbilityType="ABILITY_ALPINE_TRAINING" Inactive="true" />
    <Row UnitAbilityType="ABILITY_GITARJA_RELIGIOUS_NO_EMBARK_DISEMBARK_COST" Inactive="true" />
  </UnitAbilities>
  <TypeTags>
    <Row Type="UNIT_GEORGIAN_KHEVSURETI" Tag="CLASS_GEORGIAN_KHEVSURETI" />
    <Row Type="ABILITY_GEORGIAN_KHEVSURETI" Tag="CLASS_GEORGIAN_KHEVSURETI" />
    <Row Type="UNIT_ENGLISH_REDCOAT" Tag="CLASS_REDCOAT" />
    <Row Type="ABILITY_REDCOAT" Tag="CLASS_REDCOAT" />
    <Row Type="UNIT_WARRIOR" Tag="CLASS_MELEE" />
    <Row Type="ABILITY_ALPINE_TRAINING" Tag="CLASS_MELEE" />
    <Row Type="ABILITY_GITARJA_RELIGIOUS_NO_EMBARK_DISEMBARK_COST" Tag="CLASS_RELIGIOUS_ALL" />
  </TypeTags>
  <LeaderTraits>
    <Row LeaderType="LEADER_GITARJA" TraitType="TRAIT_LEADER_EXALTED_GODDESS" />
  </LeaderTraits>
  <Modifiers>
    <Row ModifierId="khevsureti_ignore_hills" ModifierType="IGN_TERRAIN" />
    <Row ModifierId="alpine_training_ignore_hills" ModifierType="IGN_TERRAIN" />
    <Row ModifierId="redcoat_disembark" ModifierType="IGN_SHORES_OWNER" />
    <Row ModifierId="grant_gitarja" ModifierType="GRANT_AB" />
    <Row ModifierId="gitarja_shores" ModifierType="IGN_SHORES_PLAYER_UNITS" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="khevsureti_ignore_hills" Name="Ignore" Value="true" />
    <Row ModifierId="khevsureti_ignore_hills" Name="Type" Value="HILLS" />
    <Row ModifierId="alpine_training_ignore_hills" Name="Ignore" Value="true" />
    <Row ModifierId="alpine_training_ignore_hills" Name="Type" Value="HILLS" />
    <Row ModifierId="redcoat_disembark" Name="Ignore" Value="true" />
    <Row ModifierId="grant_gitarja" Name="AbilityType" Value="ABILITY_GITARJA_RELIGIOUS_NO_EMBARK_DISEMBARK_COST" />
    <Row ModifierId="gitarja_shores" Name="Ignore" Value="true" />
  </ModifierArguments>
  <TraitModifiers>
    <Row TraitType="TRAIT_LEADER_EXALTED_GODDESS" ModifierId="grant_gitarja" />
  </TraitModifiers>
  <UnitAbilityModifiers>
    <Row UnitAbilityType="ABILITY_GEORGIAN_KHEVSURETI" ModifierId="khevsureti_ignore_hills" />
    <Row UnitAbilityType="ABILITY_ALPINE_TRAINING" ModifierId="alpine_training_ignore_hills" />
    <Row UnitAbilityType="ABILITY_REDCOAT" ModifierId="redcoat_disembark" />
    <Row UnitAbilityType="ABILITY_GITARJA_RELIGIOUS_NO_EMBARK_DISEMBARK_COST" ModifierId="gitarja_shores" />
  </UnitAbilityModifiers>
</GameInfo>
""")
        self.assertEqual(skipped, [])
        self.assertNotIn("alpine_training_ignore_hills", catalog)
        self.assertEqual(
            catalog,
            {
                "gitarja_shores": {
                    "collection": "player_units",
                    "effects": {"ignore_shores": 1},
                    "requirements": {"all": [{"unit_tag": "class_religious_all"}]},
                },
                "khevsureti_ignore_hills": {"effects": {"hills_move_cost": 1}},
                "redcoat_disembark": {"effects": {"ignore_shores": 1}},
            },
        )
        self.assertEqual(
            wiring,
            {
                "civs": {"Indonesia": ["gitarja_shores"]},
                "units": {
                    "khevsureti": ["khevsureti_ignore_hills"],
                    "redcoat": ["redcoat_disembark"],
                },
            },
        )

    def test_ignore_rivers_post_combat_yields_and_wonder_proximity_abilities(self):
        catalog, wiring, skipped = self.build("""\
<GameInfo>
  <DynamicModifiers>
    <Row ModifierType="IGN_RIVER" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_IGNORE_RIVERS" />
    <Row ModifierType="POST_UNIT" CollectionType="COLLECTION_UNIT_COMBAT"
         EffectType="EFFECT_ADJUST_UNIT_POST_COMBAT_YIELD" />
    <Row ModifierType="POST_PLAYER" CollectionType="COLLECTION_PLAYER_COMBAT"
         EffectType="EFFECT_ADJUST_UNIT_POST_COMBAT_YIELD" />
    <Row ModifierType="ALL_GRANT_AB" CollectionType="COLLECTION_ALL_UNITS"
         EffectType="EFFECT_GRANT_ABILITY" />
    <Row ModifierType="IGN_TERRAIN" CollectionType="COLLECTION_OWNER"
         EffectType="EFFECT_ADJUST_UNIT_IGNORE_TERRAIN_COST" />
    <Row ModifierType="UNIT_CS" CollectionType="COLLECTION_UNIT_COMBAT"
         EffectType="EFFECT_ADJUST_PLAYER_STRENGTH_MODIFIER" />
  </DynamicModifiers>
  <UnitAbilities>
    <Row UnitAbilityType="ABILITY_IGNORE_CROSSING_RIVERS_COST" Inactive="false" />
    <Row UnitAbilityType="ABILITY_MANDEKALU" Inactive="false" />
    <Row UnitAbilityType="ABILITY_ROUGH_RIDER" Inactive="false" />
    <Row UnitAbilityType="ABILITY_ALPINE_TRAINING" Inactive="true" />
    <Row UnitAbilityType="ABILITY_ALTITUDE_TRAINING" Inactive="true" />
  </UnitAbilities>
  <TypeTags>
    <Row Type="UNIT_HELICOPTER" Tag="CLASS_HELICOPTER" />
    <Row Type="ABILITY_IGNORE_CROSSING_RIVERS_COST" Tag="CLASS_HELICOPTER" />
    <Row Type="UNIT_MALI_MANDEKALU_CAVALRY" Tag="CLASS_MANDEKALU" />
    <Row Type="ABILITY_MANDEKALU" Tag="CLASS_MANDEKALU" />
    <Row Type="UNIT_AMERICAN_ROUGH_RIDER" Tag="CLASS_ROUGH_RIDER" />
    <Row Type="ABILITY_ROUGH_RIDER" Tag="CLASS_ROUGH_RIDER" />
    <Row Type="ABILITY_ALPINE_TRAINING" Tag="CLASS_MELEE" />
    <Row Type="ABILITY_ALPINE_TRAINING" Tag="CLASS_RECON" />
    <Row Type="ABILITY_ALTITUDE_TRAINING" Tag="CLASS_RELIGIOUS_ALL" />
  </TypeTags>
  <RequirementSets>
    <Row RequirementSetId="BOARDING_REQ" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="RR_HOME" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="GOW_HS" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="MATTERHORN_OWN" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="MATTERHORN_SUB" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="EVEREST_OWN" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="EVEREST_SUB" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
    <Row RequirementSetId="PLOT_HILLS" RequirementSetType="REQUIREMENTSET_TEST_ALL" />
  </RequirementSets>
  <RequirementSetRequirements>
    <Row RequirementSetId="BOARDING_REQ" RequirementId="REQ_SEA" />
    <Row RequirementSetId="RR_HOME" RequirementId="REQ_HOME" />
    <Row RequirementSetId="GOW_HS" RequirementId="REQ_HS" />
    <Row RequirementSetId="MATTERHORN_OWN" RequirementId="REQ_MAP_M" />
    <Row RequirementSetId="MATTERHORN_SUB" RequirementId="REQ_LAND" />
    <Row RequirementSetId="MATTERHORN_SUB" RequirementId="REQ_ADJ_M" />
    <Row RequirementSetId="EVEREST_OWN" RequirementId="REQ_MAP_E" />
    <Row RequirementSetId="EVEREST_SUB" RequirementId="REQ_LAND" />
    <Row RequirementSetId="EVEREST_SUB" RequirementId="REQ_ADJ_E" />
    <Row RequirementSetId="PLOT_HILLS" RequirementId="REQ_HILLS" />
  </RequirementSetRequirements>
  <Requirements>
    <Row RequirementId="REQ_SEA" RequirementType="REQUIREMENT_OPPONENT_UNIT_DOMAIN_MATCHES" />
    <Row RequirementId="REQ_HOME" RequirementType="REQUIREMENT_UNIT_ON_HOME_CONTINENT" />
    <Row RequirementId="REQ_HS" RequirementType="REQUIREMENT_PLOT_ADJACENT_DISTRICT_TYPE_MATCHES" />
    <Row RequirementId="REQ_MAP_M" RequirementType="REQUIREMENT_MAP_HAS_FEATURE" />
    <Row RequirementId="REQ_MAP_E" RequirementType="REQUIREMENT_MAP_HAS_FEATURE" />
    <Row RequirementId="REQ_LAND" RequirementType="REQUIREMENT_UNIT_DOMAIN_MATCHES" />
    <Row RequirementId="REQ_ADJ_M" RequirementType="REQUIREMENT_PLOT_ADJACENT_FEATURE_TYPE_MATCHES" />
    <Row RequirementId="REQ_ADJ_E" RequirementType="REQUIREMENT_PLOT_ADJACENT_FEATURE_TYPE_MATCHES" />
    <Row RequirementId="REQ_HILLS" RequirementType="REQUIREMENT_PLOT_IS_HILLS" />
  </Requirements>
  <RequirementArguments>
    <Row RequirementId="REQ_SEA" Name="UnitDomain" Value="DOMAIN_SEA" />
    <Row RequirementId="REQ_MAP_M" Name="FeatureType" Value="FEATURE_MATTERHORN" />
    <Row RequirementId="REQ_MAP_E" Name="FeatureType" Value="FEATURE_EVEREST" />
    <Row RequirementId="REQ_LAND" Name="UnitDomain" Value="DOMAIN_LAND" />
    <Row RequirementId="REQ_ADJ_M" Name="FeatureType" Value="FEATURE_MATTERHORN" />
    <Row RequirementId="REQ_ADJ_E" Name="FeatureType" Value="FEATURE_EVEREST" />
  </RequirementArguments>
  <Modifiers>
    <Row ModifierId="amph_rivers" ModifierType="IGN_RIVER" />
    <Row ModifierId="heli_rivers" ModifierType="IGN_RIVER" />
    <Row ModifierId="boarding_gold" ModifierType="POST_UNIT" SubjectRequirementSetId="BOARDING_REQ" />
    <Row ModifierId="nihang_faith" ModifierType="POST_UNIT" />
    <Row ModifierId="mandekalu_gold" ModifierType="POST_UNIT" />
    <Row ModifierId="rr_culture" ModifierType="POST_UNIT" SubjectRequirementSetId="RR_HOME" />
    <Row ModifierId="native_gold" ModifierType="POST_PLAYER" />
    <Row ModifierId="gow_faith" ModifierType="POST_PLAYER" SubjectRequirementSetId="GOW_HS" />
    <Row ModifierId="matterhorn_grant" ModifierType="ALL_GRANT_AB"
         OwnerRequirementSetId="MATTERHORN_OWN" SubjectRequirementSetId="MATTERHORN_SUB" />
    <Row ModifierId="everest_grant" ModifierType="ALL_GRANT_AB"
         OwnerRequirementSetId="EVEREST_OWN" SubjectRequirementSetId="EVEREST_SUB" />
    <Row ModifierId="alpine_hills" ModifierType="IGN_TERRAIN" />
    <Row ModifierId="altitude_hills" ModifierType="IGN_TERRAIN" />
    <Row ModifierId="alpine_cs" ModifierType="UNIT_CS" SubjectRequirementSetId="PLOT_HILLS" />
  </Modifiers>
  <ModifierArguments>
    <Row ModifierId="amph_rivers" Name="Ignore" Value="true" />
    <Row ModifierId="heli_rivers" Name="Ignore" Value="true" />
    <Row ModifierId="boarding_gold" Name="YieldType" Value="YIELD_GOLD" />
    <Row ModifierId="boarding_gold" Name="PercentDefeatedStrength" Value="100" />
    <Row ModifierId="nihang_faith" Name="YieldType" Value="YIELD_FAITH" />
    <Row ModifierId="nihang_faith" Name="PercentDefeatedStrength" Value="50" />
    <Row ModifierId="mandekalu_gold" Name="YieldType" Value="YIELD_GOLD" />
    <Row ModifierId="mandekalu_gold" Name="PercentDefeatedStrength" Value="100" />
    <Row ModifierId="rr_culture" Name="YieldType" Value="YIELD_CULTURE" />
    <Row ModifierId="rr_culture" Name="PercentDefeatedStrength" Value="50" />
    <Row ModifierId="native_gold" Name="YieldType" Value="YIELD_GOLD" />
    <Row ModifierId="native_gold" Name="PercentDefeatedStrength" Value="50" />
    <Row ModifierId="native_gold" Name="OnlyWhenDefeatedEarlierEraUnit" Value="true" />
    <Row ModifierId="gow_faith" Name="YieldType" Value="YIELD_FAITH" />
    <Row ModifierId="gow_faith" Name="PercentDefeatedStrength" Value="50" />
    <Row ModifierId="matterhorn_grant" Name="AbilityType" Value="ABILITY_ALPINE_TRAINING" />
    <Row ModifierId="everest_grant" Name="AbilityType" Value="ABILITY_ALTITUDE_TRAINING" />
    <Row ModifierId="alpine_hills" Name="Ignore" Value="true" />
    <Row ModifierId="alpine_hills" Name="Type" Value="HILLS" />
    <Row ModifierId="altitude_hills" Name="Ignore" Value="true" />
    <Row ModifierId="altitude_hills" Name="Type" Value="HILLS" />
    <Row ModifierId="alpine_cs" Name="Amount" Value="3" />
  </ModifierArguments>
  <UnitPromotionModifiers>
    <Row UnitPromotionType="PROMOTION_AMPHIBIOUS" ModifierId="amph_rivers" />
    <Row UnitPromotionType="PROMOTION_BOARDING" ModifierId="boarding_gold" />
    <Row UnitPromotionType="PROMOTION_NIHANG_FAITH_FOR_VICTORIES" ModifierId="nihang_faith" />
  </UnitPromotionModifiers>
  <PolicyModifiers>
    <Row PolicyType="POLICY_NATIVE_CONQUEST" ModifierId="native_gold" />
  </PolicyModifiers>
  <BeliefModifiers>
    <Row BeliefType="BELIEF_GOD_OF_WAR" ModifierId="gow_faith" />
  </BeliefModifiers>
  <GameModifiers>
    <Row ModifierId="matterhorn_grant" />
    <Row ModifierId="everest_grant" />
  </GameModifiers>
  <UnitAbilityModifiers>
    <Row UnitAbilityType="ABILITY_IGNORE_CROSSING_RIVERS_COST" ModifierId="heli_rivers" />
    <Row UnitAbilityType="ABILITY_MANDEKALU" ModifierId="mandekalu_gold" />
    <Row UnitAbilityType="ABILITY_ROUGH_RIDER" ModifierId="rr_culture" />
    <Row UnitAbilityType="ABILITY_ALPINE_TRAINING" ModifierId="alpine_hills" />
    <Row UnitAbilityType="ABILITY_ALPINE_TRAINING" ModifierId="alpine_cs" />
    <Row UnitAbilityType="ABILITY_ALTITUDE_TRAINING" ModifierId="altitude_hills" />
  </UnitAbilityModifiers>
</GameInfo>
""")
        self.assertEqual(len(skipped), 1)
        self.assertIn("gow_faith", skipped[0])
        self.assertEqual(catalog["amph_rivers"], {"effects": {"ignore_rivers": 1}})
        self.assertEqual(catalog["heli_rivers"], {"effects": {"ignore_rivers": 1}})
        self.assertEqual(catalog["boarding_gold"], {"effects": {"gold_from_naval_kill_pct": 100}})
        self.assertEqual(catalog["nihang_faith"], {"effects": {"faith_on_kill_strength_pct": 50}})
        self.assertEqual(catalog["mandekalu_gold"], {"effects": {"gold_on_kill_strength_pct": 100}})
        self.assertEqual(
            catalog["rr_culture"],
            {"effects": {"culture_on_home_continent_kill_strength_pct": 50}},
        )
        self.assertEqual(catalog["native_gold"], {"effects": {"earlier_era_kill_gold_pct": 50}})
        self.assertEqual(
            catalog["matterhorn_grant"],
            {
                "collection": "all_units",
                "abilities": ["alpine_training"],
                "requirements": {
                    "all": [
                        {"unit_domain": "land"},
                        {"plot_adjacent_feature": "matterhorn"},
                    ],
                    "any": [
                        {"unit_tag": "class_melee"},
                        {"unit_tag": "class_recon"},
                    ],
                },
            },
        )
        self.assertEqual(
            catalog["everest_grant"],
            {
                "collection": "all_units",
                "abilities": ["altitude_training"],
                "requirements": {
                    "all": [
                        {"unit_domain": "land"},
                        {"plot_adjacent_feature": "mount_everest"},
                        {"unit_tag": "class_religious_all"},
                    ],
                },
            },
        )
        self.assertEqual(
            catalog["alpine_cs"],
            {
                "collection": "all_units",
                "effects": {"hills_combat_strength": 3},
                "requirements": {
                    "all": [
                        {"plot_is_hills": True},
                        {"unit_ability": "alpine_training"},
                    ],
                },
            },
        )
        self.assertEqual(
            wiring["features"],
            {
                "matterhorn": ["alpine_cs", "alpine_hills", "matterhorn_grant"],
                "mount_everest": ["altitude_hills", "everest_grant"],
            },
        )
        self.assertEqual(wiring["promotions"]["trehsool_mukh"], ["nihang_faith"])
        self.assertEqual(wiring["policies"]["native_conquest"], ["native_gold"])

    def test_the_catalog_text_is_byte_stable_and_integral(self):
        text = civ6_modifiers.catalog_json(
            {"b": {"effects": {"z": 2.0, "a": 1.0}}, "a": {"effects": {"m": -3.0}}}
        )
        self.assertEqual(
            text,
            '{\n  "a": {\n    "effects": {\n      "m": -3\n    }\n  },\n'
            '  "b": {\n    "effects": {\n      "a": 1,\n      "z": 2\n    }\n  }\n}\n',
        )


if __name__ == "__main__":
    unittest.main()
