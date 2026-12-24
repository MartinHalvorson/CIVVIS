"""An AI mod with the bonuses it hands only computer players taken out.

Operator 2026-12-24, on the RHAI rows of the Elo tables: "yes non cheating RHAI
should be on the table." Both RHAI releases give their AI players things no
person gets, from Prince up (cheaper upkeep and upgrades, free Builders, extra
strategic resources: `docs/CHEAT_SCALE.md`), so RHAI at Prince stands among the
cheating rows. `rhai-fair` and `rhai-5-fair` are the same two releases playing
by a person's rules, each made here from the pinned files `rival_mods.fetch`
verified. The author's files are never in this repository: only the names of
the rows to switch off are (`rival_fair.json`).

What `build` changes in the copy:

- Its own mod ID and name, so a game's `seat` event says which one it played.
- One database file of ours, loaded after all of the mod's, which points every
  AI-only bonus at a requirement nobody meets, and drops the AI-only units the
  mod gives with a Spaceport. That is how the author's own rows steer the AI
  towards a policy without paying it, so what a row says to the AI about a
  choice is still there to read. AI-only penalties go the same way: the
  mod takes Gold from an AI it hands a Settler. What only narrows the AI's
  choices (units it may not build) stays, and so do the rules the mod changes
  for every player.
- In v5, the mod's own "Multiplayer Mode" setting fixed at "Safe: + AI
  planning", whose text says "Nothing acts directly on units or cities". The
  settings above it run scripts that move Gold, units and buildings for the AI
  (`RH_m023.lua` buys a Settler at 65% of its price). They also hold its scripted
  buying and settling, "The biggest gain of any step", so this copy loses more
  than its bonuses against v5 as published. The two
  nuclear bombers only its AI could build are closed to everyone.

`rival_fair.json` was read off the two mods' databases at every game speed
(`tools/rival_mod_audit.py`, which also checks a built copy).
"""

from __future__ import annotations

import json
import re
import shutil
from pathlib import Path

#: Our file in the copy, and the action that loads it.
SQL = "civvis_no_bonuses.sql"
#: After everything: v5's own last file is at 300000000.
LOAD_ORDER = 2_000_000_000
#: The `GlobalParameters` row a game's database shows the file ran by.
MARK = "CIVVIS_NO_AI_BONUSES"
#: The requirement set nobody meets: a person and not a person.
NEVER = "CIVVIS_NOBODY"

_SETTING = 'GameConfiguration.GetValue("RH_AI_CONFIG_MP_COMPAT")'
_SCRIPTS = "core/Strategies/m01"

#: By mod: the edits to its files, each `(file, old, new, how many times)`. An
#: edit that does not match exactly that often is a different release: refused.
EDITS: dict[str, tuple[tuple[str, str, str, int], ...]] = {
    "rhai": (),
    "rhai-5": (
        ("core/GameSetup/RH_Parameter_Setup.sql", "'RH_MP_COMPAT',\t 0, ", "'RH_MP_COMPAT',\t 2, ", 1),
        (f"{_SCRIPTS}/m01/RH_AT_Utilities.lua", "GameConfiguration.GetValue(RH_MP_CONFIG_ID)", "2", 1),
        *((path, _SETTING, "2", 1) for path in (
            "core/Other/RH_m008.lua", f"{_SCRIPTS}/m01/RH_B009.lua", f"{_SCRIPTS}/m01/RH_m011.lua",
            f"{_SCRIPTS}/m03/m13/RH_m028.lua", f"{_SCRIPTS}/m03/m22/RH_m035.lua",
            f"{_SCRIPTS}/m03/m24/RH_m037.lua", f"{_SCRIPTS}/m03/m28/RH_m039.lua",
            f"{_SCRIPTS}/m03/m30/RH_m041.lua", f"{_SCRIPTS}/m03/m41/RH_m051.lua")),
    ),
}
#: Units only the mod's AI could build: the row that bars people bars everyone.
CLOSED_UNITS: dict[str, tuple[str, ...]] = {
    "rhai": (),
    "rhai-5": ("RH_NUCLEAR_BOMBER_BUILD_DISABLED_HUMAN", "RH_NUCLEAR_JET_BOMBER_BUILD_DISABLED_HUMAN"),
}
#: The criterion v5 loads its acting scripts under. The value it is given here
#: is no setting's, so they are never loaded, whatever a game's setup says.
_ACTING = re.compile(r'(<Criteria id="RH_MPCOMPAT_MUTATORS_OK".*?</Criteria>)', re.S)


