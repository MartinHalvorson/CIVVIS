"""Regression tests for the one supported continuous-screen status reader."""
from __future__ import annotations

import json
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import continuous_screen_status as status


def header(first: int = 100, games: int = 1, players: int = 6) -> dict:
    return {
        "kind": "header",
        "players": players,
        "all_seats": True,
        "design": "independent",
        "batch": {
            "target_games": games,
            "target_seats": games * players,
            "seed_first": first,
            "seed_last": first + games - 1,
        },
    }


def game(seed: int, ordinal: int = 0, players: int = 6) -> list[dict]:
    winner = players - 1
    return [
        {
            "kind": "game",
            "seed": seed,
            "arm": 0,
            "game": ordinal,
            "seat": seat,
            "winner": winner,
            "win": seat == winner,
        }
        for seat in range(players)
    ]


def mixed_header(first: int = 100, cpl: int = 1, standard: int = 1) -> dict:
    """A segment that deals ``cpl`` games of ten seats beside its standard ones."""
    record = header(first, cpl + standard)
    record["table_mix"] = "cpl:1,standard:1"
    record["tables"] = {"cpl": {"players": 10, "games": cpl},
                        "standard": {"players": 6, "games": standard}}
    record["batch"]["target_seats"] = cpl * 10 + standard * 6
    return record


def cpl_game(seed: int, ordinal: int = 0) -> list[dict]:
    return [{**row, "table": "cpl"} for row in game(seed, ordinal, players=10)]


def write(path: Path, records: list[dict]) -> None:
    path.write_text("\n".join(json.dumps(record) for record in records) + "\n",
                    encoding="utf-8")


