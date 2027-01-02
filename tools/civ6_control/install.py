#!/usr/bin/env python3
"""Install the CIVVIS control mod with one run's settings baked into it.

The mod has no way to read a file at runtime -- Civilization VI's UI Lua has no
``io`` and no include path a mod file can be reached on -- so the run's
settings are prepended to each script at install time. That is enough: a run is
configured once, before the game starts, and the settings never change while it
plays.

Where the mod goes is established by measurement, and there are two places:

- An unattended run's mod goes in the *install's* ``DLC`` tree. The install is
  only added to, and ``uninstall`` reverts it completely.
- That tree is inside a signed application bundle, so installing INVALIDATES
  the bundle's code signature and uninstalling restores it (issue #1342).
  ``signature_report()`` is how the harness says so out loud, with the offending
  files attributed to this mod rather than left as an anonymous "sealed resource
  is missing or invalid". It is a fact to report, not a failure to refuse on: a
  host with a healthy trust record plays perfectly well with the seal broken.
- The modding database indexes that tree by path and mtime, so a newly
  written mod folder is not noticed until ``Mods.sqlite`` is dropped. Without
  that the scan reports the previous contents and the new script never runs.
- The mod of a game a PERSON plays (``RequireHarness``, the hot seat window), and
  of a league table (``League``, `in_the_user_folder`), goes
  in the one user ``Mods`` folder this build does scan on macOS
  (``civ6_env.scanned_user_mods_dir``, measured 2026-12-04; the two folders an
  earlier note here called unscanned are different folders, and still are). It is
  outside the application bundle: no App Management permission to ask a player
  for, no signature broken, and the scan reloads a rewritten mod there by itself,
  so the player's ``Mods.sqlite`` (which of their own mods are on) is left alone.
"""

from __future__ import annotations

import functools
import hashlib
import io
import json
import os
import re
import shutil
import stat
import subprocess
import sys
import tempfile
import xml.etree.ElementTree as ET
from xml.sax.saxutils import escape as xml_escape
from pathlib import Path

sys.path.insert(0, str(Path(__file__).resolve().parent.parent))
import civ6_env as env  # noqa: E402
from civ6_control import cpl, lua_names, player_mods, rival_mods  # noqa: E402

MOD_SOURCE = Path(__file__).resolve().parent / "mod"
MOD_NAME = "CivvisControl"
SCRIPTS = (
    "CivvisControlSetup.lua",
    "CivvisControlAgent.lua",
    "CivvisControlAutoClose.lua",
    "CivvisControlHeartbeat.lua",
)


# The Configuration database's ruleset-specific leader domain is the one
# actual FrontEnd channel this macOS build loads. Keeping the mapping here
# makes a direct Create Game launch select the requested human leader without
# the unreliable in-game rehost workaround. Unknown rulesets retain Civ's
# ordinary roster rather than inventing an invalid database domain.
LEADER_DOMAINS = {
    "RULESET_STANDARD": "Players:StandardPlayers",
    "RULESET_EXPANSION_1": "Players:Expansion1_Players",
    "RULESET_EXPANSION_2": "Players:Expansion2_Players",
}

PRELUDE_HEADER = """-- Prepended by tools/civ6_control/install.py. Do not edit the installed copy.
--
-- These are the run's settings. They are prepended rather than `include`d
-- because a file listed under <Files> in the .modinfo is not on the include
-- path unless an ImportFiles action puts it there -- so the include fails
-- silently and every setting falls back to its default, which for a difficulty
-- ladder means a run that reports Settler and plays Prince.

"""


def lua_value(value) -> str:
    if value is None:
        return "nil"
    if isinstance(value, bool):
        return "true" if value else "false"
    if isinstance(value, (int, float)):
        return repr(value)
    if isinstance(value, str):
        return '"' + value.replace("\\", "\\\\").replace('"', '\\"') + '"'
    if isinstance(value, dict):
        inner = ", ".join(f"[{lua_value(k)}] = {lua_value(v)}" for k, v in value.items())
        return "{ " + inner + " }"
    if isinstance(value, (list, tuple)):
        return "{ " + ", ".join(lua_value(v) for v in value) + " }"
    raise TypeError(f"cannot express {type(value).__name__} in Lua")


# ⚠⚠ CIV VI DROPS A LUA SCRIPT THAT IS TOO LARGE, SILENTLY. 2026-10-04, pin
# 2ddcd5889: the installed agent (source + settings prelude) reached 1,050,464
# bytes, and G86 reached turn 1 with every other context loaded and not one
# agent line: the decider never got a board. The same agent at 1,046,538
# bytes (G85) loaded. 1,049,809 was never played. The exact cutoff between
# the passing and failing sizes is unknown. The installer refuses
# anything above the largest size known to load, and the installed copy
# drops blank lines, comment-only lines and indentation. In December the
# agent had only 390 bytes left before the test limit. Indentation alone
# took up about 70 KiB. On 2026-12-27 it had 150 bytes left again, so the
# agent also loses trailing comments, the spaces around operators and most
# of its line ends (`agent_body`): 42 KB. Heroes and later start eras took
# 16 KB of that the same day, so its local variables have short names too: 35 KB.
# On 2026-12-30 about 1 KB was left, and semicolons went that Lua does not need: 8 KB.
# That was used up the same day, so globals that only the agent names have short names
# as well (`agent_globals`): 13 KB. On 2027-01-01 there were 98 bytes left, and the
# functions in its own tables followed (`agent_functions`): 15 KB.
LUA_SIZE_KNOWN_GOOD = 1_046_538
_LONG_BRACKET = re.compile(r"\[=*\[")
# Consume complete short strings, then trailing comments, before considering
# spaces around operators. Keep '..', '-' and '[' out of this pass so it
# cannot join numerals, turn subtraction into a comment or open a long string.
_LUA_SPACING = re.compile(r'''("(?:[^"\\\r\n]|\\.)*"|'(?:[^'\\\r\n]|\\.)*')|[ \t]*--[^\r\n]*'''
                          r'''|[ \t]*([=~<>]=|[=,;<>{}()+*/])[ \t]*''')
_LUA_TIGHT = frozenset("=,;<>{}()+*/")
# Words that only a statement can begin with, or that close a block. Before one
# of them a ';' ends a statement, never an item of a table, and Lua needs none.
_LUA_STATEMENT = r"(?:end|local|if|for|while|return|else|elseif|until|break|repeat|do)\b"
# It saves a byte where no space has to take its place: after ')' or ']', and at
# the end of a line. The planner's scripts, which Civ VI runs, hold both forms.
_LUA_SEMICOLON = re.compile(r'''("(?:[^"\\\r\n]|\\.)*"|'(?:[^'\\\r\n]|\\.)*')|(?<=[)\]]);(?=\n?''' + _LUA_STATEMENT + ")")
_LUA_LAST_SEMICOLON = re.compile(r";(?=\n" + _LUA_STATEMENT + ")")
# A line end costs two bytes on Windows. Short lines share one up to this
# length, so a line in an error message still names a place.
_LUA_LINE = 120


def _join_lua_lines(code: str) -> str:
    """Put short lines of comment-free Lua on one line.

    To Lua a line end is a space, with one exception: a call's '(' may not start
    a line. Lua refuses such a script, and so does the test that compiles the
    agent with its lines kept and joined.
    """
    lines, end = [], "\n" if code.endswith("\n") else ""
    for line in filter(None, (part.rstrip(" \t") for part in code.split("\n"))):
        if lines:
            gap = "" if lines[-1][-1] in _LUA_TIGHT or line[0] in _LUA_TIGHT else " "
            if len(lines[-1]) + len(gap) + len(line) <= _LUA_LINE:
                lines[-1] += gap + line
                continue
        lines.append(line)
    return "\n".join(lines) + end


def installed_lua(source: str, *, compact: bool = False) -> str:
    """Omit blank lines, full-line comments and indentation from the installed copy.

    A long bracket, an escaped newline or a whitespace escape can put the
    start of a line inside a string. Leave such files whole. Read CR and LF
    as written, since splitlines() also splits at characters that can be
    ordinary text inside Lua strings. Only the shared agent body asks for
    `compact`: no trailing comments, no spaces around operators, no needless
    semicolons, short lines joined. Lua compiles the same instructions from it.
    """
    if _LONG_BRACKET.search(source) or "\\z" in source or "\\\n" in source or "\\\r" in source:
        return source
    code = "".join(line.lstrip(" \t") for line in io.StringIO(source, newline="")
                   if line.strip() and not line.lstrip().startswith("--"))
    if not compact:
        return code
    code = _LUA_SPACING.sub(lambda m: m[1] or m[2] or "", code)
    if "\r" in code:
        return code
    code = _LUA_SEMICOLON.sub(lambda m: m[1] or "", code)
    return _LUA_LAST_SEMICOLON.sub("", _join_lua_lines(code))


# Three letters instead of six saved 71,545 bytes on the agent at b99dd89655.
# tools/civ6_control/lua_names.py looks up a short name from an error message.
AGENT_NAME_LETTERS = 3
# Keep the dispatcher's signature and the locals used by the private trial
# recorder (tools/workshop_dispatch.py). Its trace is inserted after packing.
# solo.py asks for `CivvisSettleTurn` by name, and tests that run the finished package
# for the others (`check_handoffs` in workshop_upload.py, test_civ6_solo_embedded.py).
# The last three are functions of the agent's own tables that such tests call or look for.
AGENT_NAMES_KEPT = frozenset({"applyOrders", "player", "pid", "turn", "rows", "awaiting", "cfg",
                              "CivvisSettleTurn", "CivvisApplyOrder", "CivvisOrdersReady",
                              "CivvisFetchOrders", "CivvisCongressRacer", "CivvisTiles", "CivvisPolicy",
                              "settleDeck", "leadSociety", "noteStrike"})


_LUA_WORD = re.compile(r"[A-Za-z_]\w*")


def _named_around(source: str) -> set[str]:
    """Every word in the agent's strings and in the other scripts and tables of the mod.

    Only the mod's folder is searched: the desktop app carries all of it, so its agent
    gets the same names. What a tool writes into Lua itself is in `AGENT_NAMES_KEPT`,
    which test_civ6_lua_names.py checks.
    """
    around = lua_names.strings(source)
    around += [path.read_text(encoding="utf-8", errors="replace") for path in sorted(MOD_SOURCE.iterdir())
               if path.suffix in {".lua", ".sql", ".xml"} and not path.name.endswith("_test.lua")
               and path.name != "CivvisControlAgent.lua"]
    return set().union(*map(_LUA_WORD.findall, around))


def agent_globals(source: str) -> frozenset[str]:
    """Globals that the agent sets and nothing else names, not even one of its strings."""
    own = set(re.findall(r"^(?:function )?(Civvis\w+)(?: *=[^=]| *\()", source, re.MULTILINE))
    return frozenset(own - _named_around(source))


def agent_functions(source: str) -> frozenset[str]:
    """Functions in the agent's own tables that nothing else names: `CivvisQueue.pendingCount`.

    No grammar tells a field of the agent's from one of Civ VI's. So each place that names
    it must take it from a table called `Civvis...`, or from a local variable that stands
    for one (`local q = CivvisQueue`). One other place, or a table's key, and it stays.
    """
    own = set(re.findall(r"\bCivvis\w+\.(\w+) *= *function\b", source))
    own.update(re.findall(r"\bfunction Civvis\w+[.:](\w+)", source))
    tables = set(re.findall(r"\blocal (\w+) *= *Civvis\w+ *;", source))
    other = {name for name, table in lua_names.fields(source)
             if not table.startswith("Civvis") and table not in tables}
    return frozenset(own - other - _named_around(source))


@functools.lru_cache(maxsize=1)
def _short_agent(source: str) -> tuple[str, dict[str, str]]:
    code, names = lua_names.short_names(source, AGENT_NAME_LETTERS, AGENT_NAMES_KEPT,
                                        agent_globals(source), agent_functions(source))
    return installed_lua(code, compact=True), names


def _agent_source() -> str:
    return (MOD_SOURCE / "CivvisControlAgent.lua").read_text(encoding="utf-8")


def agent_body() -> str:
    """Use the same rendered controller for the app, live seats and Workshop."""
    return _short_agent(_agent_source())[0]


def agent_names() -> dict[str, str]:
    """What the installed agent's short names stand for: to read its error messages."""
    return dict(_short_agent(_agent_source())[1])


def prelude(config: dict) -> str:
    lines = [PRELUDE_HEADER, "CivvisControlConfig = {\n"]
    for key in sorted(config):
        lines.append(f"\t{key} = {lua_value(config[key])},\n")
    lines.append("}\n\n")
    return "".join(lines)