def bonuses(base: str) -> list[str]:
    """The `Modifiers` rows of `base` that only its AI players get."""
    return json.loads(Path(__file__).with_suffix(".json").read_text(encoding="utf-8"))[base]


def _quoted(names) -> str:
    return ",\n".join(f"    '{name}'" for name in names)


def sql(base: str) -> str:
    """Our database file for a copy of `base`."""
    closed = CLOSED_UNITS[base]
    return (
        "-- CIVVIS: what this mod hands only computer players, taken out.\n"
        "INSERT OR IGNORE INTO RequirementSets (RequirementSetId, RequirementSetType)\n"
        f"    VALUES ('{NEVER}', 'REQUIREMENTSET_TEST_ALL');\n"
        "INSERT OR IGNORE INTO RequirementSetRequirements (RequirementSetId, RequirementId)\n"
        f"    VALUES ('{NEVER}', 'REQUIRES_PLAYER_IS_HUMAN'), ('{NEVER}', 'REQUIRES_PLAYER_IS_AI');\n"
        f"UPDATE Modifiers SET SubjectRequirementSetId = '{NEVER}' WHERE ModifierId IN (\n"
        f"{_quoted(bonuses(base))});\n"
        "DELETE FROM MajorStartingUnits WHERE AiOnly = 1 AND District = 'DISTRICT_SPACEPORT';\n"
        + (f"UPDATE Modifiers SET SubjectRequirementSetId = NULL WHERE ModifierId IN (\n{_quoted(closed)});\n"
           if closed else "")
        + f"INSERT OR REPLACE INTO GlobalParameters (Name, Value) VALUES ('{MARK}', '1');\n")


def _once(text: str, old: str, new: str, what: str, times: int = 1) -> str:
    found = text.count(old)
    if found != times:
        raise ValueError(f"{what}: expected {times} of {old!r}, found {found}")
    return text.replace(old, new)


def build(mod, base, source: Path, target: Path) -> Path:
    """Write `mod`, `base` without its bonuses, into `target` from `source`."""
    shutil.copytree(source, target, dirs_exist_ok=True)
    for path, old, new, times in EDITS[base.name]:
        file = target / path
        file.write_bytes(_once(file.read_bytes().decode("utf-8"), old, new, path, times).encode("utf-8"))
    (target / SQL).write_bytes(sql(base.name).encode("utf-8"))
    modinfo = target / mod.modinfo
    text = modinfo.read_bytes().decode("utf-8")
    line = "\r\n" if "\r\n" in text else "\n"
    text = _once(text, base.mod_id, mod.mod_id, mod.modinfo)
    text, named = re.subn(r"<Name>[^<]*</Name>", lambda _: f"<Name>{mod.title}</Name>", text, count=1)
    if not named:
        raise ValueError(f"{mod.modinfo}: no <Name>")
    if base.name == "rhai-5":
        text, found = _ACTING.subn(
            lambda block: re.sub(r"<Value>\d+</Value>", "<Value>99</Value>", block.group(1)), text)
        if found != 1:
            raise ValueError(f"{mod.modinfo}: expected 1 criterion for the acting scripts, found {found}")
    action = line.join((
        '    <UpdateDatabase id="CIVVIS_NO_AI_BONUSES">',
        f"      <Properties><LoadOrder>{LOAD_ORDER}</LoadOrder></Properties>",
        f"      <File>{SQL}</File>",
        "    </UpdateDatabase>", ""))
    text = _once(text, "  </InGameActions>", action + "  </InGameActions>", mod.modinfo)
    text = _once(text, "  </Files>", f"    <File>{SQL}</File>{line}  </Files>", mod.modinfo)
    modinfo.write_bytes(text.encode("utf-8"))
    return target
