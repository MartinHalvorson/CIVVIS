"""The CIVVIS Engine item (tools/engine_item.py). Its library runs only on Windows, where
the hotseat-bundle workflow rehearses it; here is what has to agree without one."""
import re
import shutil
import sqlite3
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_solo  # noqa: E402
import engine_item  # noqa: E402

PARTS = engine_item.PARTS
#: Base/Assets/Configuration/Data/Schema/AdditionalTables.sql:47, and what the game and its
#: two expansions put there.
GAME_CORES = """
CREATE TABLE GameCores(GameCore TEXT NOT NULL, PackageId TEXT, DllPrefix TEXT NOT NULL, PRIMARY KEY(GameCore));
INSERT INTO GameCores VALUES ('Base', '', 'GameCore_Base'),
    ('Expansion1', '1B28771A-C749-434B-9053-D1380C553DE9', 'GameCore_XP1'),
    ('Expansion2', '4873eb62-8ccc-4574-b784-dda455e74e68', 'GameCore_XP2');
"""


class Item(unittest.TestCase):
    def setUp(self) -> None:
        self.mod = (PARTS / "CivvisEngine.modinfo").read_text(encoding="utf-8")
        self.sql = (PARTS / "CivvisEngine.sql").read_text(encoding="utf-8")

    def test_the_game_finds_the_library_by_the_row(self) -> None:
        table = sqlite3.connect(":memory:")
        table.executescript(GAME_CORES + self.sql)
        rows = {core: (package, prefix) for core, package, prefix in table.execute("SELECT * FROM GameCores")}
        package, prefix = rows["Expansion2"]
        self.assertEqual(package, re.search(r'<Mod id="([^"]+)" version', self.mod)[1])
        self.assertEqual(f"Binaries/Win64/{prefix}_FinalRelease.dll", engine_item.LIBRARY.as_posix())
        self.assertEqual((rows["Base"][1], rows["Expansion1"][1]), ("GameCore_Base", "GameCore_XP1"))

    def test_another_mods_library_is_left_alone(self) -> None:
        table = sqlite3.connect(":memory:")
        table.executescript(GAME_CORES)
        table.execute("UPDATE GameCores SET PackageId = 'theirs', DllPrefix = 'Theirs' WHERE GameCore = 'Expansion2'")
        table.executescript(self.sql)
        self.assertEqual(table.execute("SELECT DllPrefix FROM GameCores WHERE GameCore = 'Expansion2'").fetchone(),
                         ("Theirs",))

    def test_it_asks_for_ai_fix_and_lists_what_the_game_reads(self) -> None:
        rivals = (PARTS.parent / "civ6_control/rivals/CivvisRivals.modinfo").read_text(encoding="utf-8")
        self.assertIn(re.search(r'<Mod id="([^"]+)"', rivals)[1], self.mod)
        self.assertEqual(engine_item.listed(PARTS), [engine_item.LIBRARY.as_posix(), "CivvisEngine.sql"])

    def test_the_game_finds_no_second_mod_in_the_program(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            item = Path(folder)
            inside = item / "App/civvis-hotseat/_internal/civ6_control/mod"
            inside.mkdir(parents=True)
            for path in (item / "CivvisEngine.modinfo", inside / "CivvisControl.modinfo", inside / "Two.ModInfo",
                         inside / "CivvisSolo.lua"):
                path.touch()
            engine_item.only_one_mod(item)
            self.assertEqual(sorted(path.name for path in item.rglob("*") if path.is_file()),
                             ["CivvisEngine.modinfo", "CivvisSolo.lua"])

    def test_the_library_starts_the_program_as_it_understands_it(self) -> None:
        source = (PARTS / "gamecore.rs").read_text(encoding="utf-8")
        parts = re.search(r"const PROGRAM: \[&str; 3\] = \[(.+)\];", source)[1]
        self.assertEqual("/".join(re.findall(r'"([^"]+)"', parts)), engine_item.PROGRAM.as_posix())
        command, *arguments = re.search(r'const ARGUMENTS: &str = "([^"]+)"', source)[1].split()
        self.assertEqual(command, "single-player")
        self.assertTrue(civ6_solo.parser().parse_args(["--person", "--with-game", *arguments]).from_game)

    @unittest.skipUnless(shutil.which("rustc"), "no rustc here")
    def test_the_librarys_own_tests(self) -> None:
        with tempfile.TemporaryDirectory() as folder:
            program = Path(folder) / "tests"
            subprocess.run(["rustc", "--edition", "2021", "--test", str(PARTS / "gamecore.rs"), "-o", str(program)],
                           check=True)
            done = subprocess.run([str(program)], capture_output=True, text=True)
            self.assertEqual(done.returncode, 0, done.stdout + done.stderr)


if __name__ == "__main__":
    unittest.main()