def _frontend_defaults_xml(source: str, config: dict) -> str:
    """Render direct Create Game defaults into the FrontEnd database update."""
    defaults = {
        "CIVVIS_DEFAULT_DIFFICULTY": config.get("Difficulty") or "DIFFICULTY_PRINCE",
        "CIVVIS_DEFAULT_SPEED": config.get("GameSpeed") or "GAMESPEED_STANDARD",
        "CIVVIS_DEFAULT_MAP": config.get("MapScript") or "Continents.lua",
        "CIVVIS_DEFAULT_MAP_SIZE": config.get("MapSize") or "MAPSIZE_SMALL",
        "CIVVIS_DEFAULT_RULESET": config.get("RuleSet") or "RULESET_EXPANSION_2",
        # Multiplayer (hotseat) difficulty is per player, not the game row
        # above (SetupParameters.xml: GameDifficulty has SupportsHotSeat=0).
        # Prince, the shipped default, unless a hotseat run names one.
        "CIVVIS_DEFAULT_PLAYER_DIFFICULTY": config.get("PlayerDifficulty") or "DIFFICULTY_PRINCE",
    }
    try:
        max_turns = int(config.get("MaxTurns") or 500)
    except (TypeError, ValueError) as error:
        raise ValueError("MaxTurns must be an integer") from error
    if max_turns < 1:
        raise ValueError("MaxTurns must be positive")
    defaults["CIVVIS_DEFAULT_MAX_TURNS"] = str(max_turns)

    rendered = source
    # MAP_SIZE contains the MAP token, so render longest placeholders first.
    # A normal dict order would turn ``CIVVIS_DEFAULT_MAP_SIZE`` into
    # ``Continents.lua_SIZE`` before its own replacement had a chance to run.
    for token in sorted(defaults, key=len, reverse=True):
        value = defaults[token]
        if not isinstance(value, str) or not value:
            raise ValueError(f"{token} must render to a non-empty string")
        rendered = rendered.replace(token, xml_escape(value))

    # Create Game otherwise picks Gathering Storm before it evaluates the
    # ruleset-specific defaults. Keep normal games and hotseat staging intact.
    ruleset = defaults["CIVVIS_DEFAULT_RULESET"]
    if not config.get("Hotseat") and ruleset in ("RULESET_STANDARD", "RULESET_EXPANSION_1"):
        rendered = rendered.replace(
            "<Parameters>",
            '<Parameters>\n\t\t<Update>\n\t\t\t<Where ParameterId="Ruleset"/>\n'
            f'\t\t\t<Set DefaultValue="{ruleset}"/>\n\t\t</Update>', 1)

    leader = config.get("Leader")
    if leader:
        domain = LEADER_DOMAINS.get(ruleset)
        if domain is None:
            raise ValueError(
                f"cannot constrain a requested leader for unsupported ruleset {ruleset!r}"
            )
        rendered = rendered.replace("CIVVIS_DEFAULT_LEADER_DOMAIN", xml_escape(domain))
        rendered = rendered.replace("CIVVIS_DEFAULT_LEADER", xml_escape(str(leader)))
    else:
        rendered = re.sub(
            r"\n\t<!-- install\.py retains this one-row whitelist.*?</RulesetSupportedValues>",
            "",
            rendered,
            flags=re.S,
        )

    # `CIVVIS_VICTORIES_OFF` (operator 2026-11-19): a victory type named in
    # `VictoriesOff` is not enabled by default, so the shipped `VictoryUpdates`
    # query (SetupParameters.xml) leaves it off when the ruleset is chosen.
    off = [str(victory) for victory in (config.get("VictoriesOff") or [])]
    if any(not re.fullmatch(r"VICTORY_[A-Z_]+", victory) for victory in off):
        raise ValueError(f"VictoriesOff names must be victory types: {off!r}")
    if off:
        rows = "".join(
            f'\t\t<Update>\n\t\t\t<Where VictoryType="{victory}"/>\n'
            f'\t\t\t<Set EnabledByDefault="0"/>\n\t\t</Update>\n'
            for victory in off)
        # ⚠ The shipped `Victories` parameter query hard-codes `1 AS DefaultValue`
        # (SetupParameters.xml), so `EnabledByDefault` alone only stops the
        # ruleset-change update re-ticking the box: live civvis-20261119T011552Z
        # still read `diplomatic: true`. The query is replaced by the shipped one
        # with its default read from the row (`EnabledByDefault` is NOT NULL
        # DEFAULT 1, so every other victory keeps its tick).
        query = VICTORIES_QUERY_SQL.replace("1 AS DefaultValue", "V.EnabledByDefault AS DefaultValue")
        rendered = rendered.replace(
            "</GameInfo>",
            f"\t<Victories>\n{rows}\t</Victories>\n"
            f"\t<Queries>\n\t\t<Update>\n\t\t\t<Where QueryId=\"Victories\"/>\n"
            f"\t\t\t<Set SQL=\"{xml_escape(query)}\"/>\n\t\t</Update>\n\t</Queries>\n</GameInfo>", 1)

    # `--players` (operator 2026-12-03: "start playing 3 civ battles on duel
    # maps"): Create Game spawns the chosen size's `DefaultPlayers`
    # (GameSetupLogic.lua `MapSize_ValueChanged` ->
    # `SetParticipatingPlayerCount`), so the requested majors are that row's
    # default. The shipped MinPlayers..MaxPlayers bound it (Duel 2..4).
    majors = config.get("MajorPlayers")
    if majors is not None:
        size = defaults["CIVVIS_DEFAULT_MAP_SIZE"]
        if (not isinstance(majors, int) or isinstance(majors, bool)
                or not 2 <= majors <= MAP_SIZE_MAX_PLAYERS.get(size, 0)):
            raise ValueError(f"MajorPlayers {majors!r} is outside 2..MaxPlayers for {size}")
        rendered = rendered.replace(
            "</GameInfo>",
            f"\t<MapSizes>\n\t\t<Update>\n\t\t\t<Where MapSizeType=\"{xml_escape(size)}\"/>\n"
            f"\t\t\t<Set DefaultPlayers=\"{majors}\"/>\n\t\t</Update>\n\t</MapSizes>\n</GameInfo>", 1)

    # `--league`: the lobby switches of a CPL table (no Barbarians, what may be
    # traded, which alliances exist, resources and starts), from MPH's preset.
    if config.get("League"):
        rendered = rendered.replace("\t</ConfigurationUpdates>",
                                    cpl.lobby_rows(config["League"], ruleset) + "\t</ConfigurationUpdates>", 1)

    unresolved = re.findall(r"CIVVIS_DEFAULT_[A-Z_]+", rendered)
    if unresolved:
        raise ValueError(f"unresolved FrontEnd defaults: {sorted(set(unresolved))}")
    return rendered


#: `MapSizes.xml` `MaxPlayers` per size: the most majors `MajorPlayers` may ask for.
MAP_SIZE_MAX_PLAYERS = {
    "MAPSIZE_DUEL": 4, "MAPSIZE_TINY": 6, "MAPSIZE_SMALL": 10,
    "MAPSIZE_STANDARD": 14, "MAPSIZE_LARGE": 16, "MAPSIZE_HUGE": 20,
}


#: The shipped `Victories` setup query (Base/Assets/Configuration/Data/
#: SetupParameters.xml), verbatim. `CIVVIS_VICTORIES_OFF` replaces it with this
#: text, its constant default swapped for the row's `EnabledByDefault`.
VICTORIES_QUERY_SQL = (
    "SELECT VictoryType AS ParameterId, V.Name AS Name, V.Description AS Description, "
    "Visible, ReadOnly, 1 AS SupportsSinglePlayer, 1 AS SupportsLANMultiplayer, "
    "1 AS SupportsInternetMultiplayer, 1 AS SupportsHotSeat, 1 AS SupportsPlayByCloud, "
    "0 AS ChangeableAfterGameStart, 'bool' AS Domain, 0 AS Hash, 1 AS DefaultValue, "
    "'Game' AS ConfigurationGroup, VictoryType AS ConfigurationId, 'Victories' AS GroupId, "
    "20 AS SortIndex FROM Victories V, Rulesets WHERE RulesetType =?1 and "
    "V.Domain = Rulesets.VictoryDomain")


def person_facing(config: dict) -> bool:
    """A game a person plays: `civ6_hotseat.py --manual-lobby`, the window's Play."""
    return bool(config.get("RequireHarness"))


def in_the_user_folder(config: dict) -> bool:
    """Whether an install of `config` goes in the scanned user `Mods` folder of a
    Mac that has one: a person's game, and a league table (`--league`). That
    table brings three other mods, and macOS can ask for a password for each
    folder changed inside the game's application (live 2026-12-29)."""
    return person_facing(config) or bool(config.get("League"))


def user_install_dir() -> Path | None:
    """The mod's folder in the scanned user `Mods` folder, where there is one."""
    mods = env.scanned_user_mods_dir()
    return None if mods is None else mods / MOD_NAME


def windows_user_install_dir() -> Path | None:
    """Windows non-admin fallback folder (`Documents\\My Games\\...\\Mods\\CivvisControl`)
    used when Steam's `Program Files (x86)\\...\\DLC` refuses writes without UAC."""
    mods = env.windows_fallback_mods_dir()
    return None if mods is None else mods / MOD_NAME


def _use_finder() -> bool:
    """macOS Finder AppleScript fallback must never run on Windows."""
    return not env.on_windows()


def install_dir(config: dict | None = None) -> Path:
    """Where an install of `config` goes; with no config, where the mod IS.

    The user folder for a person's game or a league table on a Mac that has one,
    the install's `DLC` tree for everything else. Asked without a config (status, uninstall,
    the installed settings) the answer is the user folder while the mod sits
    there (including the Windows non-admin fallback folder) and the `DLC` tree
    otherwise, so the question "is it installed, and as what" needs no memory
    of which kind of run installed it.
    """
    user = user_install_dir()
    if user is not None and (in_the_user_folder(config) if config is not None
                             else mod_present(user)):
        return user
    if config is None:
        win_user = windows_user_install_dir()
        if win_user is not None and mod_present(win_user):
            return win_user
    return env.assets_dir() / "DLC" / MOD_NAME


def _copies(target: Path) -> list[Path]:
    """`target` and, when it is one of the real locations, the other one(s).

    One mod id in two scanned folders is two mods to the game, so an install
    removes the other location's copy and an uninstall removes all. A target
    that is neither (a test's scratch folder, a caller's own tree) stands
    alone: nothing outside it is looked at, let alone removed.
    """
    places: list[Path] = []
    for candidate in (user_install_dir(), windows_user_install_dir()):
        if candidate is not None and candidate not in places:
            places.append(candidate)
    try:
        dlc = env.assets_dir() / "DLC" / MOD_NAME
        if dlc not in places:
            places.append(dlc)
    except SystemExit:
        pass  # no install found: there is no DLC copy to speak of
    return [target] + ([place for place in places if place != target]
                       if target in places else [])


def _indexed_by_mtime(target: Path) -> bool:
    """Whether a change at `target` goes unnoticed until `Mods.sqlite` is dropped.

    True for the install's tree (measured, the module docstring). False for the
    user folder: a rewritten mod there was reloaded by the next launch with the
    index in place ("Deleted 1 mods. Discovered 1 mods.", 2026-12-04), and
    dropping it would reset which of the player's own mods are switched on.
    """
    return target != user_install_dir()


def check_syntax(path: Path) -> str | None:
    """Reject a script that will not parse, before the game swallows it.

    A Lua syntax error in a mod script is the worst failure mode here: the
    context loads, the script dies at parse time, and nothing is written to any
    log -- so a broken agent is indistinguishable from a game that is thinking.
    ``luac -p`` costs milliseconds and turns that into an install-time error.
    Absent ``luac``, the check is skipped rather than faked.
    """
    if shutil.which("luac") is None:
        return None
    result = subprocess.run(["luac", "-p", str(path)], capture_output=True, text=True)
    if result.returncode == 0:
        return None
    return (result.stderr or result.stdout).strip()


def _write_script(written: Path, script: str) -> None:
    """Write one configured script, refusing a size or syntax Civ VI would drop."""
    # Write exactly the bytes we checked. Windows text mode can add a CR
    # per line, enough to push a large seat past the game's limit.
    data = script.encode("utf-8")
    size = len(data)
    if size > LUA_SIZE_KNOWN_GOOD:
        raise SystemExit(
            f"{written.name} would install at {size} bytes, above the "
            f"{LUA_SIZE_KNOWN_GOOD} known to load; Civ VI drops a "
            f"larger script without a word (pin 2ddcd5889, G86)")
    written.write_bytes(data)
    error = check_syntax(written)
    if error:
        raise SystemExit(f"{written.name} does not parse: {error}")


# ★★ HOTSEAT. In a hotseat game the local player is whichever human seat is
# playing, so the agent runs as one CONTEXT PER CIVVIS SEAT: a copy of
# CivvisControlAgent.lua per seat, each with its own `HotseatSeat`, name and run
# tag, listed in place of the single agent context. UI contexts keep separate
# globals, so no seat's turn bookkeeping, tile cache or unit memory can leak into
# another's, and `CivvisSeat.gate` keeps every copy silent outside its own turn.
# PlayerChange (the hand-over screen) joins the screen closer only here.
HOTSEAT_AGENT = "CivvisControlAgentSeat{seat}"
HOTSEAT_PLAYER_CHANGE = """		<!-- Hotseat only (install.py): the hand-over screen. On a CIVVIS seat the
		     closer presses its Start Turn; on the operator's it waits for them. -->
		<ReplaceUIScript id="CivvisControlHotseatPlayerChange">
			<Properties>
				<LuaContext>PlayerChange</LuaContext>
				<LuaReplace>CivvisControlAutoClose.lua</LuaReplace>
			</Properties>
		</ReplaceUIScript>
"""

#: Hotseat only (install.py): the scenarios' event popup (Base/Assets/UI/Popups/
#: EventPopup.lua). Raised for one player (`:35` `if (kPopupData.ForPlayer ~= nil
#: and kPopupData.ForPlayer ~= playerID) then return; end`) and queued at once
#: (`:175` `UIManager:QueuePopup(ContextPtr, PopupPriority.Medium)`), with no
#: closer it waited under the cover and opened on the person's turn, a CIVVIS
#: seat's event in front of them (as Historic Moments did before #6000). On a
#: CIVVIS seat's turn the closer now draws it under the cover and closes it the
#: way its Continue button does (`:341`, `OnClose`); on the person's it is
#: theirs. Never in a single-player install: the ladder's screens are as they were.
HOTSEAT_EVENT_POPUP = """		<!-- Hotseat only (install.py): the scenarios' event popup. On a CIVVIS
		     seat's turn the closer closes it; on a person's it is theirs. -->
		<ReplaceUIScript id="CivvisControlHotseatEventPopup">
			<Properties>
				<LuaContext>EventPopup</LuaContext>
				<LuaReplace>CivvisControlAutoClose.lua</LuaReplace>
			</Properties>
		</ReplaceUIScript>
"""

#: Hotseat only (install.py): Gathering Storm's 12-slide intro popup
#: (DLC/Expansion2/UI/Additions/ExpansionIntro.lua). On a person's turn the
#: closer leaves it to the player and deselects any auto-selected unit on close
#: so clicking rapidly through Next -> Continue cannot leak a double-click into
#: WorldInput.lua:3904/1474 (`OnSelectionDoubleTap` -> `MoveUnitToCursorPlot`)
#: and march the Turn 1 Settler off its starting tile. Never in single-player.
HOTSEAT_EXPANSION_INTRO = """		<!-- Hotseat only (install.py): Gathering Storm's Turn 1 intro popup.
		     On a person's turn it stays theirs and deselects on close so rapid
		     Next -> Continue clicks cannot double-click-move the Settler. -->
		<ReplaceUIScript id="CivvisControlHotseatExpansionIntro">
			<Properties>
				<LuaContext>ExpansionIntro</LuaContext>
				<LuaReplace>CivvisControlAutoClose.lua</LuaReplace>
			</Properties>
		</ReplaceUIScript>
"""


#: Hotseat only: the repair of Civ VI's notification list, which writes into
#: freed memory after a change of the local player (the file says how). The
#: shipped panel loads it by its name (NotificationPanel.lua:1896), and
#: `ImportFiles` puts it where that include looks.
HOTSEAT_NOTIFICATIONS = "NotificationPanel_Civvis"
HOTSEAT_NOTIFICATIONS_ACTION = f"""		<!-- Hotseat only (install.py): Civ VI's notification list, emptied whole. -->
		<ImportFiles id="CivvisHotseatNotifications">
			<File>{HOTSEAT_NOTIFICATIONS}.lua</File>
		</ImportFiles>
"""


