"""The Workshop replay imports the game's XML into a private SQLite database."""
from pathlib import Path
import sys
import tempfile
import unittest

sys.path.insert(0, str(Path(__file__).resolve().parent))
from civ6_control.rivals.play import Rules  # noqa: E402


class XMLImport(unittest.TestCase):
    def setUp(self):
        self.rules = Rules()
        self.db = self.rules.db
        self.addCleanup(self.db.close)
        self.db.executescript("""
            CREATE TABLE Cities (id INTEGER PRIMARY KEY);
            CREATE TABLE Buildings (id INTEGER PRIMARY KEY, city INTEGER REFERENCES Cities(id) ON DELETE CASCADE);
            PRAGMA foreign_keys=ON;
        """)

    def load(self, xml):
        with tempfile.TemporaryDirectory() as folder:
            path = Path(folder) / "cities.xml"
            path.write_text(f"<GameInfo>{xml}</GameInfo>", encoding="utf-8")
            self.rules.load(path)

    def test_only_deletes_cascade_and_each_run_sets_the_mode_once(self):
        # A child may arrive before its parent. A later delete still takes
        # the child with it, and a subsequent insert may again come first.
        sql = []
        self.db.set_trace_callback(sql.append)
        self.load("""
            <Buildings><Row id="1" city="1"/><Row id="2" city="2"/><Row id="3" city="3"/></Buildings>
            <Cities>
                <Row id="1"/><Row id="2"/><Row id="3"/>
                <Delete id="1"/><Delete id="2"/>
            </Cities>
            <Buildings><Row id="4" city="4"/><Row id="5" city="5"/></Buildings>
        """)
        self.db.set_trace_callback(None)
        self.assertEqual([row[0] for row in self.db.execute("SELECT id FROM Buildings ORDER BY id")], [3, 4, 5])
        self.assertEqual(self.db.execute("PRAGMA foreign_keys").fetchone()[0], 0)
        changes = [s for s in sql if s.startswith("PRAGMA foreign_keys=")]
        self.assertEqual(len(changes), 3, changes)

    def test_a_bad_row_does_not_stop_the_import_or_leave_checks_on(self):
        self.load("""
            <Cities><Row id="1"/><Row id="1"/><Row id="2"/></Cities>
            <Buildings><Row id="1" city="2"/></Buildings>
            <Cities><Delete id="2"/></Cities>
        """)
        self.assertEqual(self.db.execute("SELECT count(*) FROM Cities").fetchone()[0], 1)
        self.assertEqual(self.db.execute("SELECT count(*) FROM Buildings").fetchone()[0], 0)
        self.assertEqual(self.db.execute("PRAGMA foreign_keys").fetchone()[0], 0)


if __name__ == "__main__":
    unittest.main()
