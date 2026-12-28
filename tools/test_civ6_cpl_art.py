"""Keep the two Owl definitions, leave gameplay untouched and reject release drift."""

from pathlib import Path
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET

sys.path.insert(0, str(Path(__file__).resolve().parent))
import civ6_cpl_match as match  # noqa: E402
from civ6_control import cpl_art as art  # noqa: E402


class Registry(unittest.TestCase):
    def setUp(self):
        temp = tempfile.TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.mods = Path(temp.name)
        base = self.mods / "BetterBalancedGameExpanded"
        self.root = base / art.REGISTRY
        self.info = base / "BBGExpanded.modinfo"
        self.file = base / art.MANIFEST
        folder = self.file.parent / "ArtDefs"
        folder.mkdir(parents=True)
        self.names = (*art.DEFINITIONS, "Districts.artdef")
        for name in self.names:
            (folder / name).write_text(name)
        items = "".join(f'<File text="{k}"/>' for k in self.names)
        rows = "".join(f'<Element><ArtDefPath text="{k}"/></Element>' for k in self.names)
        self.file.write_text(f"""<Data>
            <SystemDependencies><Element><ArtDefDependencyPaths>{items}</ArtDefDependencyPaths>
            </Element></SystemDependencies><ArtDefDependencies>{rows}</ArtDefDependencies>
            <LibraryDependencies><Element><PackageDependencies>package.blp</PackageDependencies>
            </Element></LibraryDependencies></Data>""")
        update = f"<UpdateArt><File>{art.MANIFEST}</File></UpdateArt>"
        self.info.write_text(f"""<Mod><FrontEndActions>{'<UpdateArt/>' * 15}{update}</FrontEndActions>
            <InGameActions>{update}{'<UpdateArt/>' * 19}<UpdateDatabase><File>rules.sql</File>
            </UpdateDatabase><AddGameplayScripts/></InGameActions><Files/></Mod>""")

    def test_owl_staging_registers_only_civilization_and_culture(self):
        before = self.file.read_bytes()
        self.assertEqual(match.headless_expansion(self.mods, owl=True),
                         dict(FrontEndActions=16, InGameActions=19))
        self.assertEqual(self.file.read_bytes(), before)
        tree = ET.parse(self.info)
        self.assertFalse(tree.findall("FrontEndActions/UpdateArt"))
        self.assertEqual(len(tree.findall("InGameActions/UpdateArt")), 1)
        self.assertEqual(tree.findtext("InGameActions/UpdateDatabase/File"), "rules.sql")
        self.assertIsNotNone(tree.find("InGameActions/AddGameplayScripts"))
        dep = tree.findtext("InGameActions/UpdateArt/File")
        self.assertEqual(dep, "CivvisRegistry/Registry.dep")
        self.assertCountEqual([x.text for x in tree.findall("Files/File")],
                              [dep] + [f"CivvisRegistry/ArtDefs/{k}" for k in art.DEFINITIONS])
        xml = ET.parse(self.info.parent / dep)
        self.assertEqual(len(xml.find("LibraryDependencies")), 0)
        self.assertEqual([e.get("text") for e in xml.findall(".//ArtDefDependencyPaths/File")],
                         list(art.DEFINITIONS))
        self.assertEqual([e.get("text") for e in xml.findall(".//ArtDefPath")], list(art.DEFINITIONS))
        self.assertEqual(sorted(p.read_text() for p in (self.root / "ArtDefs").iterdir()),
                         list(art.DEFINITIONS))

    def test_no_owl_needs_no_art_registration(self):
        self.file.unlink()
        self.assertEqual(match.headless_expansion(self.mods), dict(FrontEndActions=16, InGameActions=20))
        self.assertFalse(self.root.exists())

    def test_wrong_dependencies_fail_before_changing_the_manifest(self):
        before = self.info.read_bytes()
        self.file.write_text(self.file.read_text().replace("Cultures.artdef", "Units.artdef"))
        with self.assertRaisesRegex(ValueError, "definitions"):
            match.headless_expansion(self.mods, owl=True)
        self.assertEqual(self.info.read_bytes(), before)
        self.assertFalse(self.root.exists())
