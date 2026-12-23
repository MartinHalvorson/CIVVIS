import sys; from pathlib import Path
R=Path(sys.argv[1])
def sub(f,a,b):
    p=R/f; s=p.read_text(); assert s.count(a)==1,(f,s.count(a),a[:60]); p.write_text(s.replace(a,b))
F='tools/civ6_fidelity.py'; M='tools/civ6_modifiers.py'
sub(F,'''    is the only route to the shipped numbers on a machine without an install.
    """
    candidates = [explicit] if explicit else list(CACHE_DATABASE_PATHS)
    for candidate in candidates:
        if not candidate:
            continue
        path = Path(candidate).expanduser()
        if path.is_file():
            return path
    return None
''','''    is the only route to the shipped numbers on a machine without an install.

    The newest file wins, not the first path. The game moved its user directory
    and left the old one behind: until 2026-12-23 this Mac's audits read a
    database from March 2023 while the game wrote a new one every launch.
    """
    if explicit:
        path = Path(explicit).expanduser()
        return path if path.is_file() else None
    found = [path for path in map(lambda p: Path(p).expanduser(), CACHE_DATABASE_PATHS)
             if path.is_file()]
    return max(found, key=lambda path: path.stat().st_mtime, default=None)


def written(reference: Path) -> str:
    """When a compiled database was written, for the line that names it."""
    if not reference.is_file():
        return ""
    day = datetime.date.fromtimestamp(reference.stat().st_mtime)
    return f", written {day.isoformat()}"
''')
sub(F,'''        f"Reference: `{install}` (Gathering Storm load order, checked against "
''','''        f"Reference: `{install}`{written(install)} (Gathering Storm load order, checked against "
''')
s=(R/F).read_text(); i=s.index('\nimport argparse\n'); (R/F).write_text(s[:i]+'\nimport argparse\n'+s[i+len('\nimport argparse\n'):])
if '\nimport datetime\n' not in s: sub(F,'\nimport json\n','\nimport datetime\nimport json\n')
s=(R/M).read_text(); a=s.index('CACHE_PATHS = ('); b=s.index(')\n',s.index('AppData',a))+2; 
(R/M).write_text(s[:a]+s[b:].lstrip('\n'))
sub(M,'''        return path
    for candidate in CACHE_PATHS:
        path = Path(candidate).expanduser()
        if path.is_file():
            return path
    raise SystemExit''','''        return path
    if path := find_cache_database():
        return path
    raise SystemExit''')
sub(M,'    find_install,\n','    find_cache_database,\n    find_install,\n')
sub(M,'    truthy,\n)','    truthy,\n    written,\n)')
sub(M,'f"Reference: `{install}` (Gathering Storm load order).",','f"Reference: `{install}`{written(install)} (Gathering Storm load order).",')
sub(M,'''def catalog_json(catalog: dict) -> str:''','''# Bundles written by hand for the opponent mod our live games run
# (`docs/CHEAT_SCALE.md`). No shipped row grants them, so the import neither
# checks them nor drops them.
HAND_WRITTEN = "rhai5"


def hand_written(data: Path) -> dict:
    """The committed bundles the import does not own, exactly as committed."""
    committed = json.loads((data / "modifiers.json").read_text(encoding="utf-8"))
    return {name: spec for name, spec in committed.items() if name.startswith(HAND_WRITTEN)}


def catalog_json(catalog: dict, kept: dict | None = None) -> str:''')
sub(M,'''    return json.dumps(ordered, indent=2, sort_keys=True) + "\\n"
''','''    return json.dumps({**ordered, **(kept or {})}, indent=2) + "\\n"
''')
sub(M,'''        text = catalog_json(catalog)
''','''        text = catalog_json(catalog, hand_written(data))
''')
T='tools/test_civ6_fidelity.py'
sub(T,'''    def test_one_sentinel_is_not_enough_to_pass(self):''','''    def test_the_newest_database_wins_over_the_first_path(self):
        """The old user directory outlives the move to the new one."""
        import os
        import tempfile
        import unittest.mock as mock

        with tempfile.TemporaryDirectory() as directory:
            old, new = Path(directory) / "old.sqlite", Path(directory) / "new.sqlite"
            for path, stamp in ((old, 1_678_600_000), (new, 1_797_900_000)):
                path.touch()
                os.utime(path, (stamp, stamp))
            absent = str(Path(directory) / "absent.sqlite")
            for paths in ((str(old), str(new)), (str(new), str(old)), (absent, str(new))):
                with mock.patch.object(civ6_fidelity, "CACHE_DATABASE_PATHS", paths):
                    self.assertEqual(civ6_fidelity.find_cache_database(), new)
            with mock.patch.object(civ6_fidelity, "CACHE_DATABASE_PATHS", (absent,)):
                self.assertIsNone(civ6_fidelity.find_cache_database())
            self.assertEqual(civ6_fidelity.find_cache_database(str(old)), old)
            self.assertIn("2023-03-", civ6_fidelity.written(old))

    def test_one_sentinel_is_not_enough_to_pass(self):''')
T='tools/test_civ6_modifiers.py'
sub(T,'''    def test_a_declared_effect_on_a_modelled_owner_is_translated(self):''','''    def test_the_opponent_mods_bundles_survive_an_import(self):
        """`--emit-catalog` writes the whole file, so it has to carry them."""
        data = civ6_modifiers.REPO / "data"
        committed = (data / "modifiers.json").read_text(encoding="utf-8")
        kept = civ6_modifiers.hand_written(data)
        self.assertIn("unit_purchase_discount_pct", kept["rhai5"])
        imported = {name: spec for name, spec in json.loads(committed).items()
                    if name not in kept}
        self.assertEqual(civ6_modifiers.catalog_json(imported, kept), committed)

    def test_a_declared_effect_on_a_modelled_owner_is_translated(self):''')

sub(T,'\nimport sys\nimport tempfile\n','\nimport json\nimport sys\nimport tempfile\n')
