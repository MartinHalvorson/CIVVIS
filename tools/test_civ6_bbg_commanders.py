"""Commander action checks, with an optional accepted gameplay cache."""

import json
import os
import sqlite3
import sys
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_bbg_commanders as grants  # noqa: E402
import civ6_bbg_overlay as overlay  # noqa: E402


class Commanders(unittest.TestCase):
    def test_an_army_needs_the_right_person_target_and_eligible_unit(self):
        db = sqlite3.connect(":memory:")
        self.addCleanup(db.close)
        db.row_factory = sqlite3.Row
        db.executescript("""
            CREATE TABLE GreatPersonIndividuals (
                GreatPersonIndividualType, ActionRequiresMilitaryUnitDomain,
                ActionRequiresUnitMilitaryFormation, ActionRequiresPlayerRelicSlot);
            CREATE TABLE GreatPersonIndividualActionModifiers (
                GreatPersonIndividualType, ModifierId, AttachmentTargetType);
            CREATE TABLE Modifiers (
                ModifierId, ModifierType, RunOnce, Permanent, OwnerRequirementSetId,
                SubjectRequirementSetId);
            CREATE TABLE ModifierArguments (ModifierId, Name, Value);
            INSERT INTO GreatPersonIndividuals VALUES
                ('GREAT_PERSON_INDIVIDUAL_JOAN_OF_ARC','DOMAIN_LAND','STANDARD_MILITARY_FORMATION',0);
            INSERT INTO GreatPersonIndividualActionModifiers VALUES
                ('GREAT_PERSON_INDIVIDUAL_JOAN_OF_ARC','formation',
                 'GREAT_PERSON_ACTION_ATTACHMENT_TARGET_UNIT_DOMAIN_MILITARY_IN_TILE');
            INSERT INTO Modifiers VALUES
                ('formation','MODIFIER_PLAYER_UNIT_ADJUST_MILITARY_FORMATION',1,1,NULL,NULL);
            INSERT INTO ModifierArguments VALUES
                ('formation','MilitaryFormationType','ARMY_MILITARY_FORMATION');
        """)
        expected = grants.ACTIVATIONS["joan_of_arc"]
        self.assertEqual(grants.actions(db, "joan_of_arc"), expected)
        for change in [
            "UPDATE GreatPersonIndividuals SET ActionRequiresPlayerRelicSlot=1",
            "UPDATE GreatPersonIndividuals SET ActionRequiresUnitMilitaryFormation=NULL",
            "UPDATE GreatPersonIndividualActionModifiers SET AttachmentTargetType='PLAYER'",
            "UPDATE Modifiers SET OwnerRequirementSetId='foreign'",
            "UPDATE ModifierArguments SET Value='CORPS_MILITARY_FORMATION'",
            "DELETE FROM GreatPersonIndividualActionModifiers",
        ]:
            with self.subTest(change=change):
                db.execute(change)
                self.assertNotEqual(grants.actions(db, "joan_of_arc"), expected)
                db.rollback()

    def test_replaced_deeds_remove_the_old_effects(self):
        league = json.loads((overlay.OUT / "great_people.json").read_text())
        self.assertIsNone(league["joan_of_arc"]["effects"]["relics"])
        self.assertIsNone(league["napoleon_bonaparte"]["effects"]["land_unit_formation"])
        self.assertIsNone(league["boudica"]["gifts"]["errand"])
        self.assertIsNone(league["douglas_macarthur"]["effects"]["oil_per_turn"])
        self.assertIsNone(league["sudirman"]["gifts"]["keeps"])
        self.assertIsNone(league["ferdinand_magellan"]["effects"]["plot_luxury"])
        self.assertIsNone(league["rajendra_chola"]["effects"]["naval_combat_strength"])

    @unittest.skipUnless(os.environ.get("CIVVIS_CPL_DATABASE"), "requires a local gameplay cache")
    def test_accepted_game_and_committed_retirements_agree(self):
        ours = overlay.Ours()
        people = ours.file("great_people")
        changes = grants.changes(Path(os.environ["CIVVIS_CPL_DATABASE"]))
        self.assertEqual(changes.keys(), grants.ACTIVATIONS.keys())
        for name, fields in changes.items():
            people[name].update(fields)
        league = json.loads((overlay.OUT / "great_people.json").read_text())
        patch = overlay.overlay_of(ours.shipped["great_people"], people)
        for name in changes:
            for field, value in patch[name].items():
                self.assertEqual(league[name][field], value, (name, field))


if __name__ == "__main__":
    unittest.main()
