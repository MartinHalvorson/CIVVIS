import copy
import json
from pathlib import Path
import subprocess
import tempfile
import unittest

import live_t9_status as status


TAG = "civvis-t9-20261203T174024Z"
WIN = {"tag": TAG, "difficulty": "DIFFICULTY_DEITY", "leader": "LEADER_GILGAMESH", "turns": 250,
       "outcome": "win", "victory": "VICTORY_SCORE"}


def native(row=WIN):
    defeat = row["outcome"] == "defeat"
    event = {"kind": "defeat", "ours": True} if defeat else {
        "kind": "victory", "victory_type": row["victory"], "won": row["outcome"] == "win"}
    return {"seat": {**copy.deepcopy(status.PROFILE), "kind": "seat", "ctx": "agent", "run": row["tag"],
                     "leader": row["leader"], "map_seed": -1695464319, "game_seed": -1695464320},
            "outcome": {**event, "ctx": "agent", "run": row["tag"],
                        "turn": row["turns"] + (not defeat and row["victory"] == "VICTORY_SCORE")},
            "last_turn": row["turns"], "turns_played": 71}


class LiveT9StatusTest(unittest.TestCase):
    def test_score_tick_and_absolute_turn(self):
        document = native()
        self.assertIsNone(status.verify(WIN, document))
        for changed in (249, 252, "251"):
            document["outcome"]["turn"] = changed
            self.assertEqual(status.verify(WIN, document), "native_turn_mismatch")
        self.assertEqual(status.verify({**WIN, "turns": 71}, native()), "native_turn_mismatch")

    def test_wrong_profile_and_non_boolean_victory_switches(self):
        for field, value in (("difficulty", "DIFFICULTY_IMMORTAL"), ("map", "Continents.lua"),
                             ("players", 2.0), ("speed", "GAMESPEED_STANDARD"), ("max_turns", 251),
                             ("victories", {**status.PROFILE["victories"], "conquest": 1}),
                             ("victories", {**status.PROFILE["victories"], "religious": True})):
            with self.subTest(field=field, value=value):
                document = native()
                document["seat"][field] = value
                self.assertEqual(status.verify(WIN, document), "native_profile_mismatch")

    def test_outcome_run_seat_and_verdict_must_agree(self):
        for section, field, value, expected in (("seat", "leader", "LEADER_TRADER", "native_seat_identity_mismatch"),
                                               ("seat", "ctx", "rival", "native_seat_identity_mismatch"),
                                               ("outcome", "run", "other", "no_native_terminal_event"),
                                               ("outcome", "victory_type", "VICTORY_CULTURE", "native_verdict_mismatch"),
                                               ("outcome", "won", 1, "native_verdict_mismatch")):
            with self.subTest(section=section, field=field):
                document = native()
                document[section][field] = value
                self.assertEqual(status.verify(WIN, document), expected)

    def test_defeat_requires_our_native_event_and_a_matching_turn(self):
        row = {**WIN, "outcome": "defeat", "turns": 12, "victory": None}
        summary = native(row)
        self.assertIsNone(status.verify(row, summary))
        summary["outcome"]["ours"] = False
        self.assertEqual(status.verify(row, summary), "native_verdict_mismatch")
        summary["outcome"].update(ours=True, turn=11)
        self.assertEqual(status.verify(row, summary), "native_turn_mismatch")

    def test_continuations_require_independent_verification(self):
        loss = {**WIN, "outcome": "rival_victory", "victory": "VICTORY_CONQUEST", "turns": 120}
        false_win = {**WIN, "tag": TAG + "-cont1"}
        pending = {**WIN, "tag": "civvis-t9-20261203T174025Z", "outcome": "unfinished"}
        missing = {**WIN, "tag": "civvis-t9-20261203T174026Z"}
        wrong_tourney = {**WIN, "tag": TAG.replace("-t9-", "-t90-")}
        other_level = {**WIN, "tag": "civvis-t9-20261203T174027Z", "difficulty": "DIFFICULTY_IMMORTAL"}
        malformed = {**WIN, "tag": [TAG]}
        false_doc = native(false_win)
        false_doc["seat"]["victories"]["technology"] = True
        origin = {"source": "file fixture", "ref": None}
        with tempfile.TemporaryDirectory() as directory:
            runs = Path(directory)
            for row, summary in ((loss, native(loss)), (false_win, false_doc)):
                target = runs / row["tag"] / "summary.json"
                target.parent.mkdir()
                target.write_text(json.dumps(summary), encoding="utf-8")
            report = status.audit([false_win, pending, wrong_tourney, malformed, loss, missing, other_level],
                                  origin, runs, runs)
        self.assertEqual(report["exact_native_games"], 1)
        self.assertEqual(report["wins"], 0)
        self.assertEqual(report["verified"][0]["evidence"], "local_native_summary")
        self.assertEqual(report["loss_types"], {"VICTORY_CONQUEST": 1})
        self.assertEqual(report["by_leader"], {"LEADER_GILGAMESH": {"games": 1, "wins": 0}})
        self.assertEqual(report["rejected_segments"][TAG], {false_win["tag"]: ["native_profile_mismatch"]})
        self.assertEqual(report["without_terminal_result"], {pending["tag"]: ["unfinished"]})
        self.assertEqual(report["unverified_or_wrong_profile"], {missing["tag"]: {missing["tag"]: ["no_native_summary"]}})

    def test_pinned_commit_and_published_summary_precedence(self):
        with tempfile.TemporaryDirectory() as directory:
            repo = Path(directory)
            args = status.argparse.Namespace(ref="HEAD", repo=repo)

            def git(*argv):
                return subprocess.check_output(["git", "-C", directory, *argv], text=True).strip()

            git("init", "-q")
            git("config", "user.email", "fixture@example.test")
            git("config", "user.name", "T9 test")
            published = repo / "runs" / TAG / "summary.json"
            published.parent.mkdir(parents=True)
            published.write_text("[]", encoding="utf-8")
            (repo / "results.jsonl").write_text(json.dumps(WIN) + "\n", encoding="utf-8")
            git("add", ".")
            git("commit", "-qm", "pinned evidence")
            rows, origin = status.load(args)
            self.assertEqual(origin["ref"], git("rev-parse", "HEAD"))

            local = repo / "local" / TAG / "summary.json"
            local.parent.mkdir(parents=True)
            local.write_text(json.dumps(native()), encoding="utf-8")
            published.write_bytes(local.read_bytes())
            git("add", "runs")
            git("commit", "-qm", "new evidence")
            report = status.audit(rows, origin, repo, repo / "local")
            self.assertEqual(report["unverified_or_wrong_profile"], {TAG: {TAG: ["invalid_native_summary"]}})
            rows, origin = status.load(args)
            report = status.audit(rows, origin, repo, repo / "local")
            self.assertEqual(report["wins"], 1)
            self.assertEqual(report["verified"][0]["evidence"], "published_native_summary")

    def test_two_verified_segments_count_once(self):
        loss = {**WIN, "outcome": "rival_victory", "victory": "VICTORY_CONQUEST", "turns": 110}
        win = {**WIN, "tag": TAG + "-cont1"}
        with tempfile.TemporaryDirectory() as directory:
            runs = Path(directory)
            for row in (loss, win):
                target = runs / row["tag"] / "summary.json"
                target.parent.mkdir()
                target.write_text(json.dumps(native(row)), encoding="utf-8")
            report = status.audit([loss, win], {"source": "file fixture", "ref": None}, runs, runs)
        self.assertEqual(report["exact_native_games"], 1)
        self.assertEqual(report["wins"], 1)
        self.assertEqual(report["verified"][0]["tag"], win["tag"])

    def test_continuation_requires_original_native_duel_not_just_two_survivors(self):
        won = {**WIN, "tag": TAG + "-cont1", "players": 2}
        opening = {**WIN, "outcome": "unfinished", "victory": None, "turns": 129}
        with tempfile.TemporaryDirectory() as directory:
            runs = Path(directory)
            resumed = runs / won["tag"] / "summary.json"
            root = runs / TAG / "summary.json"
            for path in (resumed, root):
                path.parent.mkdir()
            resumed.write_text(json.dumps(native(won)), encoding="utf-8")

            def audit():
                return status.audit([opening, won], {"source": "file fixture", "ref": None}, runs, runs)

            self.assertEqual(audit()["unverified_or_wrong_profile"][TAG][won["tag"]],
                             ["no_native_root_summary"])
            doc = native(WIN)
            doc.update(outcome=None, last_turn=129)
            for field, value, reason in (("players", 3, "native_root_profile_mismatch"),
                                         ("run", won["tag"], "native_root_seat_identity_mismatch"),
                                         ("game_seed", 20, "native_root_seed_mismatch")):
                with self.subTest(field=field):
                    root.write_text(json.dumps({**doc, "seat": {**doc["seat"], field: value}}), encoding="utf-8")
                    self.assertEqual(audit()["unverified_or_wrong_profile"][TAG][won["tag"]], [reason])
            root.write_text(json.dumps(doc), encoding="utf-8")
            report = audit()
            self.assertEqual((report["exact_native_games"], report["wins"]), (1, 1))
            self.assertEqual(report["verified"][0]["root_evidence"], "local_native_summary")


if __name__ == "__main__":
    unittest.main()
