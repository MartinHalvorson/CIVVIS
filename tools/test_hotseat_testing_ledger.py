#!/usr/bin/env python3
"""Unit tests for tools/hotseat_testing_ledger.py."""

from __future__ import annotations

import base64
import contextlib
import io
import json
import sys
import tempfile
import unittest
from pathlib import Path
from unittest.mock import patch

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

import hotseat_testing_ledger as ledger  # noqa: E402


def unattended_summary(**overrides) -> dict:
    base = {
        "tag": "hotseat-20261214T010000Z",
        "started": "2026-12-14T01:00:00Z",
        "utc": "2026-12-14T02:15:00Z",
        "players": 6,
        "civvis_seats": [0, 1],
        "seat_agents": {"0": "jack", "1": "holy"},
        "difficulty": "DIFFICULTY_DEITY",
        "map": "Continents.lua",
        "map_size": "MAPSIZE_SMALL",
        "speed": "GAMESPEED_ONLINE",
        "victories_off": ["VICTORY_DIPLOMATIC"],
        "rival_mods": [],
        "revision": "abc1234",
        "turn": 175,
        "result": {
            "kind": "victory",
            "ours": True,
            "winner_seat": 1,
            "victory_type": "VICTORY_RELIGIOUS",
            "turn": 175,
            "at": "2026-12-14T02:14:30Z",
        },
    }
    base.update(overrides)
    return base


class GameRowTest(unittest.TestCase):
    def test_finished_unattended_civvis_victory(self) -> None:
        row = ledger.game_row(unattended_summary(rival_mods=["romanholiday"]))
        self.assertEqual(row["tag"], "hotseat-20261214T010000Z")
        self.assertEqual(row["at"], "2026-12-14T01:00:00Z")
        self.assertEqual(row["ended"], "2026-12-14T02:14:30Z")
        self.assertEqual(row["players"], 6)
        self.assertEqual(row["civvis_seats"], 2)
        self.assertEqual(row["firaxis_seats"], 4)
        self.assertEqual(row["agents"], ["jack", "holy"])
        self.assertEqual(row["winner"], "holy")
        self.assertEqual(row["result_kind"], "victory")
        self.assertEqual(row["victory"], "VICTORY_RELIGIOUS")
        self.assertEqual(row["turn"], 175)
        self.assertEqual(row["diplomatic"], False)
        self.assertEqual(row["rival_mods"], ["romanholiday"])

    def test_finished_unattended_firaxis_win_and_defeat_and_time(self) -> None:
        firaxis_win = ledger.game_row(unattended_summary(
            result={"kind": "victory", "ours": False, "victory_type": "VICTORY_TECHNOLOGY", "turn": 210}
        ))
        self.assertEqual(firaxis_win["winner"], "firaxis")
        self.assertEqual(firaxis_win["victory"], "VICTORY_TECHNOLOGY")

        defeat = ledger.game_row(unattended_summary(
            result={"kind": "defeat", "turn": 90}
        ))
        self.assertEqual(defeat["winner"], "firaxis")
        self.assertEqual(defeat["victory"], "elimination")

        time_end = ledger.game_row(unattended_summary(
            civvis_seats=[0, 1], players=2,
            result={"kind": "time", "turn": 250},
        ))
        self.assertEqual(time_end["firaxis_seats"], 0)
        self.assertEqual(time_end["winner"], "time")
        self.assertEqual(time_end["victory"], "time")

    def test_rejects_person_centaur_unfinished_and_faulted_runs(self) -> None:
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(person="dev", person_seat=0))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(person_seat=0))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(), earlier=[{"tag": "first", "person": "dev", "person_seat": 0}])
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(result=None))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(setup_fault="VICTORY_DIPLOMATIC still on"))
        with self.assertRaises(ledger.NotRecorded):
            ledger.game_row(unattended_summary(civvis_seats=[]))