#: Hotseat with a person at the Mac only: the cover over every turn that is not
#: theirs, and the view kept across those turns (CivvisHotseatCover.lua). A
#: context of its own, so the screen it draws sits in the popup queue rather
#: than inside a shipped screen; its script is configured like the others.
HOTSEAT_COVER = "CivvisHotseatCover"
HOTSEAT_COVER_ACTION = """		<!-- Hotseat with a person only (install.py): the cover over CIVVIS's turns. -->
		<AddUserInterfaces id="CivvisHotseatCoverUI">
			<Properties>
				<Context>InGame</Context>
			</Properties>
			<File>CivvisHotseatCover.xml</File>
		</AddUserInterfaces>
"""


def hotseat_cover_wanted(config: dict) -> bool:
    """Whether this install carries the cover context: a hotseat game a person
    plays, with the cover or their hand-over pressed for them asked for."""
    return bool(config.get("Hotseat") and config.get("HotseatHumanSeats")
                and (config.get("HotseatCover") or config.get("HotseatAutoStart")))


#: The see-through wait (`tools/civ6_hotseat.py`, on by default in a person's
#: covered game, `--no-see-through` leaves it out; CivvisHotseatCover.lua): one gameplay script, the only side that can
#: set whose fog the screen draws (CivvisHotseatObserver.lua). In no install
#: but that game's: every other hotseat install has no gameplay script at all.
HOTSEAT_OBSERVER = "CivvisHotseatObserver"
HOTSEAT_OBSERVER_ACTION = """		<!-- The see-through wait only (install.py): whose fog the screen draws. -->
		<AddGameplayScripts id="CivvisHotseatObserverScript">
			<File>CivvisHotseatObserver.lua</File>
		</AddGameplayScripts>
"""


#: The see-through wait only, beside the observer: the map's own layers (unit
#: flags, city banners, resource icons, map pins) drawn for the person whose
#: fog is held, not for the CIVVIS seat that is playing (CivvisHotseatView.lua,
#: owner 2026-12-07: "ensure we can see our own map during hotseat
#: playtesting"). One script in front of the shipped one in each context; it
#: chains standard UI mods (Better Builder Charges Tracking, Detailed Map Tacks,
#: and our VFS-enabled copy of Sukritact's Simple UI Adjustments) before the
#: shipped fallback so both the UI mod and the see-through layer work together.
#: When a player has Sukritact subscribed directly in Steam Workshop (where
#: `CityBannerManager_Suk_UI.lua` is not in VFS `<ImportFiles>`), `CityBannerManager`
#: omits `<LoadOrder>` so Sukritact keeps winning instead of falling back to stock.
HOTSEAT_VIEW = "CivvisHotseatView"
HOTSEAT_VIEW_CONTEXTS = ("UnitFlagManager", "CityBannerManager", "WorldViewIconsManager", "MapPinManager")


def hotseat_view_actions(*, city_banner_high_order: bool = True) -> str:
    blocks: list[str] = []
    for context in HOTSEAT_VIEW_CONTEXTS:
        order = (f"\t\t\t\t<LoadOrder>{HOTSEAT_LOAD_ORDER}</LoadOrder>\n"
                 if (context != "CityBannerManager" or city_banner_high_order) else "")
        blocks.append(
            f"""\t\t<!-- The see-through wait only (install.py): {context} drawn for the person. -->
\t\t<ReplaceUIScript id="CivvisHotseatView{context}">
\t\t\t<Properties>
{order}\t\t\t\t<LuaContext>{context}</LuaContext>
\t\t\t\t<LuaReplace>{HOTSEAT_VIEW}.lua</LuaReplace>
\t\t\t</Properties>
\t\t</ReplaceUIScript>
"""
        )
    return "".join(blocks)


HOTSEAT_VIEW_ACTIONS = ""  # initialized after HOTSEAT_LOAD_ORDER below


HOTSEAT_HANDICAP = "CivvisHotseatHandicap"
HOTSEAT_HANDICAP_ACTIONS = """		<UpdateDatabase id="CivvisHotseatHandicapModifiers">
			<Properties><LoadOrder>100000</LoadOrder></Properties>
			<File>CivvisHotseatHandicap.sql</File>
		</UpdateDatabase>
		<AddGameplayScripts id="CivvisHotseatHandicapScript">
			<File>CivvisHotseatHandicap.lua</File>
		</AddGameplayScripts>
"""


def handicap_modinfo(text: str) -> str:
    """A Single Player game's modinfo with the bonus script and its database rows."""
    listed = "".join(f"\t\t<File>{HOTSEAT_HANDICAP}.{ext}</File>\n" for ext in ("lua", "sql"))
    return (text.replace("\t</Files>", listed + "\t</Files>", 1)
            .replace("\t</InGameActions>", HOTSEAT_HANDICAP_ACTIONS + "\t</InGameActions>", 1))


def hotseat_see_through_wanted(config: dict) -> bool:
    """Whether this install carries the see-through wait: a person's hotseat
    game with the cover, unless `--no-see-through` turned it off."""
    return bool(hotseat_cover_wanted(config) and config.get("HotseatCover")
                and config.get("HotseatSeeThrough") is True)


#: Watching the CIVVIS seats play (`tools/civ6_hotseat.py --watch`, off unless
#: asked; CivvisWatch.lua): the overlay that names every action as the seat's
#: agent issues it one at a time (`CivvisPace` in CivvisControlAgent.lua),
#: shows a policy change as a card, and puts every seat's turn side by side.
#: A context of its own that takes no input; in no install but that game's.
HOTSEAT_WATCH = "CivvisWatch"
HOTSEAT_WATCH_ACTION = """		<!-- The watch only (install.py): every CIVVIS action named on screen. -->
		<AddUserInterfaces id="CivvisWatchUI">
			<Properties>
				<Context>InGame</Context>
			</Properties>
			<File>CivvisWatch.xml</File>
		</AddUserInterfaces>
"""


def hotseat_watch_wanted(config: dict) -> bool:
    """Whether this install carries the watch: a harness-run hotseat game
    asked for it (`--watch`). Never the person-facing `--manual-lobby` install,
    which a person keeps and plays other games with."""
    return bool(config.get("Hotseat") and config.get("HotseatWatch") is True
                and config.get("HotseatSeats") and not config.get("RequireHarness"))


def hotseat_seat_tag(tag: str | None, seat: int) -> str:
    """The run tag one hotseat seat's agent writes and its brain reads."""
    return f"{tag or 'unset'}-p{int(seat)}"


HOTSEAT_PERSON_BOARD = "CivvisPersonBoard"
HOTSEAT_PERSON_BOARD_ACTION = """		<!-- The person's board only (install.py): their own seat's board, for a mirror. -->
		<AddUserInterfaces id="CivvisPersonBoardUI">
			<Properties>
				<Context>InGame</Context>
			</Properties>
			<File>CivvisPersonBoard.xml</File>
		</AddUserInterfaces>
"""


def hotseat_person_board_wanted(config: dict) -> bool:
    """Whether this install writes the person's own board (CivvisPersonBoard.lua):
    a harness-run hotseat game a person plays that asked for it
    (`--person-board`). Never the person-facing `--manual-lobby` install, which
    a person keeps and plays other games with."""
    return bool(config.get("Hotseat") and config.get("HotseatPersonBoard") is True
                and config.get("HotseatHumanSeats") and config.get("HotseatSeats")
                and not config.get("RequireHarness"))


def hotseat_person_tag(tag: str | None, seat: int) -> str:
    """The run a person's own board is written under (`CivvisPersonBoard.run`
    is the same words in the game). Not `-p<seat>`: that names a CIVVIS seat's
    run, which a decider plays from and the readers of a game's seat folders
    count."""
    return f"{tag or 'unset'}-own{int(seat)}"


def hotseat_agent_seats(config: dict) -> list[int]:
    """Every seat that gets an agent context: CIVVIS seats, then test stubs."""
    if not config.get("Hotseat"):
        return []
    seats = [int(s) for s in config.get("HotseatSeats") or []]
    seats += [int(s) for s in config.get("HotseatStubSeats") or [] if int(s) not in seats]
    return seats


def hotseat_seat_config(config: dict, seat: int) -> dict:
    """One seat context's settings: the run's, under that seat's tag and name.

    A stub seat (`HotseatStubSeats`, the `--auto-human` test stand-in for the
    operator) plays the mod's own fallback ladder with no decision worker.
    """
    names = config.get("HotseatNames") or {}
    lanes = config.get("HotseatSeatLanes") or {}
    seat_config = dict(config)
    seat_config.pop("HotseatNames", None)
    seat_config.pop("HotseatSeatLanes", None)
    seat_config.update({
        "RunTag": hotseat_seat_tag(config.get("RunTag"), seat),
        "HotseatSeat": int(seat),
        # A row the front lobby names keeps that name in the game: the seat
        # claims its name on its first turn (`CivvisSeat.claim`), and used to
        # claim the harness's ("CIVVIS jack 3", or one "CIVVIS HolyRoller" for
        # two rows the staging room had numbered).
        "HotseatName": (front_row_names(config).get(int(seat))
                        or names.get(str(seat)) or names.get(seat)),
    })
    # `--agents`: a seat's agent plays its own victory lane, and the mod's
    # lane-read rules (the congress votes, the alliances) follow the lane its
    # decision worker was given, as they do on the single seat.
    lane = lanes.get(str(seat)) or lanes.get(seat)
    if lane:
        seat_config["VictoryLane"] = lane
    if int(seat) in {int(s) for s in config.get("HotseatStubSeats") or []}:
        seat_config["CivvisDecides"] = False
    return seat_config


#: Hot Seat and unattended Single Player trials with engine rivals both
#: need a reply to a leader. Quick Deals (2460661464) replaces DiplomacyActionView
#: at `<LoadOrder>99999</LoadOrder>` (QuickDeals.modinfo `qd_diplomacyactionview`).
#: Load the closer after it. CivvisControlAutoClose.lua includes Quick Deals'
#: file when installed, so its own trade screen still works.
HOTSEAT_LOAD_ORDER = 200000
HOTSEAT_VIEW_ACTIONS = hotseat_view_actions()
_LEADER_SCREEN = re.compile(r'(<ReplaceUIScript id="CivvisControlAutoCloseDiplomacyActionView">\s*'
                            r'<Properties>\n)(\t*)')


def leader_screen_load_order(text: str) -> str:
    found = _LEADER_SCREEN.search(text)
    if found is None:
        raise SystemExit("CivvisControl.modinfo has no leader-screen closer to order")
    indent = found.group(2)
    return (text[:found.end(1)] + f"{indent}<LoadOrder>{HOTSEAT_LOAD_ORDER}</LoadOrder>\n"
            + text[found.end(1):])


QUICK_DEALS_COMPAT = "CivvisQuickDeals"
QUICK_DEALS_TERMS = "CivvisQuickDealsTerms"
QUICK_DEALS_MOD_ID = "5aceed03-8639-4a81-8cbf-03f54d543502"
QUICK_DEALS_CONTEXTS = ("qd_offerautomator", "qd_popuptab_sale", "qd_popuptab_purchase")
#: Soft load-order references for standard UI mods whose VFS ImportFiles
#: replace screens wrapped by CivvisControlAutoClose.lua or CivvisHotseatView.lua
#: (Better Trade Screen: TradeOverview/TradeRouteChooser; Detailed Map Tacks:
#: MapPinManager; Better Builder Charges Tracking: UnitFlagManager). Soft
#: references are ignored when the mod is absent.
BETTER_TRADE_SCREEN_MOD_ID = "8d4fa23a-ef43-440c-8422-2bec11f8f5d7"
DETAILED_MAP_TACKS_MOD_ID = "4ecfcc62-5471-4435-b295-590df213e8d8"
BUILDER_CHARGES_MOD_ID = "c6477d9f-6bad-4d24-9e76-49cda4f0a966"
SUKRITACT_MOD_ID = "805cc499-c534-4e0a-bdce-32fb3c53ba38"


def hotseat_quick_deals_modinfo(text: str) -> str:
    """One optional wrapper for the installed Quick Deals contexts."""
    text = text.replace(
        "\t</References>",
        f'\t\t<Mod id="{QUICK_DEALS_MOD_ID}" title="Quick Deals"/>\n'
        f'\t\t<Mod id="{BETTER_TRADE_SCREEN_MOD_ID}" title="Better Trade Screen"/>\n'
        f'\t\t<Mod id="{DETAILED_MAP_TACKS_MOD_ID}" title="Detailed Map Tacks"/>\n'
        f'\t\t<Mod id="{BUILDER_CHARGES_MOD_ID}" title="Better Builder Charges Tracking"/>\n\t</References>',
        1,
    )
    files = "".join(f"\t\t<File>{name}.lua</File>\n"
                    for name in (QUICK_DEALS_COMPAT, QUICK_DEALS_TERMS))
    text = text.replace("\t</Files>", files + "\t</Files>", 1)
    imports = ('\t\t<ImportFiles id="CivvisQuickDealsFiles">\n'
               + files.replace("\t\t<File>", "\t\t\t<File>") + '\t\t</ImportFiles>\n')
    replacements = "".join(
        f'\t\t<ReplaceUIScript id="CivvisQuickDeals_{context}">\n'
        f'\t\t\t<Properties>\n'
        f'\t\t\t\t<LoadOrder>{HOTSEAT_LOAD_ORDER}</LoadOrder>\n'
        f'\t\t\t\t<LuaContext>{context}</LuaContext>\n'
        f'\t\t\t\t<LuaReplace>{QUICK_DEALS_COMPAT}.lua</LuaReplace>\n'
        f'\t\t\t</Properties>\n'
        f'\t\t</ReplaceUIScript>\n'
        for context in QUICK_DEALS_CONTEXTS)
    return text.replace("\t</InGameActions>", imports + replacements + "\t</InGameActions>", 1)


