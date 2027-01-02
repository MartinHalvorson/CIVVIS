"""Build the CIVVIS AI fix item. Only Civ VI data and scripts ship.

The Steam build includes the verified decision planner. The benchmark and
fallback scripts can also be assembled without compiling that planner."""

from __future__ import annotations

import hashlib
import json
import os
import re
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from civ6_control import install, solo
from . import levers, priorities  # noqa: F401 (levers: read as rivals.levers)

SOURCE = Path(__file__).resolve().parent
DATA = SOURCE.parents[2] / "data"
MANIFEST = "CivvisRivals.modinfo"
MOD_ID = "68ba6efa-9e24-4568-8a44-08180ed9d7e2"
PUBLIC_ITEM = "3859997201"
#: A build under test, on this computer only. Never uploaded: it has no item.
TRIAL_ID = "c1a5f0d2-7b3e-4e7a-9c64-2f1d8a90be57"
#: What players see. The files, the mod ID and the saved properties keep the
#: `Rivals` spelling so subscriptions and saves from earlier versions still work.
NAME = "CIVVIS AI fix"
PUBLIC_DESCRIPTION = (SOURCE / "Workshop.txt").read_text(encoding="utf-8").strip()
SPECIALISTS = ("holy", "tourist", "moonshot", "siege", "swing")
OUTCOMES = {"religious": "holy", "culture": "tourist", "science": "moonshot",
            "domination": "siege", "diplomatic": "swing"}
TABLES = ("continents6", "continents6_no_diplo", "continents6_no_diplo_religion",
          "pangaea2", "pangaea2_no_religion", "continents6_culture", "continents6_science",
          "continents6_religion", "continents6_domination", "continents6_diplomacy")
DESCRIPTION = """CIVVIS AI fix keeps normal Civ VI rules (no modded units, civs, or balance changes) and replaces Civ VI's built-in computer opponents in Single Player with a full custom AI engine built across millions of simulated games and proven beating Lv 8 Deity with zero AI bonuses at civvis.ai.

Unlike ordinary AI mods that only nudge Firaxis priority weights, CIVVIS replaces the Single Player AI brain itself — choosing research, civics, cities, districts, fair trade deals (with Quick Deals support and no exploitative free gifts), diplomacy, and individual unit moves. Every AI opponent plays under full fog of war and obeys every Civ VI rule checked by the game itself. It is a fast, deterministic game AI (not an LLM — no API key or internet needed) running 100% offline inside Civ VI on Windows, macOS, and Linux / Steam Deck with no external app required, and never modifies base game files.

Quick start: Subscribe to CIVVIS AI fix, launch Civ VI, and open Single Player → Create Game. Leave Choose AI on CIVVIS - civvis.ai lineup, choose your difficulty, and start with Computer opponents. After the first computer turn, open Reports → Global (top-right toolbar) and look for CIVVIS active (shows CIVVIS ready on turn 1; Connected appears in Hot Seat or network play).

Control AI bonuses separately in Advanced Setup → CIVVIS bonuses: keep Match game difficulty (default), pick Lv 4 (Prince) - No bonuses for pure fair strategy with zero AI cheats (great for your first game, even if you usually beat Emperor–Deity), or scale up independently through Lv 8 (Deity) and Lv 9–10.

Choose AI options: CIVVIS - civvis.ai lineup (default top-rated mix), CIVVIS - Mixed AI Strategies (different victory goals), CIVVIS + Firaxis (compare CIVVIS and stock AI head-to-head), Firaxis (original AI) to turn CIVVIS off for a game, or lock every opponent to one strategy: MoonshotFactory (Science), CultureShock (Culture), LeapOfFaith (Religion), SiegeTheDay (Domination), SwingVote (Diplomacy), HammerTime (Industry first), RunUpTheScore (Score), JackOfAllTrades or ForwardSettle (Adaptive).

In-game tools & what to expect: Hover any met leader's portrait to see their strategy and bonus tier (Show CIVVIS strategies is on by default), or press Escape / open Reports → Global → CIVVIS active for victory pace and Your Elo (an offline estimate of how strongly you are playing). Built-in victory warnings also alert you when an opponent nears a Religious, Science, or Diplomatic victory — click an alert to jump straight to the decisive city or seen capital. Opponents almost always finish turns without map flicker or opponent unit sounds while you pan or zoom around your empire, inspect a city, or select a unit. On large maps or for an even quieter wait, try Faster CIVVIS turns and/or Hide HUD between turns in Advanced Setup. CIVVIS competition tactics is on by default for competitive Civ VI economic and military rules (uncheck for baseline civvis.ai simulator settings).

Compatibility: Standard Rules, Rise and Fall, and Gathering Storm on Windows, macOS, and Linux / Steam Deck. Disable other AI overhauls (RomanHoliday's AI Rework / RHAI, Real Strategy, AI+) and keep CIVVIS AI fix enabled when loading saves. In Hot Seat and experimental network play, CIVVIS sets strategic priorities and bonuses while Civ VI moves units (the host opts in under Choose AI and everyone needs the same version)."""


