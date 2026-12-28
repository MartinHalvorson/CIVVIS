"""Compare the league overlay, installed balance rules and the running simulator."""

from contextlib import closing
import json
from pathlib import Path
import sqlite3
import tempfile

from .rivals import play
import civ6_bbg_overlay as bbg
import rules_fingerprint as rules


def merge(base, changes):
    """Apply the same recursive object update as civvis_rules::mods::merge."""
    if not isinstance(base, dict) or not isinstance(changes, dict):
        raise ValueError("expected a JSON rules object")
    for key, value in changes.items():
        if value is None:
            base.pop(key, None)
        elif isinstance(value, dict) and isinstance(base.get(key), dict):
            merge(base[key], value)
        else:
            base[key] = value


def fingerprint(root: Path) -> str:
    """Compute the data fingerprint that the simulator must return for CPL practice."""
    try:
        tables = rules.data_files((root / rules.RULES).read_text(encoding="utf-8"))
        data = {name: rules.read((root / path).read_text(encoding="utf-8")) for name, path in tables}
        for mod in ("better-balanced-game", "cpl-practice"):
            folder = root / "mods" / mod
            if not (folder / "mod.json").is_file():
                raise ValueError(f"missing {mod} manifest")
            for file in folder.glob("*.json"):
                if file.stem != "mod":
                    merge(data[file.stem], rules.read(file.read_text(encoding="utf-8")))
        return rules.fnv1a64(rules.written(data).encode("utf-8"))
    except rules.Unreadable as error:
        raise ValueError(str(error)) from error


def check_files(folder: Path, files: dict):
    actual = {file.stem: file.read_text(encoding="utf-8") for file in folder.glob("*.json")
              if file.stem != "mod"}
    expected = {name: bbg.text(value) for name, value in files.items()}
    changed = sorted(name for name in expected.keys() | actual.keys()
                     if expected.get(name) != actual.get(name))
    if not expected or changed:
        raise ValueError("BBG overlay differs from game files " + ", ".join(changed))


def check_balance(assets: Path, mod: Path) -> dict:
    """Run the pinned BBG SQL against clean game data, outside both installations."""
    with tempfile.TemporaryDirectory() as directory:
        stock = Path(directory) / "stock.sqlite"
        with (closing(play.rules(assets, "RULESET_EXPANSION_2", None).db) as game,
              closing(sqlite3.connect(stock)) as backup):
            game.commit()
            game.backup(backup)
        files, report, problems = bbg.build(mod, stock, stock.with_name("modded.sqlite"))
        if problems:
            raise ValueError("BBG comparison failed: " + ", ".join(problems))
        check_files(bbg.OUT, files)
        return {"files": len(files), "import": report[0],
                "exceptions": [row for row in report if row.startswith(
                    ("not carried,", "new in ", "left out of a card,", "carried by its amount alone,",
                     "modifiers not carried:"))]}


def check_lobby(start: dict, grid: dict, expected: str):
    if not expected or start.get("rules_fingerprint") != expected:
        raise ValueError("simulator has different rules data, rebuild the CLI")
    victories = ("culture", "diplomatic", "domination", "religious", "science", "score")
    lobby = dict(width=grid["width"], height=grid["height"], shape="flat", world_age="new",
                 start_position="balanced", start_era=0, disasters=0, barbarians=False, leader_pool="civ6",
                 modes=[], victories=dict.fromkeys(victories, True), required_victory_types=1, mercy_rule=None,
                 excluded_natural_wonders=["bermuda_triangle", "matterhorn", "namib_sand_sea"])
    settings = dict(format="pl6_4v4_practice", ruleset="cpl_practice", difficulty="prince", speed="online",
                    turn_structure="simultaneous", max_turns=250, start_accepted=True,
                    cheat_levels={str(i): 0 for i in range(8)}, lobby=lobby)
    # Preserve JSON types, e.g. a zero cheat level cannot be a boolean.
    actual = {key: start.get(key) for key in settings}
    if (json.dumps(actual, sort_keys=True) != json.dumps(settings, sort_keys=True)
            or start["starts"].get("pl6_review") != []):
        raise ValueError("simulator lobby differs from the Premier practice profile")