def hotseat_modinfo(text: str, seats: list[int], cover: bool = False,
                    see_through: bool = False, watch: bool = False,
                    handicap: bool = False, person_board: bool = False,
                    city_banner_high_order: bool = True) -> str:
    """The modinfo for a hotseat install: seat agents, the hand-over screen,
    with `cover` the person's cover context, with `see_through` the
    gameplay script that sets whose fog is drawn, with `watch` the
    overlay that names every CIVVIS action, with `handicap` the
    opt-in gameplay actions for per-agent AI bonuses, and with `person_board`
    the context that writes the person's own board."""
    names = [HOTSEAT_AGENT.format(seat=seat) for seat in seats]
    action = re.search(r'(<AddUserInterfaces id="CivvisControlAgentUI">.*?)'
                       r'(\t*<File>CivvisControlAgent\.xml</File>\n)(.*?</AddUserInterfaces>)',
                       text, flags=re.S)
    if action is None or "</Files>" not in text or "</InGameActions>" not in text:
        raise SystemExit("CivvisControl.modinfo has no agent context to split per seat")
    indent = re.match(r"\t*", action.group(2)).group(0)
    files = "".join(f"{indent}<File>{name}.xml</File>\n" for name in names)
    text = text[:action.start(2)] + files + text[action.end(2):]
    # Every file an action names must be listed under <Files>, or the game drops
    # the action without a word (the note above <Files> in the modinfo).
    listed = "".join(f"\t\t<File>{name}.xml</File>\n\t\t<File>{name}.lua</File>\n"
                     for name in names + ([HOTSEAT_COVER] if cover else [])
                     + ([HOTSEAT_WATCH] if watch else [])
                     + ([HOTSEAT_PERSON_BOARD] if person_board else []))
    listed += f"\t\t<File>{HOTSEAT_NOTIFICATIONS}.lua</File>\n"
    if see_through:
        listed += f"\t\t<File>{HOTSEAT_OBSERVER}.lua</File>\n\t\t<File>{HOTSEAT_VIEW}.lua</File>\n"
    if handicap:
        listed += "".join(f"\t\t<File>{HOTSEAT_HANDICAP}.{ext}</File>\n"
                          for ext in ("lua", "sql"))
        text = text.replace("Changes no rules.", "Includes this table's CIVVIS AI bonuses.", 1)
    text = text.replace("\t</Files>", listed + "\t</Files>", 1)
    text = leader_screen_load_order(text)
    view_actions = hotseat_view_actions(city_banner_high_order=city_banner_high_order)
    actions = (HOTSEAT_PLAYER_CHANGE + HOTSEAT_EVENT_POPUP + HOTSEAT_EXPANSION_INTRO
               + HOTSEAT_NOTIFICATIONS_ACTION
               + (HOTSEAT_COVER_ACTION if cover else "")
               + (HOTSEAT_OBSERVER_ACTION + view_actions if see_through else "")
               + (HOTSEAT_WATCH_ACTION if watch else "")
               + (HOTSEAT_PERSON_BOARD_ACTION if person_board else "")
               + (HOTSEAT_HANDICAP_ACTIONS if handicap else ""))
    return text.replace("\t</InGameActions>", actions + "\t</InGameActions>", 1)


#: The FrontEnd block of the modinfo: the one `UpdateDatabase` that rewrites the
#: Create Game defaults (CivvisControlConfig.xml).
_FRONTEND_ACTIONS = re.compile(r"\t<FrontEndActions>.*?</FrontEndActions>\n", re.S)

#: The front lobby (`FrontLobby`, the person-facing install only): the game
#: opens on the Hot Seat setup page and CIVVIS's rows are seated for the player
#: (mod/CivvisFrontLobby.lua, which says what it does and when it does not).
FRONT_LOBBY = "CivvisFrontLobby"
#: The shipped main menu script it rides on, and the name its copy must keep:
#: a FrontEnd `ImportFiles` replaces a shipped UI file by its file name.
FRONT_MENU = "MainMenu.lua"
#: How long after the install a launch still counts as the one CIVVIS started.
FRONT_LOBBY_WINDOW_S = 1200
#: What the shipped script must hold for the appended lines to mean anything.
_FRONT_MENU_NEEDS = (re.compile(rb"\bfunction\s+OnHotSeat\s*\("),
                     re.compile(rb"\bfunction\s+OnShow\s*\("),
                     re.compile(rb"ContextPtr:SetShowHandler\(\s*OnShow\s*\)"))
#: The quick game (`FrontLobbyQuick`, `civ6_hotseat.py --quick-game`): the same
#: hook rides on two more of this install's scripts, the Hot Seat setup page's
#: and the staging room's, and presses Confirm Settings and Start Game for the
#: player. {file name: (the hook's `Role`, what the script must hold)}.
FRONT_SETUP, FRONT_ROOM = "HostGame.lua", "StagingRoom.lua"
_FRONT_QUICK_NEEDS = {
    FRONT_SETUP: ("setup", (re.compile(rb"\bfunction\s+OnConfirmClick\s*\("),
                            re.compile(rb"\bfunction\s+OnShow\s*\("),
                            re.compile(rb"ContextPtr:SetShowHandler\(\s*OnShow\s*\)"),
                            re.compile(rb"ContextPtr:SetInputHandler\(\s*OnInputHandler\s*\)"),
                            re.compile(rb"\bNetwork\.HostGame\s*\("))),
    FRONT_ROOM: ("room", (re.compile(rb"\bfunction\s+OnReadyButton\s*\("),
                          re.compile(rb"\bfunction\s+OnShow\s*\("),
                          re.compile(rb"ContextPtr:SetShowHandler\(\s*OnShow\s*\)"),
                          re.compile(rb"ContextPtr:SetInputHandler\(\s*OnInputHandler\s*,\s*true\s*\)"),
                          re.compile(rb"\bNetwork\.LaunchGame\s*\("))),
}
#: Every file a front-lobby install can carry (`front_scripts`).
FRONT_FILES = (FRONT_MENU, FRONT_SETUP, FRONT_ROOM)


#: ⚠ `AddUserInterfaces` and `ReplaceUIScript` never load in FrontEndActions on
#: this build (the note in CivvisControl.modinfo). `ImportFiles` does: it is how
#: Workshop mods replace a front-end script, with a LoadOrder above the shipped
#: content's so the copy wins.
def front_lobby_actions(files: tuple[str, ...] = (FRONT_MENU,)) -> str:
    listed = "".join(f"\t\t\t<File>{name}</File>\n" for name in files)
    return f"""\t<FrontEndActions>
\t\t<!-- The front lobby (install.py `front_scripts`): this install's own
\t\t     {FRONT_MENU} with {FRONT_LOBBY}.lua appended (and, for a quick game,
\t\t     its setup page's and staging room's scripts the same way). Nothing
\t\t     here touches the Create Game defaults. -->
\t\t<ImportFiles id="CivvisControlFrontLobby">
\t\t\t<Properties>
\t\t\t\t<LoadOrder>10000</LoadOrder>
\t\t\t</Properties>
{listed}\t\t</ImportFiles>
\t</FrontEndActions>
"""


FRONT_LOBBY_ACTIONS = front_lobby_actions()


def stock_front_menu() -> Path:
    """The main menu script this install ships."""
    return env.assets_dir() / "Base" / "Assets" / "UI" / "FrontEnd" / FRONT_MENU


def stock_front_script(name: str) -> Path:
    """One of `FRONT_FILES` as this install ships it."""
    if name == FRONT_MENU:
        return stock_front_menu()
    return stock_front_menu().parent / "Multiplayer" / name


def front_names(config: dict, seats: list[int]) -> dict[int, str]:
    """Each front-lobby row's name in the staging room: its agent's
    (`HotseatNames`, "CIVVIS HolyRoller"), numbered where two rows would share
    one. A row with no agent named (`--agents` not given: `HotseatSeatAgents`
    empty) keeps the hook's own ("CIVVIS n")."""
    named = config.get("HotseatNames") or {}
    agents = config.get("HotseatSeatAgents") or {}
    names = {seat: named.get(str(seat)) or named.get(seat) for seat in seats
             if agents.get(str(seat)) or agents.get(seat)}
    names = {seat: str(name)[:32] for seat, name in names.items() if name}
    count: dict[str, int] = {}
    for name in names.values():
        count[name] = count.get(name, 0) + 1
    seen: dict[str, int] = {}
    for seat in sorted(names):
        name = names[seat]
        if count[name] > 1:
            seen[name] = seen.get(name, 0) + 1
            names[seat] = f"{name} {seen[name]}"
    return names


def front_scripts(config: dict, stock: dict[str, bytes] | None = None) -> dict[str, bytes]:
    """Every script a front-lobby install carries, by file name; {} for none.

    `FRONT_MENU` alone, as `front_menu` makes it; for a quick game
    (`FrontLobbyQuick`) also the setup page's and the staging room's, each
    this install's own with the same hook appended under its `Role`. The quick
    game is all three or none: when either of the two cannot be read or is not
    the script the lines were written against, the menu is the plain front
    lobby's and the player confirms and starts by hand. `stock`: the shipped
    scripts, for tests (a name left out is read from the install)."""
    from_disk = stock is None
    stock = dict(stock or {})
    extra: dict[str, bytes] = {}
    if config.get("FrontLobbyQuick"):
        for name, (_role, needs) in _FRONT_QUICK_NEEDS.items():
            shipped = stock.get(name)
            if shipped is None:
                try:
                    shipped = stock_front_script(name).read_bytes()
                except (OSError, SystemExit):
                    break
            if not all(need.search(shipped) for need in needs):
                break
            extra[name] = shipped
    quick = len(extra) == len(_FRONT_QUICK_NEEDS)
    menu = front_menu(config, stock.get(FRONT_MENU), quick=quick)
    if menu is None:
        return {}
    scripts = {FRONT_MENU: menu}
    if quick:
        for name, shipped in extra.items():
            role = _FRONT_QUICK_NEEDS[name][0]
            scripts[name] = front_menu(config, shipped, quick=True, role=role)
    # Pair each imported front-end Lua script with its matching shipped XML
    # when present on disk so mods that replace MainMenu.xml / HostGame.xml /
    # StagingRoom.xml at LoadOrder 9999 (e.g. Multiplayer Helper) cannot leave
    # stock MainMenu.lua running against an older XML lacking Challenge* controls.
    # Only read from disk when callers did not supply an explicit `stock` dict.
    for name in tuple(scripts):
        xml_name = Path(name).with_suffix(".xml").name
        if xml_name in stock:
            scripts[xml_name] = stock[xml_name]
        elif from_disk:
            try:
                xml_path = stock_front_script(name).with_suffix(".xml")
                if xml_path.is_file():
                    scripts[xml_name] = xml_path.read_bytes()
            except (OSError, SystemExit):
                pass
    return scripts


def front_rows(config: dict) -> list[int]:
    """The rows a front-lobby install makes CIVVIS's, in order: CIVVIS's own
    seats (never row 0, the player's, and never a test stub's), less the rows
    the player gave to Civ VI's AI (`--front-seats`). [] when the install did
    not ask for the front lobby."""
    if not (config.get("RequireHarness") and config.get("FrontLobby") and config.get("Hotseat")):
        return []
    seats = sorted({int(s) for s in config.get("HotseatSeats") or [] if int(s) > 0})
    chosen = config.get("FrontLobbySeats")
    if chosen:
        seats = [seat for seat in seats if seat in {int(s) for s in chosen}]
    return seats


def front_row_names(config: dict) -> dict[int, str]:
    """The one name of each front-lobby row, in the staging room and in the
    game: its agent's where one was named (`front_names`), else "CIVVIS n" by
    its place among the rows ("CIVVIS" when it is the only one)."""
    seats = front_rows(config)
    named = front_names(config, seats)
    return {seat: named.get(seat) or ("CIVVIS" if len(seats) == 1 else f"CIVVIS {place}")
            for place, seat in enumerate(seats, 1)}


def front_menu(config: dict, stock: bytes | None = None, *, quick: bool = False,
               role: str | None = None) -> bytes | None:
    """The main menu script a front-lobby install carries, or None for none.

    It is THIS install's own script, byte for byte, with the front lobby
    appended: no copy of the game's code is shipped, and a game update is
    picked up at the next install. None, and so the shipped menu and the
    by-hand steps, when the install did not ask (`FrontLobby` with
    `RequireHarness`), when the script cannot be read, or when it is not the
    script the appended lines were written against.
    """
    if not (config.get("RequireHarness") and config.get("FrontLobby")):
        return None
    try:
        armed = int(config.get("FrontLobbyAt") or 0)
    except (TypeError, ValueError):
        return None
    seats = front_rows(config)
    if armed <= 0 or not seats:
        return None
    if stock is None:
        try:
            stock = stock_front_menu().read_bytes()
        except (OSError, SystemExit):
            return None
    if role is None and not all(need.search(stock) for need in _FRONT_MENU_NEEDS):
        return None
    # Every row's name is told, never worked out in the game: it is the name
    # the seat claims on its first turn too (`hotseat_seat_config`).
    names = front_row_names(config)
    # The quick game's table (`civ6_hotseat.QUICK_TABLE`): set on the setup
    # page before Confirm Settings, and every row's Difficulty in the staging
    # room. Only a quick game's copies carry it: a player who sets the game up
    # by hand keeps the page as Civ VI gives it.
    table = config.get("FrontLobbyTable") if quick else None
    modes = (table or {}).get("Modes") or []
    table = {key: value for key, value in (table or {}).items() if key != "Modes"}
    # `quick` and `role` are `front_scripts`'s: the quick game's three copies.
    settings = ("CivvisFrontLobbyConfig = { "
                f"ArmedAt = {armed}, WindowSeconds = {FRONT_LOBBY_WINDOW_S}, "
                f"Seats = {{ {', '.join(str(int(seat)) for seat in seats)} }}"
                + (f", Names = {lua_value(names)}" if names else "")
                + (", Quick = true" if quick else "")
                + (f", Table = {lua_value(table)}" if table else "")
                + (f", Modes = {lua_value(list(modes))}" if table and modes else "")
                + (f', Role = "{role}"' if role else "") + " };\n")
    hook = (MOD_SOURCE / f"{FRONT_LOBBY}.lua").read_text(encoding="utf-8")
    return stock + b"\n\n" + (settings + hook).encode("utf-8")


def person_facing_modinfo(text: str, front_lobby: bool = False,
                          files: tuple[str, ...] = (FRONT_MENU,)) -> str:
    """The modinfo for `RequireHarness` (`civ6_hotseat.py --manual-lobby`).

    That install is left in place by a person who plays other games with it,
    so it must not re-default their Create Game screen: the FrontEnd block's
    `UpdateDatabase` goes. Without `front_lobby` only InGameActions remain,
    the shape shipped DLC already has (`DLC/ScoutCat/ScoutCat.modinfo`:
    InGameActions only); with it the block holds the one file import of
    `front_menu` (a quick game: `files`, the three of `front_scripts`). The
    settings file stays listed under <Files>, unreferenced, like
    CivvisControlSetup.lua.
    """
    text, removed = _FRONTEND_ACTIONS.subn(
        lambda _: front_lobby_actions(files) if front_lobby else "", text, count=1)
    if removed != 1 or "CivvisControlSetupDefaults" in text:
        raise SystemExit("CivvisControl.modinfo has no single FrontEndActions block to drop")
    if front_lobby:
        if "\t</Files>" not in text:
            raise SystemExit("CivvisControl.modinfo has no <Files> list")
        listed = "".join(f"\t\t<File>{name}</File>\n" for name in files)
        text = text.replace("\t</Files>", f"{listed}\t</Files>", 1)
    elif "<FrontEndActions>" in text:
        raise SystemExit("CivvisControl.modinfo has no single FrontEndActions block to drop")
    return text


#: A quick game's AI bonus level for a CIVVIS row (`civ6_hotseat.QUICK_AI_BONUSES`):
#: the bonuses Civ VI gives its own AI at the Difficulty the row is set to
#: (mod/CivvisHotseatHandicap.lua, "row").
ROW_LEVEL = "row"