def measured() -> dict:
    """How strong each opening was in a lobby (`ratings`), and the middle half
    of the turns its victories came at, in Online turns (`windows`).

    A file of its own since 2026-12-25. Both were read from the published
    `data/strategy_elo_*` tables, where an agent stood for the one victory it
    plays for. By then SiegeTheDay, LeapOfFaith and MoonshotMaven left theirs
    for Culture partway through many games, so the next rating of those agents
    was no longer the rating of an opening."""
    return json.loads((SOURCE / "measured.json").read_text(encoding="utf-8"))


def ratings() -> dict:
    return measured()["ratings"]


def windows() -> dict:
    return measured()["windows"]


def build_id(payload: dict[str, str]) -> str:
    """Twelve hex digits over the item's files, less the stamp itself."""
    digest = hashlib.sha256()
    for name in sorted(payload):
        text = payload[name]
        if name == "CivvisRivals.lua" and text.startswith('local build = "'):
            text = text.split("\n", 1)[1]
        digest.update(name.encode() + b"\0" + text.encode("utf-8") + b"\0")
    return digest.hexdigest()[:12]


def site_ranks() -> list[str]:
    """Every deployed handle, in the same order as the watched table."""
    from strategy_roster import ranked

    ratings = json.loads((DATA / "strategy_elo.json").read_text(encoding="utf-8"))["ratings"]
    return ranked(ratings)


def own_ai(version: str = "") -> dict[str, str]:
    """The item's own AI, which needs no app, with the SQL condition IDs and Lua in lockstep."""
    def source(name):
        return (SOURCE / name).read_text(encoding="utf-8")

    pace = "local windows = " + install.lua_value(windows()) + "\n" + source("Pace.lua")
    game = "\n".join([
        pace,
        "local ratings = " + install.lua_value(ratings()),
        "local conditions = " + install.lua_value(list(priorities.PRIORITIES)),
        "local siteRanks = " + install.lua_value(site_ranks()), source("Site.lua"),
        source("Plan.lua"), source("Observe.lua"), source("Research.lua"), source("Civics.lua"),
        source("Coalition.lua"), source("Focus.lua"), source("Work.lua"), source("CivvisRivals.lua"),
    ])
    payload = {
        MANIFEST: source(MANIFEST),
        "CivvisSetup.sql": source("CivvisSetup.sql") + "\n" + source("CivvisBonusOptions.sql"),
        "CivvisPriorities.sql": priorities.sql(),
        "CivvisAdjacencies.sql": source("CivvisAdjacencies.sql"),
        "CivvisVotes.sql": source("CivvisVotes.sql"),
        "CivvisVotesXP2.sql": source("CivvisVotesXP2.sql"),
        "CivvisRivals.lua": game,
        "CivvisReport.xml": source("CivvisReport.xml"),
        "CivvisReport.lua": pace + "".join(source(name + ".lua") for name in (
            "Observe", "Governments", "Governors", "Crew", "Settle", "Cards", "Cities", "Swaps", "Warn",
            "Price", "Deals", "CivvisReport")),
    }
    payload["CivvisReport.lua"] += "\n" + source("PlayerElo.lua")
    payload["CivvisReport.lua"] += f'\nlocal strategyVersion = "{version}"\n' + source("StrategyNames.lua")
    # Which build a game played, read back from inside it by the strength test.
    # Hashed before the line is added: a file cannot hold its own digest.
    stamp = build_id(payload)
    payload["CivvisRivals.lua"] = f'local build = "{stamp}"\n' + payload["CivvisRivals.lua"]
    return payload


