"""Private Mac host. Keep Teotihuacan registered without loading art packages."""

from pathlib import Path
import shutil
import xml.etree.ElementTree as ET

OWL = "LEADER_LIME_TEO_OWL"
MANIFEST = "Meso/TheoticuanasTeotihuacan/Port Lime - Teotihuacan.dep"
REGISTRY = "CivvisRegistry"
DEFINITIONS = ("Civilization.artdef", "Cultures.artdef")


def register(staged: Path, tree: ET.ElementTree, actions: list[ET.Element]) -> None:
    """Work only in the lab's fresh, digest-checked Expanded staging copy."""
    matches = [action for action in actions if action.findtext("File") == MANIFEST]
    game, files = tree.find("InGameActions"), tree.find("Files")
    if len(matches) != 1 or game is None or files is None:
        raise ValueError("unexpected Teotihuacan registration in BBG Expanded")

    def source(path):
        if not path.resolve(strict=True).is_relative_to(staged.resolve(strict=True)):
            raise ValueError("Expanded definition outside the staging copy")
        return path

    manifest = source(staged / MANIFEST)
    dep = ET.parse(manifest)
    paths = dep.find("ArtDefDependencies")
    libraries = dep.find("LibraryDependencies")
    systems = dep.findall("SystemDependencies/Element/ArtDefDependencyPaths")
    if paths is None or libraries is None or not systems:
        raise ValueError("incomplete Teotihuacan dependencies")
    for inputs in systems:
        for item in list(inputs):
            if item.get("text") not in DEFINITIONS:
                inputs.remove(item)
    kept = []
    for item in list(paths):
        reference = item.find("ArtDefPath")
        if reference is not None and reference.get("text") in DEFINITIONS:
            kept.append(reference.get("text"))
        else:
            paths.remove(item)
    if sorted(kept) != list(DEFINITIONS):
        raise ValueError("unexpected Teotihuacan art definitions")
    # An empty package list under the original path still makes the Mac
    # renderer search Platforms/Windows/BLPs/SHARED_DATA. Isolate the registry.
    libraries.clear()
    folder = staged / REGISTRY
    folder.mkdir()
    (folder / "ArtDefs").mkdir()
    for name in DEFINITIONS:
        shutil.copyfile(source(manifest.parent / "ArtDefs" / name), folder / "ArtDefs" / name)
        ET.SubElement(files, "File").text = f"{REGISTRY}/ArtDefs/{name}"
    dep.write(folder / "Registry.dep", encoding="utf-8", xml_declaration=True)
    target = f"{REGISTRY}/Registry.dep"
    ET.SubElement(files, "File").text = target
    action = matches[0]
    action.find("File").text = target
    game.append(action)