def without_unseated_row_bonuses(config: dict) -> dict:
    """`config` without a quick game's "row" AI bonuses when the quick game
    itself cannot be installed (`front_scripts`: all three scripts, or none).
    They ride on its table: set up by hand, every row's Difficulty is the
    player's own choice and no bonus follows it (docs/CIV6_HOTSEAT_HANDICAP.md:
    never a hidden change to the game's difficulty box)."""
    levels = config.get("HotseatAgentCheatLevels") or {}
    if not any(level == ROW_LEVEL for level in levels.values()):
        return config
    if config.get("RequireHarness") and len(front_scripts(config)) == len(FRONT_FILES):
        return config
    kept = {seat: level for seat, level in levels.items() if level != ROW_LEVEL}
    config = dict(config, HotseatAgentCheatLevels=kept)
    if not kept:
        config.pop("HotseatAgentCheatLevels")
        # Raised Firaxis rows (`--firaxis-cheat-level`) are given on the same
        # new game's first turn.
        if not config.get("HotseatFiraxisCheatLevels"):
            config.pop("HotseatAgentCheatNewGame", None)
    return config


AI_FIX_DEFAULT = "site"
AI_FIX_LINEUPS = ("mixed", "strong", AI_FIX_DEFAULT, "jack", "holy", "tourist", "moonshot", "swing", "siege", "forward", "foundry", "tally")


def _bench_database(target: Path, section: str, action_id: str, order: int, sql: str) -> None:
    """Register one generated SQL file in the matching configuration or gameplay database."""
    name = action_id + ".sql"
    manifest = target / "CivvisControl.modinfo"
    text = manifest.read_text(encoding="utf-8")
    end = f"</{section}>"
    if text.count(end) != 1 or text.count("</Files>") != 1:
        raise ValueError(f"missing CivvisControl {section} or files")
    action = (f'<UpdateDatabase id="{action_id}">\n'
              f'\t\t\t<Properties><LoadOrder>{order}</LoadOrder></Properties>\n'
              f'\t\t\t<File>{name}</File>\n\t\t</UpdateDatabase>\n\t')
    text = text.replace(end, action + end)
    manifest.write_text(text.replace("</Files>", f"<File>{name}</File>\n\t</Files>"), encoding="utf-8")
    (target / name).write_text(sql, encoding="utf-8")


def _bench_votes(target: Path, config: dict) -> None:
    """Keep what a subscription tells every leader off original Firaxis opponents."""
    seats = config.get("AiFixSeats")
    if not isinstance(seats, str):
        return  # No controller seat mask. The Workshop mod follows Choose AI.

    # CivvisVotes.sql attaches to TRAIT_LEADER_MAJOR_CIV before the Lua seat
    # mask can act. Only --rival-mods assigns every opponent to one build.
    # Even in a five-seat autoplay test the engine still plays seat zero.
    published, trial = "CIVVIS_LEADER_*", "CIVTRY_LEADER_*"
    blocked = (published, trial)
    if seats and not config.get("FiraxisSelfPlay"):
        testing = config.get("AiFixTrial")
        opponent = rival_mods.TRIAL_NAME if testing else rival_mods.OWN_NAME
        if rival_mods.parse_opponents(config.get("RivalMods")) == [opponent]:
            blocked = (published,) if testing else (trial,)

    # Run after the two possible builds (CivvisVotes.sql / CivvisVotesXP2.sql).
    # Name only our own lists, children first, whether or not this database
    # enforces cascading deletes.
    names = " OR ".join(f"ListType GLOB '{name}'" for name in blocked)
    sql = "".join(f"DELETE FROM {table} WHERE {names};\n"
                  for table in ("AiFavoredItems", "AiLists", "AiListTypes"))
    _bench_database(target, "InGameActions", "CivvisBenchVotes", 300000200, sql)


def _bench_lineup(target: Path, config: dict) -> None:
    """Set Choose AI for a strength test through the active Create Game database."""
    if not config.get("FiraxisSelfPlay") or not config.get("AiFixSeats"):
        return
    mode = (config.get("GameValues") or {}).get("CIVVIS_LINEUP")
    if mode is None:
        return  # Explicit comparisons also need to work against an older default.
    if mode not in AI_FIX_LINEUPS:
        raise ValueError(f"unknown CIVVIS AI lineup {mode!r}")

    # CivvisControlSetup.lua is not loaded by the front end. Run after
    # CivvisSetup.sql, without moving the other defaults to a different order.
    # A private trial without a subscription has no picker. Give only that
    # case a hidden one-value parameter with the same configuration key.
    key = "ConfigurationGroup = 'Game' AND ConfigurationId = 'CIVVIS_LINEUP'"
    _bench_database(target, "FrontEndActions", "CivvisBenchLineup", 900, f"""
UPDATE Parameters SET DefaultValue = '{mode}' WHERE {key};
INSERT INTO DomainValues (Domain, Value, Name)
    SELECT 'CivvisBenchModes', '{mode}', '{mode}'
    WHERE NOT EXISTS (SELECT 1 FROM Parameters WHERE {key});
INSERT INTO Parameters (ParameterId, Name, Domain, DefaultValue, ConfigurationGroup,
                        ConfigurationId, GroupId, Visible)
    SELECT 'CivvisBenchLineup', 'Choose AI', 'CivvisBenchModes', '{mode}', 'Game',
           'CIVVIS_LINEUP', 'AdvancedOptions', 0
    WHERE NOT EXISTS (SELECT 1 FROM Parameters WHERE {key});
""")


def _item_bonus_key(config: dict) -> str | None:
    levels = set((config.get("AiFixBonuses") or {}).values())
    if not levels:
        return None
    level, = levels
    if type(level) is not int or not -3 <= level <= 6:
        raise ValueError("CIVVIS bonuses must be a setup level from Settler through Deity+2")
    # Only the two extensions still use the original raise keys.
    return ("ai" if config.get("AiFixExactDifficulty") else "lv") + str(level + 4)


def _existing_ai_fix(target: Path) -> Path | None:
    """Use the player's copy, including a manual install in the scanned Mods folder."""
    subscribed = rival_mods.own_subscribed()
    found = {subscribed} if subscribed else set()
    for place in _copies(target):
        for manifest in place.parent.glob("*/CivvisRivals.modinfo"):
            # Our temporary opponent from a prior game is refreshed by sync.
            if not manifest.parent.name.startswith(rival_mods.INSTALLED_PREFIX):
                found.add(manifest.parent)
    if len(found) > 1:
        raise SystemExit("Multiple CIVVIS AI fix copies found. Keep one copy before selecting "
                         "CIVVIS bonuses: " + ", ".join(str(p) for p in sorted(found)))
    return next(iter(found), None)


def _needs_bonus_files(folder: Path, key: str) -> bool:
    """Steam can still own the seven-file version 8. Never put a second copy beside it.

    The version number alone is ambiguous. Only supply files for the known
    public build (docs/CIV6_WORKSHOP.md). A partial update must never run
    the opening SQL without its script, or load both scripts at once.
    """
    from civ6_control import rivals

    try:
        info = ET.parse(folder / rivals.MANIFEST).getroot()
        if info.get("id", "").lower() != rivals.MOD_ID:
            raise ValueError("unexpected Workshop mod ID")
        setup = (folder / "CivvisSetup.sql").read_text(encoding="utf-8-sig")
        listed = {f.text for f in info.findall("Files/File")}
        if "CIVVIS_BONUSES" not in setup:
            names = {"CivvisSetup.sql", "CivvisPriorities.sql", "CivvisVotes.sql",
                     "CivvisRivals.lua", "CivvisReport.xml", "CivvisReport.lua"}
            if listed == names:
                payload = {name: (folder / name).read_text(encoding="utf-8-sig")
                           for name in names | {rivals.MANIFEST}}
                if rivals.build_id(payload) == "a9829bfa8524":
                    return True
            raise ValueError("no CIVVIS bonuses picker")
        actions = {"CivvisBonuses.sql": "UpdateDatabase", "CivvisBonuses.lua": "AddGameplayScripts"}
        if key in rivals.EXACT_LEVELS:
            actions["CivvisOpening.sql"] = "UpdateDatabase"
        if f"'{key}'" not in setup:
            raise ValueError(f"missing bonus choice {key}")
        criteria = {c.get("id") for c in info.findall("ActionCriteria/Criteria") if c.get("id")
                    and any(m.findtext("Group") == "Game" and m.findtext("ConfigurationId") == "CIVVIS_BONUSES"
                            and m.findtext("Value") == key for m in c.findall("ConfigurationValueMatches"))}
        for name, kind in actions.items():
            file = folder / name
            active = [a for a in info.findall("InGameActions/" + kind)
                      if a.get("criteria") in criteria and a.findtext("File") == name]
            if name not in listed or not active or not file.is_file() or not file.stat().st_size:
                raise ValueError(f"missing {name} for {key}")
            if len(active) != 1:
                raise ValueError(f"duplicate {name} for {key}")
        return False
    except (ET.ParseError, OSError, ValueError) as exc:
        raise SystemExit(f"Cannot set CIVVIS bonuses with this AI fix copy ({exc}). "
                         "Finish updating CIVVIS AI fix or omit the AI fix bonus setting.") from exc


def _supply_bonus_files(target: Path, key: str) -> str:
    """Use the same gated actions as the current item, only in this controller install."""
    from civ6_control import rivals

    files = rivals.bonuses()
    for name, body in files.items():
        if name == "CivvisBonuses.sql":
            # A player who used the companion with the original Workshop
            # version can still have its optional helper enabled. Tell
            # it Control is already applying the chosen level this game.
            body += "\nINSERT INTO GlobalParameters (Name, Value) VALUES ('CIVVIS_CONTROL_BONUSES', '1');\n"
        if name.endswith(".lua"):
            _write_script(target / name, body)
        else:
            (target / name).write_text(body, encoding="utf-8")
    manifest = target / "CivvisControl.modinfo"
    criteria = "<ActionCriteria>\n" + rivals.bonus_criteria() + "</ActionCriteria>\n"
    listed = "".join(f"<File>{name}</File>\n" for name in files)
    manifest.write_text(manifest.read_text(encoding="utf-8").replace("<FrontEndActions>", criteria + "<FrontEndActions>", 1)
                        .replace("</InGameActions>", rivals.BONUS_ACTIONS + "</InGameActions>", 1)
                        .replace("</Files>", listed + "</Files>", 1), encoding="utf-8")
    # Like _bench_lineup, a private one-value picker. No effect on a later
    # game and no edits to Steam's setup file or the player's preferences.
    return f"""
INSERT INTO DomainValues (Domain, Value, Name) VALUES ('CivvisBenchLevels', '{key}', '{key}');
INSERT INTO Parameters (ParameterId, Name, Domain, DefaultValue, ConfigurationGroup,
                        ConfigurationId, GroupId, Visible)
VALUES ('CivvisBenchLevel', 'CIVVIS bonuses', 'CivvisBenchLevels', '{key}', 'Game',
        'CIVVIS_BONUSES', 'AdvancedOptions', 0);
"""


def _item_bonuses(target: Path, config: dict) -> None:
    """Pick a level for the item's "CIVVIS bonuses" on the setup screen, as a player would."""
    key = _item_bonus_key(config)
    if key is None:
        return
    # After CivvisSetup.sql, and nothing at all when that item is not in the game.
    if config.get("AiFixLegacyBonuses"):
        sql = _supply_bonus_files(target, key)
    else:
        sql = (f"UPDATE Parameters SET DefaultValue = '{key}'\n"
               "WHERE ConfigurationGroup = 'Game' AND ConfigurationId = 'CIVVIS_BONUSES';\n")
    lineup = config.get("AiFixLineup")
    if lineup is not None:
        if lineup not in (*AI_FIX_LINEUPS, "split"):
            raise ValueError(f"unknown CIVVIS AI lineup {lineup!r}")
        sql += (f"UPDATE Parameters SET DefaultValue = '{lineup}'\n"
                "WHERE ConfigurationGroup = 'Game' AND ConfigurationId = 'CIVVIS_LINEUP';\n")
    _bench_database(target, "FrontEndActions", "CivvisBenchBonuses", 901, sql)


#: CIVVIS in the computer rivals' seats of a Single Player game (`SoloSeats`):
#: the adapter put in front of each seat's agent copy, the gameplay script that
#: opens and closes those seats' turns, and its interface half.
SOLO_SEAT, SOLO_TURNS, SOLO_MARK = "CivvisSoloSeat", "CivvisSolo", "CivvisSoloMark"
SOLO_LIVE = "CivvisSoloLive"
#: The repair of Civ VI's notification list, which our End Turn breaks: the Hot
#: Seat one, so in every install and not among `SOLO_FILES`.
SOLO_NOTIFICATIONS = HOTSEAT_NOTIFICATIONS
SOLO_FILES = (SOLO_SEAT, SOLO_TURNS, SOLO_MARK, SOLO_LIVE)
SOLO_AGENT = "CivvisSoloAgent{seat}"
#: What a rival's seat plays by: a Hot Seat seat's settings, in a game where
#: every CIVVIS seat is out for itself and only seat 0 is a person's.
SOLO_SETTINGS = {
    "Hotseat": True, "SoloSeat": True, "CivvisDecides": True, "HotseatFreeForAll": True,
    "HotseatHumanSeats": [0], "HotseatSeatsNeverWar": False, "HotseatFellowSeats": False,
    "HotseatSpiesSpareSeats": False, "HotseatSparesSeatFaith": False, "HotseatBuysSeatFaith": False,
    "HotseatName": None, "HotseatCover": False,
    # As in a Hot Seat game (civ6_hotseat.py `HOTSEAT_ANSWER_POLLS`,
    # `HOTSEAT_ORDER_QUEUE_MAX_TICKS`): a person is waiting for this turn.
    # The seat is ticked ten times a second, and polls every second tick.
    "CombatFramePolls": 100, "OrdersWaitPolls": 100, "OrdersFallbackPolls": 150,
    "OrderQueueMaxTicks": 45, "HotseatFastTurns": True,
}


def solo_seats(config: dict) -> list[int]:
    """The computer rivals' seats CIVVIS plays, in turn order."""
    return sorted({int(seat) for seat in config.get("SoloSeats") or []})


def solo_seat_config(config: dict, seat: int, settings: dict) -> dict:
    """One rival seat's agent settings, under a run tag of its own.

    `settings` (`SoloSettings`) is what a seat the engine plays runs with, where
    that differs from the game's own seat 0 (`civ6_solo.seat_settings`)."""
    settings = {key: value for key, value in settings.items() if key != "SoloExtraLua"}
    return {**config, **settings, **SOLO_SETTINGS, "HotseatSeats": solo_seats(config), "HotseatSeat": int(seat),
            "RunTag": hotseat_seat_tag(config.get("RunTag"), seat)}