# Keep the original Prince key for saved games and for comparisons with
# the game's own AI. The unassisted opening is a separate choice.
FIRAXIS_LEVELS = tuple(f"ai{level}" for level in range(1, 9))
EXACT_LEVELS = (*FIRAXIS_LEVELS[:3], "fair4", *FIRAXIS_LEVELS[3:])
BONUS_LEVELS = (*EXACT_LEVELS, "lv9", "lv10")
# A save that was raised under the original system still has the native
# starting rows. Preserve its effects and only the outstanding city grants.
LEGACY_RAISES = tuple(f"lv{level}" for level in range(5, 9))


def bonuses() -> dict[str, str]:
    """The selected AI bonuses for the CIVVIS opponents of a player who
    asks for them on the setup screen: the control mod's rows and script (docs/CHEAT_SCALE.md),
    told by `Bonuses.lua` who gets them."""
    def source(folder, name):
        return (folder / name).read_text(encoding="utf-8")

    shared = install.HOTSEAT_HANDICAP
    return {"CivvisBonuses.sql": source(install.MOD_SOURCE, f"{shared}.sql"),
            "CivvisOpening.sql": source(SOURCE, "CivvisOpening.sql"),
            "CivvisBonuses.lua": (source(SOURCE, "Observe.lua") + source(SOURCE, "Bonuses.lua")
                                  + install.installed_lua(source(install.MOD_SOURCE, f"{shared}.lua")))}


def _picked(name: str, levels) -> str:
    matches = "".join("      <ConfigurationValueMatches><Group>Game</Group><ConfigurationId>CIVVIS_BONUSES"
                      f"</ConfigurationId><Value>{level}</Value></ConfigurationValueMatches>\n"
                      for level in levels)
    return f'    <Criteria id="{name}" any="1">\n{matches}    </Criteria>\n'


def bonus_criteria() -> str:
    """Every explicit level. The values are fixed: see `MATCH_FILES`."""
    return _picked("CivvisBonusesPicked", (*BONUS_LEVELS, *LEGACY_RAISES)) + _picked("CivvisExactOpening", EXACT_LEVELS)


BONUS_ACTIONS = """    <UpdateDatabase id="CivvisBonusesModifiers" criteria="CivvisBonusesPicked">
      <Properties><LoadOrder>100000</LoadOrder></Properties>
      <File>CivvisBonuses.sql</File>
    </UpdateDatabase>
    <UpdateDatabase id="CivvisBonusOpening" criteria="CivvisExactOpening">
      <Properties><LoadOrder>100001</LoadOrder></Properties>
      <File>CivvisOpening.sql</File>
    </UpdateDatabase>
    <AddGameplayScripts id="CivvisBonusesScript" criteria="CivvisBonusesPicked">
      <File>CivvisBonuses.lua</File>
    </AddGameplayScripts>
"""

# Match game difficulty takes Firaxis's Prince bonus from the CIVVIS seats and leaves the stock
# ones as they are, so it needs the same three files. But Steam updates the item on its own, and
# a desktop app that is already installed asks for exactly the values above, and for exactly one
# action for each of these files (`civ6_solo._needs_helper`). It would refuse the item and no
# Single Player game would start from it. So this choice has a condition of its own and the files
# once more, under names no app asks for. Any later choice has to do the same.
MATCH_FILES = {name: name.replace(".", "Match.") for name in ("CivvisBonuses.sql", "CivvisOpening.sql", "CivvisBonuses.lua")}
MATCH_CRITERIA = _picked("CivvisMatchDifficulty", ("difficulty",))
MATCH_ACTIONS = re.sub(r'criteria="\w+"', 'criteria="CivvisMatchDifficulty"',
                       re.sub(r'(id="\w+|<File>\w+)', r"\1Match", BONUS_ACTIONS))


def match_bonuses() -> dict[str, str]:
    """`bonuses()` for Match game difficulty."""
    return {MATCH_FILES[name]: text for name, text in bonuses().items()}