class ContinuousScreenStatus(unittest.TestCase):
    def status(self, records: list[dict]) -> dict:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            write(path, records)
            return status.summarize(path)

    def test_six_seat_records_are_one_game_not_six(self):
        summary = self.status([header(), *game(100)])
        self.assertEqual(summary["complete_games"], 1)
        self.assertEqual(summary["complete_seats"], 6)
        self.assertEqual(summary["wins"], 1)
        self.assertEqual(summary["records"], 7)
        self.assertEqual(summary["header_records"], 1)
        self.assertEqual(summary["seat_records"], 6)
        self.assertNotEqual(summary["records"], summary["complete_games"],
                            "physical JSONL records are never reported as games")

    def test_segments_sum_targets_but_group_games_by_seed(self):
        summary = self.status([
            header(100), *game(100, 0),
            header(200), *game(200, 0),
        ])
        self.assertEqual(summary["complete_games"], 2)
        self.assertEqual(summary["complete_seats"], 12)
        self.assertEqual(summary["target_games"], 2)
        self.assertEqual(summary["target_seats"], 12)
        self.assertEqual(summary["played_seed_window"], [100, 200])

    def test_a_mixed_segment_counts_ten_seats_at_one_table_and_six_at_the_other(self):
        summary = self.status([mixed_header(), *cpl_game(100), *game(101, 1)])
        self.assertEqual((summary["complete_games"], summary["complete_seats"]), (2, 16))
        self.assertEqual((summary["target_games"], summary["target_seats"]), (2, 16))
        self.assertFalse(summary["partial"])
        self.assertEqual(summary["reserved_seed_windows"][0]["table_mix"], "cpl:1,standard:1")
        self.assertNotIn("table_mix", self.status([header(), *game(100)])["reserved_seed_windows"][0])

    def test_a_mixed_segment_refuses_a_game_that_is_not_one_of_its_tables(self):
        short, stray, torn = cpl_game(100)[:-1], cpl_game(100), cpl_game(100)
        for row in stray:
            row["table"] = "duel"
        del torn[3]["table"]
        for rows in (short, stray, torn, game(100, players=10)):
            with self.assertRaises(status.LedgerError):
                self.status([mixed_header(), *rows])
        # Nor may a standard segment hold a CPL game.
        with self.assertRaisesRegex(status.LedgerError, "does not declare"):
            self.status([header(), *cpl_game(100)])

    def test_a_mixed_header_must_add_up(self):
        for change in ({"tables": None}, {"tables": {"cpl": {"players": 10, "games": 2}}}):
            with self.assertRaises(status.LedgerError):
                self.status([{**mixed_header(), **change}])

    def test_incomplete_game_fails_instead_of_becoming_a_smaller_count(self):
        records = [header(), *game(100)[:-1]]
        with self.assertRaisesRegex(status.LedgerError, "has 5 seat rows"):
            self.status(records)

    def test_duplicate_seat_fails_instead_of_double_counting(self):
        records = [header(), *game(100)]
        records[-1]["seat"] = 4
        with self.assertRaisesRegex(status.LedgerError, "has seats"):
            self.status(records)

    def test_multiple_or_missing_winners_fail(self):
        records = [header(), *game(100)]
        records[1]["win"] = True
        with self.assertRaisesRegex(status.LedgerError, "winning seats"):
            self.status(records)

    def test_analyzer_must_agree_with_the_validated_ledger(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            rows = root / "rows.jsonl"
            analysis = root / "analysis.json"
            write(rows, [header(), *game(100)])
            summary = status.summarize(rows)
            analysis.write_text(json.dumps({
                "kind": "gene_screen_analysis",
                "games": 1,
                "seats": 6,
                "batch": {
                    "complete_games": 1,
                    "complete_seats": 6,
                    "target_games": 1,
                    "target_seats": 6,
                },
            }), encoding="utf-8")
            status.validate_analysis(summary, analysis)
            bad = json.loads(analysis.read_text(encoding="utf-8"))
            bad["games"] = 7
            analysis.write_text(json.dumps(bad), encoding="utf-8")
            with self.assertRaisesRegex(status.LedgerError, "games=7"):
                status.validate_analysis(summary, analysis)


def ledger_bytes(records: list[dict]) -> bytes:
    return ("\n".join(json.dumps(record) for record in records) + "\n").encode("utf-8")


class IncrementalSummary(unittest.TestCase):
    """The incremental reader gives the whole-file reader's answer or refusal."""

    def outcome(self, read):
        try:
            return ("status", read())
        except status.LedgerError as error:
            return ("refused", str(error))

    def assert_agrees_at_every_byte(self, data: bytes) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            path.write_bytes(b"")
            reader = status.IncrementalSummary(path)
            for cut in range(len(data) + 1):
                with path.open("ab") as ledger:
                    ledger.write(data[cut - 1:cut] if cut else b"")
                self.assertEqual(self.outcome(reader.summarize),
                                 self.outcome(lambda: status.summarize(path)), f"at byte {cut}")

    def test_a_growing_ledger_reads_the_same_at_every_byte(self):
        census = {"census": "x" * 40, "victory": "score"}
        records = [header(100, games=3), *game(100, 0), {**game(101, 1)[0], **census},
                   *game(101, 1)[1:], *game(102, 2), header(200, games=1), *game(200)]
        data = ledger_bytes(records)
        # A blank line between two games is a line number, not a record.
        data = data.replace(b"\n", b"\n\n", 7)
        self.assert_agrees_at_every_byte(data)

    def test_a_refused_line_is_refused_every_time_after_it(self):
        good = ledger_bytes([header(100, games=2), *game(100, 0)])
        bad = b'{"kind": "game", "seed": 101\n'
        self.assert_agrees_at_every_byte(good + bad + ledger_bytes(game(101, 1)))

    def test_a_replaced_or_rewritten_ledger_is_read_from_its_start(self):
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            write(path, [header(100, games=3), *game(100, 0), *game(101, 1)])
            reader = status.IncrementalSummary(path)
            self.assertEqual(reader.summarize()["complete_games"], 2)
            # Replaced by another file under the same name.
            other = Path(tmp) / "other.jsonl"
            write(other, [header(100, games=3), *game(102, 2)])
            other.replace(path)
            self.assertEqual(reader.summarize(), status.summarize(path))
            # Rewritten in place, longer than what was read, with other bytes.
            with path.open("r+b") as ledger:
                ledger.write(ledger_bytes([header(100, games=3), *game(100, 0), *game(102, 2),
                                           *game(101, 1)]))
            self.assertEqual(reader.summarize(), status.summarize(path))
            self.assertEqual(reader.summarize()["complete_games"], 3)
            # Shortened.
            write(path, [header(100, games=3), *game(101, 1)])
            self.assertEqual(reader.summarize(), status.summarize(path))

    def test_a_kept_row_holds_every_key_the_count_reads(self):
        # The readers keep only `_COUNTED_KEYS` of a seat row; a key the
        # count reads that is not kept would read as absent, so discover the
        # keys from the count itself instead of trusting the list.
        import inspect
        import re

        source = inspect.getsource(status._summarize)
        read = set(re.findall(r'row(?:\.get\(|\[)"(\w+)"', source))
        read |= set(re.findall(r'winners\[0\]\["(\w+)"\]', source))
        self.assertTrue(read, "no row key found in _summarize; update this test's pattern")
        self.assertLessEqual(read, set(status._COUNTED_KEYS))
        with tempfile.TemporaryDirectory() as tmp:
            path = Path(tmp) / "rows.jsonl"
            write(path, [header(), *[{**row, "census": [1] * 50} for row in game(100)]])
            lines = status._Lines()
            for text in path.read_text(encoding="utf-8").splitlines(keepends=True):
                lines.take(text)
            self.assertTrue(all(set(row) <= set(status._COUNTED_KEYS) for _, row in lines.rows))


if __name__ == "__main__":
    unittest.main()