def _solo_private(text: str) -> str:
    """Keep the unattended turn driver separate from a player's installed AI fix.

    Civ VI shares filenames, gameplay events, exposed members and strategy
    names across mods. Even an idle Workshop copy clears its own seats at
    load. Keep the agent's UI-context-local table `CivvisSolo` as is so
    every agent runs the same unmodified, fingerprinted body.
    """
    return (re.sub(r"CivvisSolo(?=[A-Z]|\.(?:lua|sql)\b)", "CivvisControlSolo", text)
            .replace("CIVVIS_ENGINE_SEAT", "CIVVIS_CONTROL_ENGINE_SEAT"))


_SOLO_BACKFILL = """INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_PLANS', OperationType, 1, -100 FROM AiOperationTypes
WHERE EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS')
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = 'CIVVIS_ENGINE_SEAT_PLANS'
                    AND existing.Item = AiOperationTypes.OperationType);
INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_WARS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'PerWarOperationTypes')
  AND Item IN (SELECT OperationType FROM AiOperationTypes)
  AND EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS')
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = 'CIVVIS_ENGINE_SEAT_WARS'
                    AND existing.Item = AiFavoredItems.Item);
"""


def solo_modinfo(text: str, seats: list[int]) -> str:
    """The modinfo with one agent context per rival seat and the turn scripts."""
    # Seat 0 is unattended too. With Quick Deals loaded last, a Firaxis
    # rival's first meeting on turn 21 waited for a player who was absent.
    text = leader_screen_load_order(text)
    names = [SOLO_MARK] + [SOLO_AGENT.format(seat=seat) for seat in seats]
    listed = "".join(f"\t\t<File>{name}.lua</File>\n" for name in (SOLO_NOTIFICATIONS, SOLO_TURNS)) + (
        f"\t\t<File>{SOLO_TURNS}.sql</File>\n\t\t<File>{SOLO_TURNS}Backfill.sql</File>\n") + "".join(
        f"\t\t<File>{name}.xml</File>\n\t\t<File>{name}.lua</File>\n" for name in names)
    contexts = "".join(f"\t\t\t<File>{name}.xml</File>\n" for name in names)
    actions = (f'\t\t<ImportFiles id="CivvisSoloNotifications">\n\t\t\t<File>{SOLO_NOTIFICATIONS}.lua</File>\n'
               f'\t\t</ImportFiles>\n\t\t<UpdateDatabase id="CivvisSoloRest">\n\t\t\t<Properties>\n'
               f'\t\t\t\t<LoadOrder>950</LoadOrder>\n\t\t\t</Properties>\n\t\t\t<File>{SOLO_TURNS}.sql</File>\n'
               f'\t\t</UpdateDatabase>\n\t\t<UpdateDatabase id="CivvisSoloBackfill">\n\t\t\t<Properties>\n'
               f'\t\t\t\t<LoadOrder>300000050</LoadOrder>\n\t\t\t</Properties>\n\t\t\t<File>{SOLO_TURNS}Backfill.sql</File>\n'
               f'\t\t</UpdateDatabase>\n\t\t<AddGameplayScripts id="CivvisSoloTurns">\n\t\t\t<File>{SOLO_TURNS}.lua</File>\n'
               f'\t\t</AddGameplayScripts>\n\t\t<AddUserInterfaces id="CivvisSoloSeats">\n'
               f'\t\t\t<Properties>\n\t\t\t\t<Context>InGame</Context>\n\t\t\t</Properties>\n'
               f'{contexts}\t\t</AddUserInterfaces>\n')
    return (text.replace("\t</Files>", _solo_private(listed) + "\t</Files>", 1)
            .replace("\t</InGameActions>", _solo_private(actions) + "\t</InGameActions>", 1))


#: What `CivvisSoloSeat.lua` holds for the planner inside the game alone. It would put a
#: desktop seat's script, which is one file with the agent, above LUA_SIZE_KNOWN_GOOD.
_BUILT_IN = re.compile(r"^-- BEGIN only for the built-in engine.*?^-- END only for the built-in engine\n", re.M | re.S)


def desktop_seat() -> str:
    """The seat adapter for a rival that the desktop app plays."""
    source, cut = _BUILT_IN.subn("", (MOD_SOURCE / f"{SOLO_SEAT}.lua").read_text(encoding="utf-8"))
    if cut != 1:
        raise ValueError(f"{SOLO_SEAT}.lua marks its built-in engine's part {cut} times")
    return source


def _write_solo(target: Path, config: dict, agent_config: dict, agent: str, settings: dict) -> None:
    """Everything a `SoloSeats` game adds; nothing at all without it."""
    seats = solo_seats(config)
    if not seats:
        return
    if config.get("Hotseat"):
        raise SystemExit("SoloSeats is a Single Player game's; a Hot Seat game has HotseatSeats")
    context = (MOD_SOURCE / f"{SOLO_MARK}.xml").read_text(encoding="utf-8")
    adapter = _solo_private(installed_lua(desktop_seat()))
    for seat in seats:
        name = _solo_private(SOLO_AGENT.format(seat=seat))
        _write_script(target / f"{name}.lua",
                      prelude(solo_seat_config(agent_config, seat, settings)) + adapter + agent)
        (target / f"{name}.xml").write_text(context, encoding="utf-8")
    own = prelude({"SoloSeats": seats, "SoloTurnSeconds": config.get("SoloTurnSeconds") or 45,
                   "SoloDiag": bool(settings.get("SoloDiag"))})
    # `civ6_solo.py --extra-lua`: a developer's own lines after both scripts.
    extra = Path(settings["SoloExtraLua"]).read_text(encoding="utf-8") if settings.get("SoloExtraLua") else ""
    live = installed_lua((MOD_SOURCE / f"{SOLO_LIVE}.lua").read_text(encoding="utf-8"))
    for name in (SOLO_TURNS, SOLO_MARK):
        script = (live if name == SOLO_MARK else "") + installed_lua((MOD_SOURCE / f"{name}.lua").read_text(encoding="utf-8"))
        _write_script(target / _solo_private(f"{name}.lua"), own + _solo_private(script + extra))
    (target / _solo_private(f"{SOLO_MARK}.xml")).write_text(context, encoding="utf-8")
    _write_script(target / f"{SOLO_NOTIFICATIONS}.lua",
                  installed_lua((MOD_SOURCE / f"{SOLO_NOTIFICATIONS}.lua").read_text(encoding="utf-8")))
    sql = (MOD_SOURCE / f"{SOLO_TURNS}.sql").read_text(encoding="utf-8")
    (target / _solo_private(f"{SOLO_TURNS}.sql")).write_text(_solo_private(sql), encoding="utf-8")
    (target / _solo_private(f"{SOLO_TURNS}Backfill.sql")).write_text(_solo_private(_SOLO_BACKFILL), encoding="utf-8")
    modinfo = target / "CivvisControl.modinfo"
    modinfo.write_text(solo_modinfo(modinfo.read_text(encoding="utf-8"), seats), encoding="utf-8")


def _person_board_lua(source: str, config: dict) -> str:
    """Only the Dev Playtesting seat gets the observer's aggregate readers.

    The human context has no agent. Share the two read-only sections with
    it at install time, without loading the controller or another seat's map.
    """
    if str(config.get("HotseatPersonName") or "").strip().lower() == "dev":
        agent = _agent_source()
        for name in ("mirror totals", "public totals"):
            marker = f"-- INSERT {name}"
            begin, end = f"-- BEGIN {name}\n", f"-- END {name}"
            if any(text.count(token) != 1 for text, token in (
                    (source, marker), (agent, begin), (agent, end))):
                raise ValueError(f"Expected one shared {name} section for Dev Playtesting")
            start = agent.index(begin) + len(begin)
            section = agent[start:agent.index(end, start)]
            if name == "public totals":
                section += "return publicEmpireStats, publicSuzerainCounts();\n"
            source = source.replace(marker, section)
    return installed_lua(source)


#: The text RHAI writes at the right end of Civ VI's top bar, on the button that
#: opens its panel ("RHAI V5"), and the languages it gives that text in
#: (`core/Other/RH_AI_Loc_Text.xml`; any other language reads the English).
RHAI_BAR_TEXT = "LOC_RH_AI_VERSION"
RHAI_BAR_LANGUAGES = ("en_US", "de_DE")


def series_title(config: dict) -> str | None:
    """`S6 G2` for Series 6 Game 2 (`civ6_hotseat.py --series 6 --game 2`), or None."""
    numbers = config.get("HotseatSeriesGame")
    return "S{} G{}".format(*(int(number) for number in numbers)) if numbers else None


def _series_title(target: Path, config: dict) -> None:
    """Say which series game this is in Civ VI's top bar.

    Operator, 2026-12-30: "for all series game lets have the title in the civ 6 game
    rather than rhai vs instead be SN GM for series n and game m. this will identify
    each game correctly." RHAI's own files stay as their author made them, which
    `rival_mods` checks: this is a later row for the same text. Its panel, a press
    of the button away, still names the mod and its release.
    """
    title = series_title(config)
    if title is None:
        return
    name = "CivvisSeriesTitle"
    manifest = target / "CivvisControl.modinfo"
    text = manifest.read_text(encoding="utf-8")
    if text.count("</InGameActions>") != 1 or text.count("</Files>") != 1:
        raise ValueError("missing CivvisControl InGameActions or files")
    # RHAI names no order for its text, so it loads at 0.
    action = (f'<UpdateText id="{name}">\n'
              '\t\t\t<Properties><LoadOrder>100000</LoadOrder></Properties>\n'
              f'\t\t\t<File>{name}.xml</File>\n\t\t</UpdateText>\n\t')
    text = text.replace("</InGameActions>", action + "</InGameActions>")
    manifest.write_text(text.replace("</Files>", f"<File>{name}.xml</File>\n\t</Files>"), encoding="utf-8")
    rows = "".join(f'\t\t<Replace Tag="{RHAI_BAR_TEXT}" Language="{language}">\n'
                   f'\t\t\t<Text>{title}</Text>\n\t\t</Replace>\n' for language in RHAI_BAR_LANGUAGES)
    (target / f"{name}.xml").write_text(
        '<?xml version="1.0" encoding="utf-8"?>\n<GameData>\n\t<LocalizedText>\n'
        f'{rows}\t</LocalizedText>\n</GameData>\n', encoding="utf-8")