#: Civ VI's trade screen loads every script whose name begins with its own. This one asks a CIVVIS rival (Deals.lua).
DEAL_SCREEN = "DiplomacyDealView_CivvisRivals.lua"
DEAL_LOADER = "ToolTipLoader_CivvisRivalsDeals.lua"
QUICK_DEALS_SCREEN = "CivvisRivalsQuickDeals.lua"
QUICK_DEALS_CONTEXTS = ("qd_offerautomator", "qd_popuptab_sale", "qd_popuptab_purchase", "qd_popuptab_exchange")
QUICK_DEALS_CRITERIA = (
    '    <Criteria id="CivvisQuickDealsActive">\n'
    f'      <ModInUse>{install.QUICK_DEALS_MOD_ID}</ModInUse>\n'
    '    </Criteria>\n'
)
DEAL_ACTIONS = (
    f'    <ImportFiles id="CivvisRivalsDeals">\n      <File>{DEAL_SCREEN}</File>\n      <File>{DEAL_LOADER}</File>\n    </ImportFiles>\n'
    f'    <ImportFiles id="CivvisRivalsQuickDealsFiles" criteria="CivvisQuickDealsActive">\n'
    f'      <File>{QUICK_DEALS_SCREEN}</File>\n    </ImportFiles>\n'
    + "".join(
        f'    <ReplaceUIScript id="CivvisRivalsQuickDeals_{context}" criteria="CivvisQuickDealsActive">\n'
        f'      <Properties>\n'
        f'        <LoadOrder>{install.HOTSEAT_LOAD_ORDER - 1}</LoadOrder>\n'
        f'        <LuaContext>{context}</LuaContext>\n'
        f'        <LuaReplace>{QUICK_DEALS_SCREEN}</LuaReplace>\n'
        f'      </Properties>\n'
        f'    </ReplaceUIScript>\n'
        for context in QUICK_DEALS_CONTEXTS
    )
)


def release() -> dict[str, str]:
    """Only this assembly goes to subscribers. No stale or missing planner fallback at build time."""
    from workshop_planner import certified
    pages, _ = certified()
    return files(pages)


def version_date() -> str:
    """Use the build commit's day, as in strategies::civvis_name. Archives can lack Git."""
    from _common import git
    try:
        day = git("show", "-s", "--format=%cs", "HEAD", cwd=SOURCE).strip().replace("-", "")
    except OSError:
        return ""
    return day if re.fullmatch("[0-9]{8}", day) else ""


def files(pages: dict[str, str] | None = None) -> dict[str, str]:
    """The benchmark can exercise the fallback scripts alone. Steam always supplies the pages."""
    extra = {**bonuses(), **match_bonuses(), DEAL_SCREEN: (SOURCE / "DealScreen.lua").read_text(encoding="utf-8"),
             DEAL_LOADER: (SOURCE / "DealLoader.lua").read_text(encoding="utf-8"),
             QUICK_DEALS_SCREEN: (SOURCE / "QuickDeals.lua").read_text(encoding="utf-8")}
    seats = solo.payload(embedded=pages is not None)
    # Only stamp the subscriber build. Benchmark identities depend on content alone.
    payload = {**own_ai(version_date() if pages is not None else ""), **extra, **seats}
    listed = "".join(f"    <File>{name}</File>\n" for name in (*extra, *seats))
    actions = BONUS_ACTIONS + MATCH_ACTIONS + DEAL_ACTIONS + solo.actions(embedded=pages is not None)
    if pages is not None:
        if "CivvisPlanner.lua" not in pages or payload.keys() & pages.keys():
            raise ValueError("missing or conflicting Workshop planner")
        payload.update(pages)
        scripts = "".join(f"      <File>{name}</File>\n" for name in sorted(pages))
        actions += f'    <ImportFiles id="CivvisPlanner">\n{scripts}    </ImportFiles>\n'
        listed += scripts
    payload[MANIFEST] = payload[MANIFEST].replace(
        "  </ActionCriteria>\n", bonus_criteria() + MATCH_CRITERIA + QUICK_DEALS_CRITERIA + "  </ActionCriteria>\n").replace(
        "  </InGameActions>\n", actions + "  </InGameActions>\n").replace(
        "  </Files>\n", listed + "  </Files>\n")
    info = ET.fromstring(payload[MANIFEST])
    if info.get("id") != MOD_ID or {f.text for f in info.iter("File")} != payload.keys() - {MANIFEST}:
        raise ValueError("AI fix manifest and payload disagree")
    if pages is not None:
        stamp = build_id(payload)
        body = payload["CivvisRivals.lua"].split("\n", 1)[1]
        payload["CivvisRivals.lua"] = f'local build = "{stamp}"\n' + body
    return payload


