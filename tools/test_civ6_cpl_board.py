"""Private opening archive integrity, independent of the game or workshop."""
import copy
import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control import cpl_board as board  # noqa: E402


class GridChecks(unittest.TestCase):
    def setUp(self):
        root = tempfile.TemporaryDirectory()
        self.addCleanup(root.cleanup)
        self.out = Path(root.name)
        teams = [0, 1, 1, 0, 1, 0, 0, 1]
        request = dict(Teams=teams, MapSeed=87, GameSeed=57, PracticeMap="pangaea",
                       GameValues=dict(EXCLUDE_NATURAL_WONDERS=["FEATURE_NAMIB"]))
        checksum = 0
        for i in range(20):
            for value in (3, 0 if i == 0 else -1, -1, 0, 1):
                checksum = (checksum * 65599 + value + 1) % 2147483647
        seen = dict(board=f"5x4/{checksum}", seed="87", sync_seed="57", opening_turn="1", grid="v1",
                    wonders="FEATURE_EVEREST",
                    minor_seats=",".join(f"{i}:CIVILIZATION_{i}" for i in range(8, 20)),
                    minors=",".join(f"CIVILIZATION_{i}@{i % 5}:{i // 5}" for i in range(8, 20)))
        for n in range(8):
            seen[f"leader.{n}"] = f"LEADER_{n}"
            seen[f"team.{n}"] = str(teams[n])
            seen[f"start.{n}"] = f"{n % 5},{n // 5}"
        self.text = ("CPLGRID 1 5 4 1\nCPLTYPE t 3 TERRAIN_GRASS\nCPLTYPE f 0 FEATURE_EVEREST\n"
                     "CPLTILES 0 3,0,-1,0,1,1,0,5,-1,-1" + " 3,-1,-1,0,1,1,0,5,-1,-1" * 11
                     + "\nCPLTILES 12" + " 3,-1,-1,0,1,1,0,5,-1,-1" * 8 + "\nCPLGRIDEND 20\n")
        self.text += "".join(f"CIVVISCPL {key}={value}\n" for key, value in seen.items())
        self.log = self.out / "Automation.log"
        self.log.write_text(self.text)
        self.game = dict(requested=request, observed=seen)

    def test_full_archive_and_same_coarse_fingerprint_with_a_different_river_or_cliff(self):
        self.game["opening"] = receipt = board.archive(self.out, self.game)
        self.assertEqual(receipt["tiles"], 20)
        path = self.out / board.FILE
        self.assertEqual(path.stat().st_mode & 0o777, 0o600)
        data = json.loads(path.read_text())
        self.assertTrue(data["wrap_x"])
        self.assertEqual(data["tiles"][0][:3], ["TERRAIN_GRASS", "FEATURE_EVEREST", None])
        self.assertEqual(data["starts"][6], [1, 1])
        self.assertEqual(data["minors"]["CIVILIZATION_18"], [3, 3])
        self.assertEqual(board.archive(self.out, self.game, verify=True), receipt)
        with self.assertRaises(FileExistsError):
            board.archive(self.out, self.game)
        self.log.write_text(self.text.replace("CIVVISCPL seed=87", "CIVVISCPL seed=88"))
        with self.assertRaisesRegex(ValueError, "readback"):
            board.archive(self.out, self.game, verify=True)
        for replacement in (",2,0,5,", ",1,4,5,"):
            self.log.write_text(self.text.replace(",1,0,5,", replacement))
            with self.assertRaisesRegex(ValueError, "differs"):
                board.archive(self.out, self.game, verify=True)
        self.log.write_text(self.text)
        path.write_text("{}")
        with self.assertRaisesRegex(ValueError, "differs"):
            board.archive(self.out, self.game, verify=True)

    def test_reject_gaps_types_duplicates_and_invalid_masks(self):
        for old, new in (("CPLTILES 12", "CPLTILES 13"), ("CPLGRIDEND 20", ""),
                         ("CPLTYPE t 3", "CPLTYPE t 4"), ("CPLGRID 1", "CPLGRID 2"),
                         ("CPLTYPE f 0", "CPLTYPE t 3"), ("1,1,0,5,", "1,8,0,5,"),
                         ("1,1,0,5,", "1,1,0,4,"), ("CPLGRIDEND 20", "CPLGRIDEND 21")):
            with self.subTest(new=new), self.assertRaises(ValueError):
                board.read_grid(self.text.replace(old, new), self.game["observed"]["board"])
        with self.assertRaises(ValueError):
            board.read_grid(self.text * 2, self.game["observed"]["board"])

    def test_starting_armies_use_host_slots_and_match_the_settlers(self):
        layout = dict(width=84, height=54, starts=[[8 * i, 2] for i in range(8)],
                      minor_seats=[[11 + i, str(i)] for i in range(12)],
                      minors={str(i): [6 * i, 30] for i in range(12)})
        entries = {f"army.{i}": f"UNIT_SETTLER@{8*i}:2,UNIT_WARRIOR@{8*i+1}:2" for i in range(8)}
        entries["army.0"] = "UNIT_AZTEC_EAGLE_WARRIOR@1:2,UNIT_SETTLER@0:2"
        for n in range(12):
            entries[f"army.{11+n}"] = ",".join(sorted([f"CITY@{6*n}:30", f"UNIT_WARRIOR@{6*n}:30",
                                                       f"UNIT_WARRIOR@{6*n+1}:30"]))
        entries["army.11"] = entries["army.11"].replace("CITY@", "UNIT_SETTLER@")
        armies = board.armies(entries, layout)
        self.assertEqual(len(armies), 20)
        self.assertEqual(armies[0][0], ["UNIT_AZTEC_EAGLE_WARRIOR", 1, 2])
        self.assertEqual(armies[8][0], ["UNIT_SETTLER", 0, 30])
        self.assertEqual(armies[-1][0], ["CITY", 66, 30])
        for value in ("missing", "UNIT_SETTLER@1:2,UNIT_WARRIOR@1:2", "UNIT_SETTLER@0:2,UNIT_WARRIOR@9:2",
                      "UNIT_SETTLER@0:2,UNIT_WARRIOR@84:2", "CITY@0:2,UNIT_WARRIOR@1:2",
                      "UNIT_SETTLER@0:2,UNIT_TANK@1:2", "UNIT_SETTLER@0:2,UNIT_WARRIOR@1:2,UNIT_WARRIOR@2:2"):
            with self.subTest(value=value), self.assertRaises(ValueError):
                board.armies({**entries, "army.0": value}, layout)
        with self.assertRaises(ValueError):
            board.armies({**entries, "army.10": entries["army.11"]}, layout)
        del entries["army.22"]
        with self.assertRaises(ValueError):
            board.armies(entries, layout)

    def test_wrong_opening_evidence(self):
        for key, value in (("start.0", "1,0"), ("start.1", "5,0"), ("opening_turn", "2"),
                           ("seed", "88"), ("team.0", "1"), ("leader.0", "LEADER_1"),
                           ("minors", ""), ("minor_seats", "8:CIVILIZATION_10"), ("wonders", "FEATURE_NAMIB")):
            seen = copy.deepcopy(self.game["observed"])
            seen[key] = value
            with self.subTest(field=key), self.assertRaises(ValueError):
                board.opening(self.text, seen, self.game["requested"])


if __name__ == "__main__":
    unittest.main()