def _write_mod(target: Path, config: dict) -> None:
    """Materialize a fully configured control mod into a writable directory."""
    target.mkdir(parents=True, exist_ok=True)
    config = without_unseated_row_bonuses(config)
    solo_settings = config.get("SoloSettings") or {}
    config = {key: value for key, value in config.items() if key != "SoloSettings"}
    text = prelude(config)
    # Each playable agent reports the body it was installed with. Hash the
    # canonical rendered UTF-8 body, not the per-run or per-seat prelude.
    # This identifies only the controller, not the other mod scripts or DLLs.
    agent_path = MOD_SOURCE / "CivvisControlAgent.lua"
    agent = agent_body()
    agent_config = dict(config, AgentBodySha256=hashlib.sha256(agent.encode("utf-8")).hexdigest())
    cover = hotseat_cover_wanted(config)
    see_through = hotseat_see_through_wanted(config)
    quick_deals = bool(config.get("Hotseat") and config.get("HotseatHumanSeats")
                       and config.get("HotseatSeats"))
    # Hot Seat's `--agent-cheat-level` and `--firaxis-cheat-level`, or a Single Player
    # game's `--cheat-level` and `--rival-cheat-level` (ai_bonuses.py).
    single_bonuses = bool(config.get("HandicapSinglePlayer") and not config.get("Hotseat"))
    handicap = bool((config.get("Hotseat") or single_bonuses)
                    and (config.get("HotseatAgentCheatLevels")
                         or config.get("HotseatFiraxisCheatLevels")))
    for src in sorted(MOD_SOURCE.iterdir()):
        if src.stem == HOTSEAT_HANDICAP:
            if handicap:
                if src.suffix == ".lua":
                    # `--firaxis-cheat-level`: the rows Civ VI's own AI plays, and
                    # the level their Difficulty already gives them.
                    raised = {key: config[key] for key in ("HotseatFiraxisCheatLevels",
                                                           "HotseatFiraxisBaseLevel")
                              if config.get("HotseatFiraxisCheatLevels") and key in config}
                    if single_bonuses and config.get("HandicapExact"):
                        # The automated full engine already knows its seats.
                        # Keep the recorded levels numeric for verification.
                        stock = dict.fromkeys(config.get("AiFixStockBonuses") or {}, "stock")
                        raised["HotseatFiraxisCheatLevels"] = {**stock, **raised["HotseatFiraxisCheatLevels"]}
                        raised["HandicapExact"] = True
                    _write_script(target / src.name, prelude({
                        **({"HandicapHumanDifficulty": config["HandicapHumanDifficulty"]}
                           if single_bonuses and config.get("HandicapHumanDifficulty") else {}),
                        "HotseatAgentCheatLevels": config.get("HotseatAgentCheatLevels") or {},
                        "HotseatAgentCheatNewGame": config.get("HotseatAgentCheatNewGame", False),
                        **({"HandicapSinglePlayer": True} if single_bonuses else {}),
                        **raised,
                    }) + installed_lua(src.read_text(encoding="utf-8")))
                elif single_bonuses and "0" in (config.get("HotseatAgentCheatLevels") or {}):
                    # The original controller occupies the one human row. Its AI
                    # package replaces the help (or loyalty penalty) for people.
                    # Never part of a Workshop or Hot Seat install.
                    (target / src.name).write_text(src.read_text(encoding="utf-8") + """
DELETE FROM TraitModifiers WHERE TraitType = 'TRAIT_LEADER_MAJOR_CIV' AND ModifierId IN (
    'LOW_DIFFICULTY_COMBAT_SCALING', 'LOW_DIFFICULTY_UNIT_XP_SCALING', 'BARBARIAN_CAMP_GOLD_SCALING',
    'LOW_DIFFICULTY_HUMAN_MARTIAL_LAW', 'HIGH_DIFFICULTY_HUMAN_MARTIAL_LAW');
""", encoding="utf-8")
                else:
                    shutil.copy2(src, target / src.name)
        elif src.stem in (QUICK_DEALS_COMPAT, QUICK_DEALS_TERMS):
            if quick_deals:
                source = installed_lua(src.read_text(encoding="utf-8"))
                _write_script(target / src.name, (text if src.stem == QUICK_DEALS_COMPAT else "") + source)
        elif src.stem == FRONT_LOBBY:
            # Never a file of its own: `front_menu` appends it to the menu script.
            continue
        elif src.stem in SOLO_FILES:
            # Only a `SoloSeats` game carries them (`_write_solo`).
            continue
        elif src.stem in (HOTSEAT_OBSERVER, HOTSEAT_VIEW):
            # In no install but a see-through game's. Neither reads settings.
            if see_through:
                shutil.copy2(src, target / src.name)
        elif src.stem == HOTSEAT_WATCH:
            # In no install but a `--watch` game's.
            if not hotseat_watch_wanted(config):
                continue
            if src.suffix == ".lua":
                _write_script(target / src.name, text + installed_lua(src.read_text(encoding="utf-8")))
            else:
                shutil.copy2(src, target / src.name)
        elif src.stem == HOTSEAT_PERSON_BOARD:
            # In no install but a `--person-board` game's.
            if not hotseat_person_board_wanted(config):
                continue
            if src.suffix == ".lua":
                _write_script(target / src.name, text + _person_board_lua(src.read_text(encoding="utf-8"), config))
            else:
                shutil.copy2(src, target / src.name)
        elif src.stem == HOTSEAT_COVER:
            # Only a game a person plays carries it; every other install is
            # exactly what it was before the cover existed.
            if not cover:
                continue
            if src.suffix == ".lua":
                _write_script(target / src.name, text + installed_lua(src.read_text(encoding="utf-8")))
            else:
                shutil.copy2(src, target / src.name)
        elif src == agent_path:
            _write_script(target / src.name, prelude(agent_config) + agent)
        elif src.name in SCRIPTS:
            _write_script(target / src.name, text + installed_lua(src.read_text(encoding="utf-8")))
        elif src.name == "CivvisControlConfig.xml":
            # The setup defaults are applied through the one FrontEnd hook shipped
            # content actually uses (`UpdateDatabase`). This seed branch is only
            # for an explicit diagnostic probe: a literal 0 reads as unset, so
            # omit both rows unless the probe supplied a positive request.
            seed = int(config.get("MapSeed") or 0)
            text_xml = _frontend_defaults_xml(src.read_text(encoding="utf-8"), config)
            if seed > 0:
                text_xml = text_xml.replace("CIVVIS_SEED", str(seed))
            else:
                # No seed asked for: drop the two seed updates rather than write a
                # placeholder the database would reject.
                text_xml = re.sub(
                    r"\t\t<Update>\s*<Where ParameterId=\"(?:Map|Game)RandomSeed\"/>.*?</Update>\n",
                    "", text_xml, flags=re.S)
            (target / src.name).write_text(text_xml, encoding="utf-8")
        else:
            shutil.copy2(src, target / src.name)
    _write_solo(target, config, agent_config, agent, solo_settings)
    if single_bonuses and handicap:
        modinfo = target / "CivvisControl.modinfo"
        modinfo.write_text(handicap_modinfo(modinfo.read_text(encoding="utf-8")), encoding="utf-8")
        if config.get("HandicapExact"):
            # Same order as the item. Clone the active modifiers before
            # removing the shared opening from the major leader trait.
            source = MOD_SOURCE.parent / "rivals" / "CivvisOpening.sql"
            _bench_database(target, "InGameActions", "CivvisOpening", 100001, source.read_text(encoding="utf-8"))
    seats = hotseat_agent_seats(config)
    if config.get("RequireHarness") and not (seats and config.get("HarnessRun")):
        # Its gate (`CivvisHarness`) is a hotseat seat's, keyed on the run.
        raise SystemExit("RequireHarness is a hotseat install: it needs HotseatSeats and HarnessRun")
    if seats:
        context = (MOD_SOURCE / "CivvisControlAgent.xml").read_text(encoding="utf-8")
        for seat in seats:
            name = HOTSEAT_AGENT.format(seat=seat)
            _write_script(target / f"{name}.lua",
                          prelude(hotseat_seat_config(agent_config, seat)) + agent)
            (target / f"{name}.xml").write_text(context, encoding="utf-8")
        modinfo = target / "CivvisControl.modinfo"
        sukritact_external = False
        if person_facing(config):
            try:
                manual_mods = player_mods.manual_installed_mod_ids(target.parent)
            except OSError:
                manual_mods = set()
            external_mods = player_mods.subscribed_workshop_mod_ids() | manual_mods
            sukritact_external = SUKRITACT_MOD_ID.upper() in external_mods
        city_banner_high_order = not (see_through and sukritact_external)
        text = hotseat_modinfo((MOD_SOURCE / "CivvisControl.modinfo").read_text(encoding="utf-8"), seats,
                               cover=cover, see_through=see_through,
                               watch=hotseat_watch_wanted(config), handicap=handicap,
                               person_board=hotseat_person_board_wanted(config),
                               city_banner_high_order=city_banner_high_order)
        if sukritact_external:
            # Hotseat never opens WonderBuiltPopup (WonderBuiltPopup.lua:206),
            # while Sukritact's Workshop/manual install leaves Suk_WonderBuiltPopup.lua
            # out of VFS ImportFiles. Dropping LoadOrder 100000 here lets Sukritact's
            # Wonder audio fix stay active in the player's non-Hotseat SP games.
            text = re.sub(
                r'(<ReplaceUIScript id="CivvisControlAutoCloseWonderBuilt">.*?)'
                r'\n\t\t\t\t<LoadOrder>100000</LoadOrder>',
                r'\1', text, count=1, flags=re.S)
        if quick_deals:
            text = hotseat_quick_deals_modinfo(text)
        if config.get("RequireHarness"):
            scripts = front_scripts(config)
            text = person_facing_modinfo(text, front_lobby=bool(scripts),
                                         files=tuple(scripts) or (FRONT_MENU,))
            for name, script in scripts.items():
                (target / name).write_bytes(script)
        modinfo.write_text(text, encoding="utf-8")
        _series_title(target, config)
        if config.get("League") and config.get("VictoriesOff"):
            _bench_database(target, "FrontEndActions", "CivvisLeagueVictories", 100000,
                            cpl.victories_off_sql(config["VictoriesOff"]))
    else:
        # A lone CIVVIS seat also answers leaders on their turns. In the
        # dRome lab game Quick Deals took DiplomacyActionView at order 99999
        # and the first visitor waited forever on turn 16. Solo seats
        # already set this order in solo_modinfo above.
        if (config.get("Play") and config.get("CivvisDecides")
                and not config.get("Hotseat") and not solo_seats(config)):
            modinfo = target / "CivvisControl.modinfo"
            modinfo.write_text(leader_screen_load_order(modinfo.read_text(encoding="utf-8")), encoding="utf-8")
        _bench_lineup(target, config)
        _bench_votes(target, config)
        _item_bonuses(target, config)
    # Kept beside the scripts so the active settings are readable in the
    # install without reading a whole script.
    # ⚠⚠ THE RUN TAG IN THIS FILE IS THE GAME LOCK'S IDENTITY. `gamelock.foreign_run`
    # reads it and, if the game is up and the tag is not the caller's, reports
    # "another run holds the game" — which the climb loop counts as a spent ATTEMPT.
    # A throwaway install (a probe, a syntax check) that writes a made-up tag and
    # leaves Civ 6 running therefore locks out every subsequent run: it burned all
    # four attempts twice in a row with RunTag 'probe'. None is treated as "not
    # foreign", so an install with no real run behind it must not invent one.
    if not config.get("RunTag"):
        config = dict(config, RunTag=None)
    (target / "config.json").write_text(json.dumps(config, indent=2, sort_keys=True), encoding="utf-8")


#: What a Finder that never answers almost always is. Said in the error because
#: the unattended run cannot see the screen and the person reading the ledger can.
FINDER_SILENT = ("Finder did not answer within {seconds:g} s; a macOS consent "
                 "prompt is probably waiting unanswered on this Mac's screen")

#: The one remedy measured for a refused bundle write. Live 2026-12-11 a
#: Terminal that was refused both ways for five launches wrote normally, with
#: no other change, once it had been quit and reopened.
BUNDLE_WRITE_HELP = ("Allow the app hosting this run (Terminal) under System "
                     "Settings > Privacy & Security > App Management and "
                     "Automation > Finder, then quit and reopen it")


def _finder(script: str, timeout: float, failed: str) -> None:
    """Run one Finder script; a refusal OR a Finder that never answers raises.

    `subprocess.TimeoutExpired` carries the whole script in its message, so a
    timeout used to reach the ladder as two hundred characters of path and
    AppleScript with the reason cut off the end (live 2026-12-11, five rows
    ending "directly or th").
    """
    try:
        result = subprocess.run(
            ["osascript", "-e", script], capture_output=True, text=True, timeout=timeout,
        )
    except subprocess.TimeoutExpired as silent:
        raise PermissionError(
            f"{failed}: {FINDER_SILENT.format(seconds=timeout)}") from silent
    if result.returncode:
        detail = " ".join((result.stderr or result.stdout).split())
        raise PermissionError(f"{failed}: {detail}")


def _finder_replace(source: Path, target: Path) -> None:
    """Replace the protected DLC copy through Finder when TCC blocks shell I/O."""
    script = f'''tell application "Finder"
    set sourceFolder to POSIX file {json.dumps(str(source))} as alias
    set dlcFolder to POSIX file {json.dumps(str(target.parent))} as alias
    if exists folder {json.dumps(target.name)} of dlcFolder then
        delete folder {json.dumps(target.name)} of dlcFolder
    end if
    try
        set targetFolder to make new folder at dlcFolder with properties {{name:{json.dumps(target.name)}}}
    on error number -15267
        -- "An item with the same name already exists": a folder made on disk a
        -- moment ago that Finder's `exists` above had not noticed yet.
        set targetFolder to folder {json.dumps(target.name)} of dlcFolder
    end try
    repeat with sourceItem in (get every item of sourceFolder)
        duplicate sourceItem to targetFolder
    end repeat
end tell'''
    _finder(script, 60, f"Finder could not install {target.name}")


def _finder_delete(path: Path) -> None:
    script = f'''tell application "Finder"
    set targetItem to POSIX file {json.dumps(str(path))} as alias
    delete targetItem
end tell'''
    _finder(script, 30, f"Finder could not remove {path}")


def _finder_put_file(source: Path, target: Path) -> None:
    """Land one staged file at `target` through Finder when direct writes 403.

    The duplicate keeps the SOURCE's name, so the caller stages the file under
    exactly `target.name`. Delete-then-duplicate rather than a replacing copy:
    Finder's `duplicate ... with replacing` raises its own confirmation sheet
    on some macOS builds, and a sheet nobody answers is this project's oldest
    failure mode.
    """
    script = f'''tell application "Finder"
    if exists (POSIX file {json.dumps(str(target))}) then
        delete (POSIX file {json.dumps(str(target))} as alias)
    end if
    duplicate (POSIX file {json.dumps(str(source))} as alias) to (POSIX file {json.dumps(str(target.parent))} as alias)
end tell'''
    _finder(script, 30, f"Finder could not write {target}")


def clear_run_tag() -> bool:
    """Blank the installed config's RunTag; True if a tag was actually cleared.

    A tag with no game behind it describes nothing, and `gamelock.foreign_run`
    refuses the NEXT attempt over it — so the climb clears it at teardown. The
    climb used to rewrite config.json in place, which fails on hosts where the
    game's TCC rule lets Finder into the bundle and refuses Terminal
    ("Operation not permitted", measured at the end of both 2026-08-07 games).
    Owned here, beside install(), so the write path and its Finder fallback
    cannot drift apart from the module that writes this file everywhere else.
    """
    config = install_dir() / "config.json"
    if not config.is_file():
        return False
    data = json.loads(config.read_text(encoding="utf-8"))
    if data.get("RunTag") is None:
        return False
    data["RunTag"] = None
    text = json.dumps(data, indent=2, sort_keys=True)
    try:
        config.write_text(text, encoding="utf-8")
    except PermissionError:
        if not _use_finder():
            raise
        staging = Path(tempfile.mkdtemp(prefix="civvis-tagclear-"))
        try:
            staged = staging / config.name
            staged.write_text(text, encoding="utf-8")
            _finder_put_file(staged, config)
        finally:
            shutil.rmtree(staging, ignore_errors=True)
    return True


def _drop_mod_index() -> None:
    mod_db = env.user_dir() / "Mods.sqlite"
    try:
        if mod_db.exists():
            mod_db.unlink()
    except PermissionError:
        if not _use_finder():
            raise
        _finder_delete(mod_db)


def _drop_empty(target: Path) -> None:
    """Take `target` away again if it is a folder with nothing in it.

    Under macOS App Management a refused program may still CREATE the folder
    inside the game's bundle and is then refused its first file (live
    2026-12-01, CIVVIS.app opened from Finder with the permission off). The
    empty folder left behind read as an installed mod, and made the Finder
    fallback fail on "An item with the same name already exists" (-15267).
    """
    try:
        if target.is_dir() and not any(target.iterdir()):
            target.rmdir()
    except OSError:
        pass


def mod_present(target: Path | None = None) -> bool:
    """Whether the mod is installed: its .modinfo, not merely its folder."""
    target = install_dir() if target is None else target
    return (target / "CivvisControl.modinfo").is_file()


def linked(path: Path) -> bool:
    """Include Windows directory junctions, even in an older source checkout."""
    if path.is_symlink():
        return True
    if hasattr(path, "is_junction"):
        return path.is_junction()
    return (os.name == "nt" and path.exists()
            and path.lstat().st_reparse_tag == stat.IO_REPARSE_TAG_MOUNT_POINT)


def clear_readonly(path: Path) -> bool:
    """OneDrive can mark even an empty folder read-only (Windows, 2026-12-25).
    Clear that bit only on the entry Windows refused to remove. A link, junction
    or hard-linked file can lead to a player's files outside this mod."""
    if not env.on_windows() or linked(path):
        return False
    info = path.lstat()
    if info.st_mode & stat.S_IWRITE or (stat.S_ISREG(info.st_mode) and info.st_nlink > 1):
        return False
    path.chmod(info.st_mode | stat.S_IWRITE)
    return True


def _retry_readonly(operation, name, error) -> None:
    """Retry just the failed deletion. A scan or access error must still be reported."""
    if (not isinstance(error, PermissionError) or operation not in (os.unlink, os.rmdir)
            or not clear_readonly(Path(name))):
        raise error
    operation(name)


def _remove_tree(path: Path) -> None:
    if linked(path):
        raise OSError(f"Cannot remove a linked mod folder: {path}")
    if not env.on_windows():
        shutil.rmtree(path)
    elif sys.version_info >= (3, 12):
        shutil.rmtree(path, onexc=_retry_readonly)
    else:
        shutil.rmtree(path, onerror=lambda op, name, exc: _retry_readonly(op, name, exc[1]))


def _remove(path: Path) -> None:
    try:
        _remove_tree(path)
    except PermissionError:
        if not _use_finder():
            raise
        _finder_delete(path)


