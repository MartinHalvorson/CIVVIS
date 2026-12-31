"""GitHub's planner pages may be certified again only while nothing they are made from has changed."""
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch

sys.path.insert(0, str(Path(__file__).resolve().parent))
import workshop_planner as planner  # noqa: E402
import workshop_retest as again  # noqa: E402

SCRIPT, = again.SCRIPTS


def report(**row):
    rows = {"game": {"civvis": dict({"orders_sha256": "a", "memory_bytes": 1}, **row)}}
    return dict(source="then", sha256={"CivvisPlanner.lua": "1"}, roster={"jack": "Jack"}, shared_sha256="shared",
                search_helpers=["f"], replay=rows, live_replay=rows)


class Qualified(unittest.TestCase):
    def setUp(self):
        self.then = {"src/lib.rs": "1", "data/a.json": "2", SCRIPT: "3"}
        self.now = dict(self.then, **{SCRIPT: "changed"})
        self.found = ({"CivvisPlanner.lua": "page"}, report())
        self.folder = Path(tempfile.gettempdir()) / "the run's commit"
        self.imported = []
        for obj, name, value in [
            (again, "inputs", lambda checkout: ("now", self.now) if checkout == planner.ROOT else ("then", self.then)),
            (subprocess, "run", lambda args, **how: self.imported.append((args[1:], how["cwd"], how["check"]))),
            (planner, "read_cache", lambda archive, source: self.found if source == "then" else None),
            (planner.workshop_sources, "local", lambda: "shared"),
        ]:
            swap = patch.object(obj, name, value)
            swap.start()
            self.addCleanup(swap.stop)

    def test_a_changed_script_leaves_the_pages_usable_after_the_official_import(self):
        self.assertEqual(again.qualified(17, self.folder), self.found)
        self.assertEqual(self.imported, [(["tools/workshop_planner.py", "--from-run", "17"], self.folder, True)])

    def test_any_other_change_is_refused_by_name(self):
        for name, change in (("src/lib.rs", {"src/lib.rs": "other"}), ("src/new.rs", {"src/new.rs": "1"}),
                             ("tools/workshop_planner.py", {"tools/workshop_planner.py": "1"})):
            with self.subTest(name), patch.dict(self.now, change), self.assertRaisesRegex(ValueError, name):
                again.qualified(17, self.folder)
        with patch.dict(self.now):
            del self.now["data/a.json"]
            with self.assertRaisesRegex(ValueError, "data/a.json"):
                again.qualified(17, self.folder)

    def test_a_failed_import_a_missing_certificate_and_other_shared_sources_are_refused(self):
        with patch.object(subprocess, "run", side_effect=subprocess.CalledProcessError(1, "import")), \
                self.assertRaises(subprocess.CalledProcessError):
            again.qualified(17, self.folder)
        with patch.object(planner, "read_cache", lambda *_: None), self.assertRaisesRegex(ValueError, "no certificate"):
            again.qualified(17, self.folder)
        with patch.object(planner.workshop_sources, "local", lambda: "other"), self.assertRaisesRegex(ValueError, "shared"):
            again.qualified(17, self.folder)
        with self.assertRaisesRegex(ValueError, "--from-run"):
            again.qualified(17, planner.ROOT)


class Retest(unittest.TestCase):
    def setUp(self):
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.folder = Path(folder.name)
        self.pages = {"CivvisPlanner.lua": "from GitHub"}
        self.roster, self.tested, self.translate = {"jack": "Jack"}, report(memory_bytes=2), planner._translate
        for name, value in (("CACHE", self.folder / "cache.zip"), ("certified", self.certified)):
            swap = patch.object(planner, name, value)
            swap.start()
            self.addCleanup(swap.stop)

    def certified(self, *, jobs, refresh):
        self.assertTrue(refresh, "an older certificate must not stand in for the test")
        pages, self.receipt = planner._translate(Path("local.wasm"), self.folder, self.roster)
        planner.CACHE.write_bytes(b"certificate")
        return pages, self.tested

    def test_the_tests_read_githubs_pages_and_memory_may_differ(self):
        self.assertIs(again.retest(self.pages, report()), self.tested)
        self.assertEqual((self.folder / "CivvisPlanner.lua").read_text(), "from GitHub")
        self.assertEqual(self.receipt, {k: report()[k] for k in ("sha256", "roster", "shared_sha256", "search_helpers")}
                         | {"replay": {}})
        self.assertTrue(planner.CACHE.exists())
        self.assertIs(planner._translate, self.translate)

    def test_other_orders_leave_no_certificate(self):
        self.tested = report(orders_sha256="b")
        with self.assertRaisesRegex(ValueError, "other orders"):
            again.retest(self.pages, report())
        self.assertFalse(planner.CACHE.exists())

    def test_another_roster_stops_before_the_replay(self):
        self.roster = {"jack": "Jack", "new": "New"}
        with self.assertRaisesRegex(ValueError, "other strategies"):
            again.retest(self.pages, report())
        self.assertFalse(planner.CACHE.exists())
        self.assertIs(planner._translate, self.translate)


class Inputs(unittest.TestCase):
    def test_a_checkout_names_every_input_of_its_own_certificate(self):
        source, files = again.inputs(planner.ROOT)
        self.assertEqual(source, planner.source_id())
        self.assertLessEqual(again.SCRIPTS, files.keys())
        self.assertLessEqual({"Cargo.lock", "src/lib.rs", "tools/workshop_planner.py"}, files.keys())

    def test_the_translator_reads_none_of_the_scripts(self):
        for source in planner.planner.HERE.glob("*.py"):
            for script in again.SCRIPTS:
                self.assertNotIn(Path(script).name, source.read_text(encoding="utf-8"), source.name)


if __name__ == "__main__":
    unittest.main()
