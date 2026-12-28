"""A stopped desktop game with two rivals, a replan and a blocked return to an old government."""
from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile
import unittest
from unittest.mock import patch

import civ6_brain as brain
import workshop_relay as replay


class Recording(unittest.TestCase):
    def setUp(self):
        work = tempfile.TemporaryDirectory()
        self.addCleanup(work.cleanup)
        self.root = Path(work.name)
        self.native = self.root / "native"
        self.native.write_bytes(b"worker")
        self.content = self.root / "content"
        self.content.mkdir()
        (self.content / "CivvisPlanner.lua").write_text("test planner")
        (self.content / "CivvisSoloBody.lua").write_bytes(b"control\r\n")
        self.controller = replay.solo.body_sha256(self.content)
        self.game = dict(kind="solo_game", run="match", lineup="site", load_id="A" * 32, seats=[1, 3],
                         site_agents={"1": "holy", "3": "moonshot"}, no_religion=[3])
        self.save_setup()
        self.db = self.root / "orders.sqlite"
        self.replies = {}
        self.calls = []
        with closing(sqlite3.connect(self.db)) as db:
            db.executescript(brain.SCHEMA + "CREATE TABLE solo_load (run TEXT, load_id TEXT);")
            db.execute("INSERT INTO solo_load VALUES ('match', ?)", (self.game["load_id"],))
            for seat in self.game["seats"]:
                tag = f"match-p{seat}"
                folder = self.root / tag
                folder.mkdir()
                events = [dict(kind="seat", local_player=seat, run=tag, agent_body_sha256=self.controller)]
                decisions = []
                for turn, frame, current, orders in [
                        (80, 0, "CHIEFDOM", [("unit", 10, "MOVE_TO", 0, 1), ("unit", 20, "FORTIFY", None, None)]),
                        (80, 1, "CHIEFDOM", [("unit", 10, "RANGE_ATTACK", 1, 2)]),
                        (81, 0, "REPUBLIC", [("government", None, "CHIEFDOM", None, None)])]:
                    events.append(dict(kind="state", run=tag, turn=turn, frame=frame, government=current))
                    rows = [dict(zip(("kind", "subject", "verb", "x", "y"), row)) for row in orders]
                    decisions.append(dict(run=tag, decision=dict(turn=turn, frame=frame), orders=rows,
                                          binary_on_disk_sha256=replay.campaign.digest(self.native)))
                    brain.write_turn(db, tag, turn, orders if turn == 80 else [], frame)
                    lines = [f"{turn}\t{frame}\t{len(rows)}"]
                    lines.extend("\t".join("" if v is None else str(v) for v in order) for order in orders)
                    self.replies[seat, turn, frame] = ("\n".join(lines) + "\n").encode()
                events.append(dict(kind="state", run=tag, turn=81, frame=0, terminal_snapshot=True))
                for name, entries in [("events", events), ("decisions", decisions)]:
                    (folder / f"{name}.jsonl").write_text("".join(json.dumps(e) + "\n" for e in entries))

    def save_setup(self):
        (self.root / "events.jsonl").write_text(json.dumps(self.game) + "\n")

    def update(self, sql):
        with closing(sqlite3.connect(self.db)) as db, db:
            db.execute(sql)

    def ask(self, header, events):
        self.calls.append(header)
        self.assertEqual(json.loads(events.splitlines()[-1])["kind"], "state")
        return self.replies[header["seat"], header["turn"], header["frame"]]

    def check_game(self):
        with patch.object(replay.worker, "PackagedPlanner") as build:
            planner = build.return_value.__enter__.return_value
            planner.ask.side_effect = self.ask
            result = replay.verify(self.content, self.native, self.root)
            self.assertEqual([c.args for c in planner.start_match.call_args_list], [(1,), (3,)])
            return result["seats"]

    def test_decisions_and_database(self):
        before = {p: p.read_bytes() for p in self.root.rglob("*") if p.is_file()}
        seats = self.check_game()
        self.assertEqual(before, {p: p.read_bytes() for p in self.root.rglob("*") if p.is_file()})
        self.assertEqual([r["plan"] for r in seats.values()], ["workshop:holy", "workshop:moonshot"])
        self.assertEqual({r["table"] for r in self.calls}, {"holy:me,moonshot:no-prophet", "holy,moonshot:no-prophet:me"})
        for row in seats.values():
            self.assertEqual([row[k] for k in ("frames", "replans", "rows", "unit", "government_held")], [3, 1, 3, 3, 1])

    def test_live_rules_and_excluded_race(self):
        self.game.update(live_rules=True, open=["technology"])
        self.save_setup()
        self.assertEqual([r["plan"] for r in self.check_game().values()], ["civvis", "science"])

    def test_saved_specialty_and_adaptive_seat(self):
        self.game.update(lineup="mixed")
        self.save_setup()
        self.update("CREATE TABLE solo_plans (load_key TEXT, seat INTEGER, plan TEXT)")
        self.update("INSERT INTO solo_plans SELECT load_id,1,'moonshot' FROM solo_load")
        self.assertEqual([r["plan"] for r in self.check_game().values()], ["workshop:moonshot", "workshop:jack"])

    def test_wrong_worker_or_controller(self):
        self.native.write_text("other worker")
        with self.assertRaisesRegex(ValueError, "desktop worker"):
            self.check_game()
        (self.content / "CivvisSoloBody.lua").write_text("different")
        with self.assertRaisesRegex(ValueError, "controller"):
            self.check_game()

    def test_different_decision_before_guard(self):
        self.replies[3, 81, 0] = b"81\t0\t0\n"
        with self.assertRaisesRegex(ValueError, "seat 3 turn 81 frame 0 desktop decision differs at row 1"):
            self.check_game()

    def test_wrong_replan_order_after_guard(self):
        self.update("UPDATE orders SET y=99 WHERE run='match-p3' AND frame=1")
        with self.assertRaisesRegex(ValueError, "seat 3 turn 80 frame 1 database differs at row 1"):
            self.check_game()

    def test_stale_frames(self):
        self.update("UPDATE ready SET frame=0 WHERE turn=80")
        with self.assertRaisesRegex(ValueError, "ready frames"):
            self.check_game()

    def test_extra_order_but_skip_control_frames(self):
        self.update("INSERT INTO orders VALUES ('other',99,0,'flag',NULL,'stop',NULL,NULL,990)")
        self.check_game()
        self.update("UPDATE orders SET frame=0 WHERE run='other'")
        with self.assertRaisesRegex(ValueError, "unmatched published orders"):
            self.check_game()

    def test_wrong_load_and_extra_game(self):
        self.update("UPDATE solo_load SET load_id='other'")
        with self.assertRaisesRegex(ValueError, "another load"):
            self.check_game()
        with (self.root / "events.jsonl").open("a") as log:
            log.write(json.dumps(self.game) + "\n")
        with self.assertRaisesRegex(ValueError, "one game load"):
            self.check_game()

    def test_truncated_decisions(self):
        (self.root / "match-p1" / "decisions.jsonl").write_bytes(b"")
        with self.assertRaisesRegex(ValueError, "unmatched decisions"):
            self.check_game()

    def test_live_fixed_lineup_keeps_its_table(self):
        self.game.update(lineup="holy", live_rules=True)
        self.save_setup()
        self.assertEqual([r["plan"] for r in self.check_game().values()], ["religious", "civvis"])
        self.assertEqual(self.calls[0]["table"], "holy:me,jack:no-prophet")

    def test_wrong_sequence_instead_of_different_order(self):
        self.update("UPDATE orders SET seq=seq+8 WHERE run='match-p1' AND frame=1")
        with self.assertRaisesRegex(ValueError, "seat 1 turn 80 frame 1 database"):
            self.check_game()

    def test_kept_government_that_should_have_been_held(self):
        self.update("INSERT INTO orders VALUES ('match-p3',81,0,'government',NULL,'CHIEFDOM',NULL,NULL,0)")
        with self.assertRaisesRegex(ValueError, "seat 3 turn 81 frame 0 database"):
            self.check_game()

    def test_truncated_opening(self):
        for name, line in [("events.jsonl", 1), ("decisions.jsonl", 0)]:
            path = self.root / "match-p1" / name
            rows = path.read_text().splitlines(keepends=True)
            rows.pop(line)
            path.write_text("".join(rows))
        self.update("DELETE FROM orders WHERE run='match-p1' AND turn=80 AND frame=0")
        with self.assertRaisesRegex(ValueError, "frame 1 missing earlier frame"):
            self.check_game()

    def test_sibling_wal_is_read_without_writing_to_original(self):
        with closing(sqlite3.connect(self.db)) as db:
            db.execute("PRAGMA journal_mode=WAL")
            with db:
                db.execute("UPDATE ready SET count=999 WHERE run='match-p3'")
            wal = self.root / "orders.sqlite-wal"
            before = wal.read_bytes()
            with self.assertRaisesRegex(ValueError, "seat 3 ready frames"):
                self.check_game()
            self.assertEqual(before, wal.read_bytes())

    def test_incomplete_roster(self):
        self.game["site_agents"].pop("1")
        self.save_setup()
        with self.assertRaisesRegex(ValueError, "missing strategy"):
            self.check_game()

    def test_solo_setup_precedes_every_board(self):
        path = self.root / "match-p3" / "events.jsonl"
        path.write_text("".join(path.read_text().splitlines(keepends=True)[1:]))
        with self.assertRaisesRegex(ValueError, "seat 3 has a board before setup"):
            self.check_game()

    def test_defeated_rival_is_still_in_the_table_until_liberated(self):
        self.game["alive_seats"] = [1]
        self.save_setup()
        self.update("DELETE FROM ready WHERE run='match-p3'")
        self.update("DELETE FROM orders WHERE run='match-p3'")
        with patch.object(replay.worker, "PackagedPlanner") as build:
            build.return_value.__enter__.return_value.ask.side_effect = self.ask
            result = replay.verify(self.content, self.native, self.root)
            self.assertEqual(list(result["seats"]), [1])
            self.assertEqual(self.calls[0]["table"], "holy:me,moonshot:no-prophet")
        with (self.root / "events.jsonl").open("a") as log:
            log.write(json.dumps(dict(kind="solo_alive", run="match", alive_seats=[1, 3])) + "\n")
        with self.assertRaisesRegex(ValueError, "seat 3 turn 80 frame 0 database"):
            self.check_game()


if __name__ == "__main__":
    unittest.main()
