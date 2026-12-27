#!/usr/bin/env python3
"""Which reports and archives a job's checkout goes back for."""

from __future__ import annotations

import json
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import checkout_reports  # noqa: E402
import evidence_floor  # noqa: E402
import test_no_personal_information as personal  # noqa: E402


def batch(day: int, seats: int = 60_000) -> str:
    return f"docs/gene_screens/2026-12-{day:02d}-standard-continuous-{seats}-total-seats-202612{day:02d}T040214Z-7dd9.json"


class Checkout(unittest.TestCase):
    """A repository of thirty reports, cloned as the two jobs check it out."""

    def setUp(self):
        made = tempfile.TemporaryDirectory()
        self.addCleanup(made.cleanup)
        origin, self.root = Path(made.name) / "origin", Path(made.name) / "clone"
        self.git(origin.parent, "init", "-q", "-b", "main", str(origin))
        files = {batch(day): json.dumps({"games": 10_000, "day": day}) for day in range(1, 31)}
        files |= {"docs/gene_ledger.json": json.dumps({"sources": [{"path": batch(2)}], "reporting_batches": [{"path": batch(30)}]}),
                  "docs/performance/a.json.gz": "turns", "docs/performance/timings.json": "{}",
                  "docs/gene_screens/fires/replies.json.gz": "orders", "docs/gene_screens/studies/b.json.gz": "more",
                  "docs/gene_screens/probe.json": "{}", "docs/eval/note.md": "read", "docs/eval/evidence.json": "{}",
                  "docs/eval/a.tar.xz": "a", "docs/eval/b.json.gz": "b", "docs/eval/deeper/c.tar.xz": "c",
                  "tools/test_old.py": f'NAME = "{batch(4).rsplit("/", 1)[-1]}"\n'}
        for name, text in files.items():
            (origin / name).parent.mkdir(parents=True, exist_ok=True)
            (origin / name).write_text(text, encoding="utf-8")
        self.git(origin, "add", ".")
        self.git(origin, "-c", "user.name=t", "-c", "user.email=t@example.invalid", "commit", "-qm", "all")
        self.git(origin.parent, "clone", "-q", "--no-checkout", str(origin), str(self.root))
        # As `actions/checkout` does it: the setting, the patterns, the files.
        self.git(self.root, "config", "core.sparseCheckout", "true")
        rules = self.root / ".git" / "info" / "sparse-checkout"
        rules.parent.mkdir(exist_ok=True)
        rules.write_text("/*\n" + "".join(f"!{pattern}\n" for pattern in checkout_reports.LEFT_OUT), encoding="utf-8")
        self.git(self.root, "checkout", "-q", "main")

    @staticmethod
    def git(where: Path, *args: str) -> None:
        subprocess.run(["git", "-C", str(where), *args], check=True, capture_output=True)

    def here(self) -> set[int]:
        return {day for day in range(1, 31) if (self.root / batch(day)).exists()}

    def test_the_batch_reports_and_the_archives_alone_are_left_out(self):
        self.assertEqual(checkout_reports.left_out(self.root), [batch(day) for day in range(1, 31)])
        archives = ["docs/eval/a.tar.xz", "docs/eval/b.json.gz", "docs/eval/deeper/c.tar.xz"]
        self.assertEqual(checkout_reports.left_out(self.root, checkout_reports.ARCHIVES), archives)
        for kept in ("docs/gene_screens/probe.json", "docs/eval/note.md", "docs/eval/evidence.json"):
            self.assertTrue((self.root / kept).exists(), kept)

    def test_an_archive_comes_back_when_the_pull_request_changes_it(self):
        changed = self.root / "changed"
        changed.write_text("docs/eval/b.json.gz\0", encoding="utf-8")
        absent = checkout_reports.left_out(self.root, checkout_reports.FOLDER, checkout_reports.ARCHIVES)
        wanted = checkout_reports.needed(absent, self.root, str(changed))
        self.assertEqual([path for path in wanted if "eval" in path], ["docs/eval/b.json.gz"])
        checkout_reports.bring(self.root, wanted)
        self.assertEqual((self.root / "docs/eval/b.json.gz").read_text(encoding="utf-8"), "b")
        self.assertFalse((self.root / "docs/eval/a.tar.xz").exists())

    def test_changed_and_named_recordings_come_back_separately_from_the_reports(self):
        performance = "docs/performance/a.json.gz"
        replies = "docs/gene_screens/fires/replies.json.gz"
        other = "docs/gene_screens/studies/b.json.gz"
        self.assertTrue((self.root / "docs/performance/timings.json").exists())
        self.assertFalse(set(checkout_reports.left_out(self.root)) & {performance, replies, other})
        absent = checkout_reports.left_out(self.root, *checkout_reports.EVIDENCE)
        self.assertLessEqual({performance, replies, other}, set(absent))
        changed = self.root / "changed"
        changed.write_bytes((replies + "\0").encode())
        (self.root / "tools/test_reader.py").write_text(f'read("{performance}")\n', encoding="utf-8")
        wanted = checkout_reports.needed(absent, self.root, str(changed))
        self.assertEqual({name for name in wanted if name.endswith(".gz")}, {performance, replies})
        checkout_reports.bring(self.root, wanted)
        self.assertEqual((self.root / replies).read_bytes(), b"orders")
        self.assertEqual((self.root / performance).read_bytes(), b"turns")
        self.assertFalse((self.root / other).exists())
        checkout_reports.bring(self.root, checkout_reports.left_out(self.root, *checkout_reports.EVIDENCE))
        self.assertEqual((self.root / other).read_bytes(), b"more")
        self.assertEqual(checkout_reports.left_out(self.root, *checkout_reports.EVIDENCE), [])

    def test_what_the_checks_read_comes_back_and_the_rest_stays_out(self):
        changed = self.root / "changed"
        changed.write_text(f"README.md\0{batch(1)}\0", encoding="utf-8")
        wanted = checkout_reports.needed(checkout_reports.left_out(self.root), self.root, str(changed))
        checkout_reports.bring(self.root, wanted)
        # Changed, in the ledger, named by a script; then 25 of 10,000 games.
        self.assertEqual(self.here(), {1, 2, 4, *range(6, 31)})
        self.assertGreater(25 * 10_000, evidence_floor.WINDOW_GAMES)
        self.assertEqual(json.loads((self.root / batch(4)).read_text(encoding="utf-8"))["day"], 4)
        self.assertEqual(checkout_reports.left_out(self.root), [batch(3), batch(5)])
        # Asked again it has them, and does not go on to the next ones back.
        self.assertEqual(checkout_reports.needed([batch(3), batch(5)], self.root, ""), [])

    def test_a_deleted_report_is_not_one_the_checkout_left_out(self):
        checkout_reports.bring(self.root, checkout_reports.left_out(self.root))
        self.assertEqual(len(self.here()), 30)
        (self.root / batch(7)).unlink()
        self.assertEqual(checkout_reports.left_out(self.root), [])
        self.assertEqual(checkout_reports.needed([], self.root), [])

    def test_the_evidence_rule_never_passes_over_a_report_that_is_not_here(self):
        checkout_reports.bring(self.root, [batch(30), batch(28)])
        absent = checkout_reports.left_out(self.root)
        reports = evidence_floor.published_reports(
            self.root / checkout_reports.FOLDER, {}, absent=[self.root / path for path in absent],
            bring=lambda: checkout_reports.bring(self.root, absent))
        self.assertEqual([report["day"] for report, _ in zip(reports, range(4))], [30, 29, 28, 27])

    def test_a_folder_that_is_not_a_checkout_left_nothing_out(self):
        with tempfile.TemporaryDirectory() as bare:
            self.assertEqual(checkout_reports.left_out(Path(bare)), [])


class ThisCheckout(unittest.TestCase):
    def test_the_personal_information_check_has_every_file_it_answers_for(self):
        absent = checkout_reports.left_out(checkout_reports.ROOT, *checkout_reports.EVIDENCE)
        self.assertEqual(set(absent) & set(personal.answered_for()), set())


if __name__ == "__main__":
    unittest.main()