class PublishAndCliTest(unittest.TestCase):
    def test_publish_creates_dedups_and_retries_race(self) -> None:
        stored: dict[str, tuple[str, str]] = {}
        puts = []

        def fake_api(repo, *args, body=None):
            if "-X" in args and "PUT" in args:
                payload = json.loads(body.decode("utf-8"))
                puts.append(payload)
                if len(puts) == 1:
                    # Simulate one compare-and-swap conflict on the first write.
                    return 1, b"", "HTTP 409 conflict"
                text = base64.b64decode(payload["content"]).decode("utf-8")
                stored["file"] = (text, f"sha-{len(puts)}")
                return 0, b"{}", ""
            if "file" not in stored:
                return 1, b"", "HTTP 404 Not Found"
            text, sha = stored["file"]
            out = json.dumps({"sha": sha, "content": base64.b64encode(text.encode()).decode()}).encode()
            return 0, out, ""

        row1 = ledger.game_row(unattended_summary())
        self.assertEqual(ledger.publish(row1, api=fake_api, repo=Path("/tmp")), "published")
        self.assertEqual(len(puts), 2)
        self.assertEqual(ledger.publish(row1, api=fake_api, repo=Path("/tmp")), "already")
        # Same start timestamp under a resumed run tag is deduplicated.
        row_resumed = ledger.game_row(unattended_summary(tag="hotseat-20261214T010000Z-resume"))
        self.assertEqual(ledger.publish(row_resumed, api=fake_api, repo=Path("/tmp")),
                         "already, as hotseat-20261214T010000Z")
        # A distinct game is appended.
        row2 = ledger.game_row(unattended_summary(
            tag="hotseat-20261214T050000Z",
            started="2026-12-14T05:00:00Z",
            utc="2026-12-14T06:00:00Z",
        ))
        self.assertEqual(ledger.publish(row2, api=fake_api, repo=Path("/tmp")), "published")
        rows = ledger.parse_rows(stored["file"][0])
        self.assertEqual(sorted(rows), ["hotseat-20261214T010000Z", "hotseat-20261214T050000Z"])

    def test_cli_record_dry_run_and_centaur_chain_rejection(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            run_dir = root / "hotseat-auto-1"
            run_dir.mkdir()
            (run_dir / "summary.json").write_text(json.dumps(unattended_summary(tag="hotseat-auto-1")))
            out = io.StringIO()
            with contextlib.redirect_stdout(out):
                code = ledger.main(["record", str(run_dir), "--dry-run"])
            self.assertEqual(code, 0)
            parsed = json.loads(out.getvalue())
            self.assertEqual(parsed["tag"], "hotseat-auto-1")

            # Now simulate an unattended run resumed from a person's run.
            first = root / "dev-run-1"
            first.mkdir()
            (first / "summary.json").write_text(json.dumps({"tag": "dev-run-1", "person": "dev", "person_seat": 0}))
            resumed = root / "centaur-run-2"
            resumed.mkdir()
            (resumed / "table.json").write_text(json.dumps({"resumed_from": "dev-run-1"}))
            (resumed / "summary.json").write_text(json.dumps(unattended_summary(tag="centaur-run-2")))
            err = io.StringIO()
            with contextlib.redirect_stderr(err):
                code = ledger.main(["record", str(resumed), "--dry-run"])
            self.assertEqual(code, 2)
            self.assertIn("centaur", err.getvalue())

    def test_cli_list_prints_readable_lines(self) -> None:
        row = ledger.game_row(unattended_summary())
        text = ledger.rows_text({row["tag"]: row})
        out = io.StringIO()
        with patch.object(ledger, "branch_record", return_value=(text, "sha-1")), \
                contextlib.redirect_stdout(out):
            code = ledger.main(["list"])
        self.assertEqual(code, 0)
        self.assertIn("2 CIVVIS + 4 Firaxis", out.getvalue())
        self.assertIn("hotseat-20261214T010000Z", out.getvalue())


if __name__ == "__main__":
    unittest.main()