def install(config: dict, *, drop_index: bool = True) -> Path:
    """Write the mod for `config`; `drop_index=False` while Civ VI is running.

    A restart in place (`restart_handoff`) loads the rewritten scripts into the
    game that is already up, whose modding database is open and already lists
    every file; the index matters only to the next launch's scan, and a later
    install with the default drops it before that launch.

    A copy left at the other location (an older build's install, a different
    kind of run) is removed first; when it cannot be, this raises rather than
    leave the game two mods with one id.
    """
    target = install_dir(config)
    rivals = rival_mods.parse_opponents(config.get("RivalMods"))
    if config.get("League") and person_facing(config):
        raise SystemExit("League is for an unattended table's install, not a game a person plays")
    if rivals and person_facing(config):
        raise SystemExit("RivalMods is for an unattended run's install, not a game a person plays")
    # Our own mod is built or subscribed, not fetched: `own` below installs it.
    rivals = [name for name in rivals if name not in (rival_mods.OWN_NAME, rival_mods.TRIAL_NAME)]
    trial = "levers" if config.get("AiFixLevers") else bool(config.get("AiFixTrial"))
    own = bool(config.get("AiFixSeats")) and not trial
    if (own or trial) and person_facing(config):
        raise SystemExit("AiFixSeats is for a strength test, not a game a person plays")
    if own:
        folder = _existing_ai_fix(target)
        own = folder is None
        if folder and (key := _item_bonus_key(config)) and _needs_bonus_files(folder, key):
            config = dict(config, AiFixLegacyBonuses=True)
            print("[bonuses] AI fix version 8: supplying the bonus files for this controller game")
        elif "AiFixLegacyBonuses" in config:
            config = dict(config)
            del config["AiFixLegacyBonuses"]
    companion = player_mods.parse_names(config.get("PlayerMods"))
    if companion and not person_facing(config):
        raise SystemExit("PlayerMods is for a person-facing Hot Seat game, not an unattended run")
    for other in _copies(target)[1:]:
        if other.is_dir():
            _remove(other)
            if _indexed_by_mtime(other):
                _drop_mod_index()
    try:
        _write_mod(target, config)
    except PermissionError as direct_error:
        _drop_empty(target)
        if env.on_windows():
            win_fallback = windows_user_install_dir() if person_facing(config) else None
            if win_fallback is not None and win_fallback != target:
                if mod_present(target):
                    raise PermissionError(
                        f"an existing {MOD_NAME} copy in {target} could not be replaced without "
                        "administrator rights; remove it once (Run as administrator) to avoid "
                        f"duplicate mods with {win_fallback}"
                    ) from direct_error
                try:
                    _write_mod(win_fallback, config)
                    target = win_fallback
                except PermissionError as fallback_error:
                    _drop_empty(win_fallback)
                    raise PermissionError(
                        f"Windows refused writes to both {target} and user Mods fallback "
                        f"{win_fallback} ({fallback_error}). Allow CIVVIS through Controlled "
                        "Folder Access or run CIVVIS as administrator."
                    ) from direct_error
            else:
                raise PermissionError(
                    f"Windows refused writes to {target} ({direct_error}). Run CIVVIS as "
                    "administrator or move your Steam library outside Program Files (x86)."
                ) from direct_error
        elif _use_finder():
            # The Steam application tree can be under a macOS privacy rule that
            # grants Finder access while denying a child of Terminal. Build first in
            # /tmp, then have Finder replace only this mod's directory.
            staging = Path(tempfile.mkdtemp(prefix="civvis-control-"))
            try:
                _write_mod(staging, config)
                _finder_replace(staging, target)
            except Exception as fallback_error:
                _drop_empty(target)
                # One line, the reason first and the long path last: the ladder
                # keeps the first two hundred characters of a blocked launch.
                reason = " ".join(str(fallback_error).split())
                raise PermissionError(
                    f"cannot install the control mod directly or through Finder: "
                    f"{reason}. {BUNDLE_WRITE_HELP}. Target: {target}"
                ) from direct_error
            finally:
                shutil.rmtree(staging, ignore_errors=True)
        else:
            raise
    rivals_reindex = sync_rival_mods(target, rivals, own, trial)
    companion_reindex = sync_player_mods(target, companion)
    league_reindex = sync_league_mods(target, bool(config.get("League")))
    if drop_index and (_indexed_by_mtime(target) or rivals_reindex or companion_reindex or league_reindex):
        _drop_mod_index()
    return target


def _replace_dir(source: Path, target: Path) -> None:
    """Replace `target` with a copy of `source`, falling back to Finder on
    macOS `PermissionError` when operating inside `Civ6.app/Contents/Assets/DLC`."""
    try:
        if target.exists():
            _remove_tree(target)
        shutil.copytree(source, target)
    except PermissionError:
        if not _use_finder():
            raise
        _finder_replace(source, target)


def sync_player_mods(target: Path, names: list[str]) -> bool:
    """The player companion mods (`player_mods.py`) beside `target`: `names`
    (only for person-facing games; unattended runs always clear them)."""
    reindex = False
    for place in _copies(target):
        if place == target and names:
            changed, _installed, _subscribed = player_mods.sync(
                place.parent, names, remove_dir=_remove, replace_dir=_replace_dir)
        else:
            changed = player_mods.uninstall(place.parent, remove_dir=_remove)
        reindex = reindex or (changed and _indexed_by_mtime(place))
    return reindex


def sync_rival_mods(target: Path, names: list[str], own: bool = False,
                    trial: "bool | str" = False) -> bool:
    """The rival AI mods (`rival_mods.py`) beside `target`: exactly `names`.

    A copy sits beside CIVVIS Control with `EnabledByDefault`, so it is in every
    game the next launch hosts; beside the other location (`_copies`) there is
    none, or a person's game would inherit an unattended run's opponent. True
    when a folder the game indexes by mtime changed, so the index must go.
    """
    reindex = False
    for place in _copies(target):
        changed = rival_mods.sync(place.parent, names if place == target else [],
                                  own and place == target, trial if place == target else False,
                                  remove_dir=_remove, replace_dir=_replace_dir)
        reindex = reindex or (changed and _indexed_by_mtime(place))
    return reindex


def sync_league_mods(target: Path, wanted: bool) -> bool:
    """The CPL league's mods (`cpl.HOTSEAT_MODS`) beside `target` when the table
    is a league one, and beside no copy otherwise: they change the rules."""
    reindex = False
    for place in _copies(target):
        changed = cpl.sync(place.parent, wanted and place == target,
                           remove_dir=_remove, replace_dir=_replace_dir)
        reindex = reindex or (changed and _indexed_by_mtime(place))
    return reindex


def uninstall() -> bool:
    """Remove the mod wherever it is; False when it was nowhere.

    Every rival AI mod copy and player companion mod copy goes with it: one
    left behind would play the next game, whoever starts it.
    """
    removed = False
    for target in _copies(install_dir()):
        if (rival_mods.sync(target.parent, [], remove_dir=_remove, replace_dir=_replace_dir)
                and _indexed_by_mtime(target)):
            _drop_mod_index()
        if cpl.sync(target.parent, False, remove_dir=_remove) and _indexed_by_mtime(target):
            _drop_mod_index()
        if player_mods.uninstall(target.parent, remove_dir=_remove):
            if _indexed_by_mtime(target):
                _drop_mod_index()
            removed = True
        if not target.is_dir():
            continue
        _remove(target)
        if _indexed_by_mtime(target):
            _drop_mod_index()
        removed = True
    return removed


def installed_config() -> dict | None:
    path = install_dir() / "config.json"
    if not path.is_file():
        return None
    return json.loads(path.read_text(encoding="utf-8"))


# ------------------------------------------------------- the seal we break
#
# Installing this mod invalidates the game bundle's sealed resource manifest,
# and until now nothing in the harness said so. Measured on macOS 26.5.1 with
# Civ 6 1.0.12.54 (issue #1342): after `install()`, `codesign -v` reports "a
# sealed resource is missing or invalid" and names one `file added:` line per
# file written; after `uninstall()` it reports "valid on disk" and "satisfies
# its Designated Requirement" again.
#
# ⚠ THE BROKEN SEAL IS NOT, BY ITSELF, WHAT REFUSES THE GAME, and conflating
# the two sends the operator to the wrong repair. A host with a fresh trust
# record launches and plays with the seal broken; a host with a poisoned trust
# record is refused by Gatekeeper even with the signature VALID and the mod
# removed (measured both ways, `docs/CIV6_COMPUTER_CONTROL.md`). So this
# reports the seal as a fact with an author attached, rather than as a health
# bit -- "we did this, and `--uninstall` undoes it" is a different situation
# from "something else did this", and only the second needs a human.
#
# ⚠⚠ RELOCATING THE MOD: ONE FOLDER WORKS, TWO DO NOT. This note used to say
# no user `Mods` directory is scanned on this build, on the evidence of two
# folders: the legacy root's `~/Library/Application Support/Sid Meier's
# Civilization VI/Mods` (a third-party mod sat there for months and appears
# nowhere in the scan index) and the live options directory
# (`civ6_env.user_dir()`), which has no `Mods` folder. Both are still true,
# re-measured 2026-12-04: a mod in either is never discovered and NOTHING LOGS
# WHY -- the run reports "CIVVIS decided nothing", four layers from the cause.
#
# The third folder was never tried: the documents directory's, beside the
# game's own `Saves` and `HallofFame.sqlite`, which the game made itself
# (`civ6_env.scanned_user_mods_dir`). The scan index says it is read:
# `select Path from ScannedFiles where Path not like '../../../%'` now returns
# the mod placed there (and every Workshop subscription, which the old query
# predates). A person's game installs there (`install_dir(config)`): nothing
# in the signed bundle is touched, so there is no seal to break and no App
# Management permission to ask a player for. An unattended run still installs
# into the bundle, as measured for months; moving it is a separate decision.
#
# Re-signing is unavailable: `_CodeSignature/` is not writable without
# App Management permission, and `codesign --force --deep --sign -` fails with
# an internal error on `Civ6_Exe_Child` (`docs/CIV6_COMPUTER_CONTROL.md`,
# issue #1342).


def bundle_dir() -> Path | None:
    """The signed application bundle the mod is installed inside, if any.

    Walked up from ``install_dir()`` rather than rebuilt from ``civ6_env``, so
    the bundle this reports and the bundle ``install()`` actually breaks cannot
    drift apart -- the failure mode where two checks quietly disagree about a
    path is the one this project has already paid for twice. ``None`` means the
    mod is not inside a bundle at all, which is also the answer to "does
    installing still break a signature?".
    """
    for parent in _bundled_dir().parents:
        if parent.suffix == ".app":
            return parent
    return None


def _bundled_dir() -> Path:
    """The install's own location, wherever the mod is now.

    The seal is the bundle's: asked while a person's game has the mod in the
    user folder, the bundle is still the thing to verify (and verifies valid,
    which is the point of that folder).
    """
    return install_dir({})


def seal_breakers(output: str, mod_dir: Path) -> tuple[list[str], list[str]]:
    """Split ``codesign``'s complaint into this mod's files and everything else.

    ``codesign -v --verbose=2`` names each offending path on its own line::

        …/Civ6.app: a sealed resource is missing or invalid
        file added: …/Civ6.app/Contents/Assets/DLC/CivvisControl/config.json
        file modified: …/Civ6.app/Contents/Resources/something-else

    A line names a file when the text after its first ``": "`` is an absolute
    path; the leading summary line is the other way round (a path, then a
    sentence), which is what distinguishes them without matching on the exact
    verdict words -- ``added``, ``modified`` and ``missing`` all appear, and a
    future macOS is free to add another.

    Returns ``(ours, foreign)``. ``ours`` is reversible by ``--uninstall``;
    anything in ``foreign`` is not, and is the only half worth waking a human
    over.
    """
    ours: list[str] = []
    foreign: list[str] = []
    root = str(mod_dir)
    parent = str(mod_dir.parent)
    managed_prefixes = (
        f"{parent}/{player_mods.INSTALLED_PREFIX}",
        f"{parent}/{rival_mods.INSTALLED_PREFIX}",
    )
    for line in output.splitlines():
        _, sep, rest = line.partition(": ")
        if not sep or not rest.startswith("/"):
            continue
        is_ours = (
            rest == root
            or rest.startswith(root + "/")
            or rest.startswith(managed_prefixes)
        )
        (ours if is_ours else foreign).append(rest)
    return ours, foreign


def signature_report() -> dict:
    """Whether the bundle is still sealed, and whose files broke it.

    Keys: ``bundle`` (path or None), ``state`` (``valid``/``broken``/
    ``unknown``/``no-bundle``), ``ours``, ``foreign``, ``detail``.
    """
    bundle = bundle_dir()
    if bundle is None:
        return {"bundle": None, "state": "no-bundle", "ours": [], "foreign": [],
                "detail": "the mod does not install inside an application bundle"}
    try:
        done = subprocess.run(
            ["codesign", "-v", "--verbose=2", str(bundle)],
            capture_output=True, text=True, timeout=120,
        )
    except (OSError, subprocess.SubprocessError) as error:
        return {"bundle": str(bundle), "state": "unknown", "ours": [], "foreign": [],
                "detail": f"could not run codesign: {error}"}
    # codesign writes its verdict AND its file list to stderr.
    output = (done.stderr or "") + (done.stdout or "")
    if done.returncode == 0:
        return {"bundle": str(bundle), "state": "valid", "ours": [], "foreign": [],
                "detail": "valid on disk"}
    ours, foreign = seal_breakers(output, _bundled_dir())
    detail = next(
        (ln.split(": ", 1)[1] for ln in output.splitlines()
         if ": " in ln and not ln.split(": ", 1)[1].startswith("/")),
        f"codesign exited {done.returncode}",
    )
    return {"bundle": str(bundle), "state": "broken", "ours": ours,
            "foreign": foreign, "detail": detail}


if __name__ == "__main__":
    import argparse

    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    ap.add_argument("--uninstall", action="store_true")
    ap.add_argument("--status", action="store_true")
    ap.add_argument("--config", help="JSON file of settings to bake in")
    args = ap.parse_args()

    def print_signature() -> None:
        """Say what the install or teardown just did to the bundle's seal."""
        seal = signature_report()
        print(f"signature   : {seal['state']} — {seal['detail']}")
        if seal["ours"]:
            print(f"              {len(seal['ours'])} file(s) added by this mod; "
                  f"--uninstall restores the seal")
        for path in seal["foreign"]:
            # Not ours, so not ours to fix — and teardown will not touch it.
            print(f"              NOT this mod: {path}")

    if args.uninstall:
        print("removed" if uninstall() else "not installed")
        print_signature()
    elif args.config:
        target = install(json.loads(Path(args.config).read_text(encoding="utf-8")))
        print(f"installed -> {target}")
        print_signature()
    if args.status:
        target = install_dir()
        print(f"install dir : {target}  ({'present' if target.is_dir() else 'absent'})")
        user = user_install_dir()
        if user is not None and user != target:
            print(f"              a person's game installs at {user}")
        print_signature()
        cfg = installed_config()
        if cfg:
            for key in sorted(cfg):
                print(f"  {key:<20} {cfg[key]!r}")