#: Every name the item puts where another mod could see it: database rows,
#: game events, saved properties, `ExposedMembers` keys and file names. The
#: setup values stay shared, so one lineup setting reaches both builds.
#: The private league host owns the read-only CPL_UNASSISTED parameter.
#: It writes one marker for everyone, independent of the rival build.
_TRIAL_NAMES = ((re.compile(r"\bCIVVIS_(?!LINEUP\b|OPEN_BOOK\b|SHOW_STRATEGIES\b|CPL_UNASSISTED\b)"), "CIVTRY_"),
                # A trial has no engine seats. Keep the app's seat data private.
                (re.compile(r"\bCivvisSoloSeats\b"), "CivvisTrialEngineSeats"),
                (re.compile(r"\bCivvisSoloPlans\b"), "CivvisTrialEnginePlans"),
                (re.compile(r"\bCivvisSoloOpen\b"), "CivvisTrialEngineOpen"),
                (re.compile(r"\bCivvisAiFix(?=Only\b|Build\b|Rest\b)"), "CivvisAiFixTrial"),
                (re.compile(r"\bCivvis(?=Rivals|Report|Priorities|Adjacencies|Votes)"), "CivvisTrial"))


def trial_names(text: str) -> str:
    for pattern, name in _TRIAL_NAMES:
        text = pattern.sub(name, text)
    return text


def trial_files() -> dict[str, str]:
    """This checkout's build under names of its own, to be measured before it is published.

    A Mac that subscribes to the item always loads Steam's copy, and two mods
    with one ID are one mod. Renamed, a new build plays beside the published
    one: in a stock game (the published copy sits out on an empty seat list) or
    against it. The rules are the same and so is the stamp, so a trial of a
    build and the published build are one build in the report. It has no setup
    screen of its own.
    """
    # Without the engine's seats, which are one mod's alone: two would each open every turn.
    payload = {trial_names(name): trial_names(text) for name, text in own_ai().items()
               if name != "CivvisSetup.sql"}
    manifest = trial_names(MANIFEST)
    info = payload[manifest].replace(MOD_ID, TRIAL_ID).replace(
        f"<Name>{NAME}</Name>", f"<Name>{NAME} (trial build)</Name>")
    info = re.sub(r"  <FrontEndActions>.*?</FrontEndActions>\n", "", info, flags=re.S)
    payload[manifest] = info.replace("    <File>CivvisSetup.sql</File>\n", "")
    root = ET.fromstring(payload[manifest])
    if root.get("id") != TRIAL_ID or {f.text for f in root.iter("File")} != payload.keys() - {manifest}:
        raise ValueError("AI fix trial manifest and payload disagree")
    return payload


def build(target: Path, *, subscriber: bool = False) -> Path:
    """Refresh just our files. Never empty an arbitrary folder or upload its contents."""
    target = Path(target)
    payload = release() if subscriber else files()
    target.parent.mkdir(parents=True, exist_ok=True)
    if target.is_symlink() or (target.exists() and (
            not target.is_dir() or any(p.name not in payload or not p.is_file() or p.is_symlink()
                                       for p in target.iterdir()))):
        raise ValueError(f"Use an empty folder or a CIVVIS AI fix build: {target}")
    if target.exists() and any(target.iterdir()):
        info = target / MANIFEST
        if not info.is_file() or ET.parse(info).getroot().get("id") != MOD_ID:
            raise ValueError(f"Refusing to overwrite an unrelated folder: {target}")
    with tempfile.TemporaryDirectory(dir=target.parent) as stage:
        for name, text in payload.items():
            (Path(stage) / name).write_bytes(text.encode("utf-8"))
        target.mkdir(exist_ok=True)
        for name in payload:
            os.replace(Path(stage) / name, target / name)
    return target
