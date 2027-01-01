#!/usr/bin/env python3
"""CIVVIS for Civilization VI: the window a player opens, with one Play button.

    civvis-hotseat                    (the download, double-clicked: this window)
    civvis-hotseat app                the same, from a terminal or a checkout
    civvis-hotseat app --smoke        draw every screen once and exit (CI)

Why a window. `civvis-hotseat --manual-lobby` already plays a person's Hot Seat
game screen-free, but it is a terminal program: a download had to be unzipped,
cleared of quarantine, checked with `doctor`, started with a flag and left
running in a shell. This is the same harness behind a window. Play does, in
order, what the terminal steps did:

  1. waits for Civilization VI to be closed (the game looks for mods only as it
     starts), then starts the harness, `civvis-hotseat --manual-lobby`, as a
     child process: it installs the control mod and waits for a game;
  2. starts Civilization VI (macOS: the game's own binary, as the harness
     launches it, when Steam is up; otherwise Steam is asked to);
  3. shows the four things to do in the game's own Hot Seat menus, and then
     whose turn it is, read from the game's own events.

Nothing here touches the screen or the game's window: the harness child runs
`--manual-lobby` (screen-free), and this process engages the same guard before
it imports anything of `civ6_control`.

What a screen says is decided by `derive`, a pure function from a `Snapshot`
(what the machine holds: the install, the game process, the harness, the game's
events) and a `Want` (what the player asked for), so `tools/test_civvis_play_app.py`
holds every screen to its text without a display. The Tk layer below only draws
a `View`.
"""

from __future__ import annotations

import argparse
import json
import os
import platform
import queue
import re
import signal
import subprocess
import sys
import threading
import time
import unicodedata
from dataclasses import asdict, dataclass, field, replace
from datetime import datetime, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))

import ai_bonuses  # noqa: E402
import start_with_civ  # noqa: E402

FROZEN = bool(getattr(sys, "frozen", False))
#: The harness flag this window runs (`civ6_hotseat.SCREEN_FREE_FLAG`; the test
#: holds the two equal). Spelled here so the window can start without importing
#: the harness.
MANUAL_LOBBY = "--manual-lobby"
#: The bundle's console program beside the window's own on Windows
#: (`tools/package_hotseat.py`); elsewhere the window's program is the harness.
CONSOLE_PROGRAM = "civvis-hotseat.exe"
STEAM_URL = "steam://rungameid/289070"
SITE_URL = "https://civvis.ai/"
#: The site's own form, open: it files what is written there for everybody to
#: read, and asks for no account. It takes 5,000 characters. `kind=issue`
#: opens it on "Report an issue" (`byName` in beta/landing.html).
REPORT_URL = "https://civvis.ai/home/?kind=issue#report"
REPORT_LIMIT = 4500
HELP_URL = "https://civvis.ai/github/blob/main/docs/CIV6_HOTSEAT_RELEASE.md"
DOWNLOAD_URL = "https://civvis.ai/battle-civvis-ai-in-civ-6/"
RELEASE_CHECK_URL = "https://civvis.ai/github/releases/download/hotseat/SHA256SUMS.txt"
#: Cushion between a bundle's build time and its GitHub release publish time so
#: a newly published download never reports itself as outdated.
UPDATE_CUSHION_S = 3600.0
#: macOS System Settings -> Privacy & Security -> App Management.
APP_MANAGEMENT_URL = "x-apple.systempreferences:com.apple.preference.security?Privacy_AppBundles"
#: Extra harness options, for the project's own check games (a stand-in for the
#: person: `--auto-human gated --turns 8`). Split as a shell would.
EXTRA_FLAGS_ENV = "CIVVIS_PLAY_EXTRA_FLAGS"
#: A file the window appends each screen it shows to (time, phase, title), so
#: a check game can say what a person would have seen while Civ VI covered it.
TRACE_ENV = "CIVVIS_PLAY_TRACE"
#: How often the machine is read while the window is open, and the faster
#: cadence used during startup and stop transitions so Play -> Civ VI launch
#: has no 1-second polling lag.
POLL_S = 1.0
FAST_POLL_S = 0.25
FAST_POLL_PHASES = frozenset({
    "checking", "quit_civ", "installing", "launching",
    "opening", "quick", "stopping", "starting",
})
#: Written by `tools/package_hotseat.py` inside a frozen bundle.
BUNDLE_MANIFEST = Path(getattr(sys, "_MEIPASS", HERE)) / "bundle.json"
#: Seconds between reads of another harness's command line (`harness_running`).
HARNESS_RECHECK_S = 30.0
#: A launch this old with no game process: say how to start the game by hand.
LAUNCH_LATE_S = 45.0
#: A game process this old that has not finished loading: say what macOS may be
#: showing (`civ6_control.launcher.gatekeeper_refusal`), and on Windows what to
#: do if the game is in fact up and this window has not heard it.
LOAD_LATE_S = 240.0
#: The harness option that has the game open its own Hot Seat setup page and
#: seat CIVVIS's rows (`civ6_hotseat.py --front-lobby`), and the word the game
#: writes in its Automation.log when it does (mod/CivvisFrontLobby.lua).
FRONT_LOBBY = "--front-lobby"
FRONT_MARK = "CIVVIS_FRONT_LOBBY"
#: The quick game (`civ6_hotseat.py --quick-game`): the game also confirms its
#: own default settings and starts, so the player presses nothing in it.
QUICK_GAME = "--quick-game"
#: Companion player mods (`civ6_hotseat.py --standard-mods`, `--bbs`). Spelled
#: here so the window can start without importing `civ6_hotseat` or `player_mods`;
#: tests hold these equal to `player_mods.STANDARD_UI_NAMES` and `BBS_NAME`.
STANDARD_MODS_FLAG = "--standard-mods"
BBS_FLAG = "--bbs"
STANDARD_MOD_NAMES = (
    "quick-deals",
    "detailed-map-tacks",
    "extended-policy-cards",
    "better-report-screen",
    "better-trade-screen",
    "better-builder-charges",
    "sukritact-simple-ui",
)
BBS_MOD_NAME = "bbs"
STANDARD_MODS_SUMMARY = (
    "Quick Deals, Detailed Map Tacks, Extended Policy Cards, Better Report Screen, "
    "Better Trade Screen, Builder Charges, Sukritact's UI"
)
#: (key, what the player reads): who sets the game up. Kept as a pure string
#: literal tuple because `beta/battle_page_test.py` reads it with `ast.literal_eval`.
SETUPS = (
    ("quick", "Quick game: it starts by itself"),
    ("crowded", "Crowded 7/4P Pangaea"),
    ("single", "Single Player: CIVVIS plays your computer opponents"),
    ("mine", "I choose the map and my leader in Civ VI"),
    ("resume", "Resume a saved Hot Seat game"),
)
#: Crowded 7/4P Pangaea preset: 7 players (1 human + 6 opponents) on a Tiny
#: (4-player) Pangaea map, defaulting to top 3 CIVVIS agents (fair, no cheats),
#: 2 Firaxis Deity AIs, and 1 no-cheat Prince AI.
CROWDED_SETUP = "crowded"
#: An ordinary Single Player game the person starts and plays in Civ VI
#: (`civvis_hotseat_app.SINGLE_PLAYER_COMMAND`, `civ6_solo.py --person`), and the file
#: its program says in what it is doing (`civ6_solo.STATUS`).
SINGLE_SETUP = "single"
SINGLE_PLAYER_COMMAND = "single-player"
SINGLE_STATUS = "single-player.json"
SINGLE_NOTE = (
    "Press Play, then start or load a Gathering Storm game in Civ VI (normal Civ VI rules, "
    "no modded units or balance changes). The native desktop engine plays up to eleven CIVVIS "
    "opponents faster than the in-game script (for most players, CIVVIS AI fix on Steam Workshop "
    "already runs offline without this app). Opponents match the game difficulty unless you set "
    "separate CIVVIS bonuses (try Lv 4 with no bonuses first for fair play with zero AI cheats)."
)
MINE_NOTE = (
    "Press Play to open Civ VI's Hot Seat setup screen with your CIVVIS opponent rows "
    "ready. Choose your own map, leader, speed, and difficulty inside Civ VI, then press "
    "Confirm Settings and Start Game. CIVVIS seats play fairly with no AI cheats."
)
CROWDED_MAP = "Pangaea.lua"
CROWDED_MAP_SIZE = "MAPSIZE_TINY"
CROWDED_PLAYERS = 7
CROWDED_OPPONENTS = CROWDED_PLAYERS - 1
CROWDED_DIFFICULTY = "DIFFICULTY_PRINCE"
FIRAXIS_DEITY = "firaxis_deity"
FIRAXIS_PRINCE = "firaxis_prince"
#: Each choice by the name every player goes by, level, maker and AI (operator
#: 2026-12-24: "Lv 8 (Deity) CIVVIS HolyRoller" ... "like that for all players").
FIRAXIS_CROWDED_LABELS = {
    FIRAXIS_DEITY: "Lv 8 (Deity) Firaxis",
    FIRAXIS_PRINCE: "Lv 4 (Prince) Firaxis",
}
CIVVIS_LEVEL = "Lv 4 (Prince) CIVVIS"
FIRAXIS_CROWDED_DIFFICULTIES = {
    FIRAXIS_DEITY: "DIFFICULTY_DEITY",
    FIRAXIS_PRINCE: "DIFFICULTY_PRINCE",
}
DEFAULT_TOP_AGENTS = ("holy", "tourist", "jack", "siege", "moonshot", "swing", "tally")
#: What a quick game is, said before Play: CIVVIS's single-player game, not Civ
#: VI's own Hot Seat defaults (`civ6_hotseat.QUICK_TABLE`; its words,
#: `QUICK_TABLE_WORDS`, are held here by `test_the_quick_game_says_what_game_it_is`).
QUICK_NOTE = ("A quick game has the settings of CIVVIS's single-player games: 6 players on "
              "a Small Continents map at Online speed, Deity difficulty, no game modes, with a "
              "random leader for you. CIVVIS seats play fairly whatever the difficulty, with "
              "no AI cheats or difficulty bonuses.")
#: How long after the game opened its setup page a quick game may take to say
#: what it did (it says within 13 s) before the steps are shown instead.
QUICK_LATE_S = 40.0
#: With that installed, how long after the game finished loading the window
#: waits to hear the page was opened before it shows the by-hand steps.
FRONT_LATE_S = 75.0
#: Civilization VI's own start screen (its copyright notice, `IntroScreen.lua`)
#: waits for the player's Continue until the running version has been accepted
#: once: the first start ever, and the first after an update of the game. The
#: game keeps the accepted version in `UserOptions.txt` under this name and
#: goes on by itself when it matches. Only the player presses that button.
#: Seen 2026-12-04 with the game started against an empty scratch home
#: (`fresh-quick-20261204T1047Z`): five minutes on that screen while this
#: window said "Set up your game" and listed the menu's steps.
START_SCREEN_OPTION = "CopyrightAccept"
#: When the version on record is merely an older one this window cannot know
#: (the game's version string is its own), so the waiting screen adds the same
#: advice as a hint once the page is this late. A quick game's page has opened
#: within 30 s of loading in every game seen.
START_SCREEN_HINT_S = 35.0
START_SCREEN_HINT = "If Civilization VI is showing its start screen, press Continue there."
#: Where the macOS port states the game's own version, in two halves that
#: joined by a space are what `UI.GetAppVersion()` returns and what the game
#: writes as `CopyrightAccept` ("1.0.12.54 (951533)" on 2026-12-04, both). With
#: it an older version on record is known too: the first start after an update
#: of the game. Windows has no such file; there the hint above still serves.
GAME_VERSION_FILE = Path("Civ6.app") / "Contents" / "AspyrAssets" / "global" / "String" / "App.json"
#: How long a start screen owed only because the record names ANOTHER version is
#: believed without the game saying anything. The join above is read off one
#: build; were it ever not what the game writes, this is what stops the window
#: saying "press Continue" for ever to a game that is sitting on its main menu.
START_SCREEN_TRUST_S = 150.0
#: How long after the game's process appears this window keeps asking macOS to
#: put it in front (`bring_forward`). Live 2026-12-02, twice: started by this
#: window, Civilization VI was still behind it 30 s on, and a hidden game loads
#: at a crawl. A started program is expected in front; after this the person
#: has chosen another window and it is left alone.
FORWARD_FOR_S = 45.0
#: How long the game may be behind other windows before the window says so.
#: Live 2026-12-03: with a browser in front at the start, macOS refused the
#: hand-over and a whole quick game started and played where nobody saw it.
BEHIND_AFTER_S = 6.0
BEHIND_NOTICE = ("Civilization VI is running behind your other windows. "
                 "Click it in the Dock.")
# The site quotes the line above and reads it from this file as a plain string
# (`beta/battle_page_test.py`), so Windows's own word is put in afterwards.
if sys.platform != "darwin":
    BEHIND_NOTICE = BEHIND_NOTICE.replace("Dock", "taskbar")


# ------------------------------------------------------------------ options

#: (key, what the player reads, the harness's `--agents`). Each agent must be
#: one of `civ6_hotseat.AGENT_LANES`; the list is in seat order for all five
#: seats the install can play (`civ6_hotseat.MANUAL_SEATS`).
OPPONENTS = (
    ("jack", "The all-rounder in every seat", None),
    ("strongest", "The highest rated agent in every seat",
     "strongest,strongest,strongest,strongest,strongest"),
    ("mix", "A mix of specialists (religion, culture, science, conquest)",
     "jack,holy,tourist,moonshot,siege"),
    ("each", "Choose each seat", None),
)
#: The preset that hands the five seats to the seat picker (`Options.seats`).
EACH = "each"
#: A seat the player gave to Civ VI's own AI: the front lobby leaves its row
#: the game's AI (`civ6_hotseat.py --front-seats`).
FIRAXIS = "firaxis"
#: What each agent plays for, as the player reads it (`civ6_hotseat.AGENT_LANES`).
LANE_WORDS = {"civvis": "all-rounder", "religious": "religion", "culture": "culture",
              "science": "science", "domination": "conquest", "diplomatic": "diplomacy",
              "score": "highest score"}
#: Rows the picker sets: `civ6_hotseat.MANUAL_SEATS` (the test holds them together).
SEATS = 5
#: Every agent a seat can play: (handle, lane), as `civ6_hotseat.AGENT_HANDLES`
#: and `AGENT_LANES` have them (the test holds them together). Spelled here so
#: the window can start without importing the harness.
AGENTS = {"jack": ("JackOfAllTrades", "civvis"), "holy": ("LeapOfFaith", "religious"),
          "tourist": ("CultureShock", "culture"), "moonshot": ("MoonshotFactory", "science"),
          "siege": ("SiegeTheDay", "domination"), "swing": ("SwingVote", "diplomatic"),
          "tally": ("RunUpTheScore", "score")}
SEAT_KEYS = tuple(AGENTS)
#: The ELO Rankings page's ratings (`civ6_hotseat.PUBLISHED_ELO`): beside a
#: checkout's `tools/`, or under the unpacked program in the bundle.
PUBLISHED_ELO = ((Path(getattr(sys, "_MEIPASS", HERE)) if FROZEN else HERE.parent)
                 / "data" / "strategy_elo.json")
#: Playable Gathering Storm leaders (`data/civ6_leader_picker_labels.json`),
#: bundled in the same `data/` folder as `PUBLISHED_ELO`.
LEADERS_DATA = ((Path(getattr(sys, "_MEIPASS", HERE)) if FROZEN else HERE.parent)
                / "data" / "civ6_leader_picker_labels.json")
RANDOM_LEADER = "random"
#: The five top selections of Civ VI's normal Create Game screen
#: (`Base/Assets/UI/FrontEnd/AdvancedSetup.xml:39-114`): Leader/Civ,
#: Difficulty, Game Speed, Map Type, and Map Size.
DIFFICULTIES = (
    ("DIFFICULTY_SETTLER", "Settler (Lv 1)"),
    ("DIFFICULTY_CHIEFTAIN", "Chieftain (Lv 2)"),
    ("DIFFICULTY_WARLORD", "Warlord (Lv 3)"),
    ("DIFFICULTY_PRINCE", "Prince (Lv 4)"),
    ("DIFFICULTY_KING", "King (Lv 5)"),
    ("DIFFICULTY_EMPEROR", "Emperor (Lv 6)"),
    ("DIFFICULTY_IMMORTAL", "Immortal (Lv 7)"),
    ("DIFFICULTY_DEITY", "Deity (Lv 8)"),
)
GAME_SPEEDS = (
    ("GAMESPEED_ONLINE", "Online"),
    ("GAMESPEED_QUICK", "Quick"),
    ("GAMESPEED_STANDARD", "Standard"),
    ("GAMESPEED_EPIC", "Epic"),
    ("GAMESPEED_MARATHON", "Marathon"),
)
#: Base + Gathering Storm Lua map scripts (`StandardMaps.xml`,
#: `Expansion2_StandardMaps.xml`, plus `Expansion1`'s Archipelago).
MAPS = (
    ("Continents.lua", "Continents"),
    ("Pangaea.lua", "Pangaea"),
    ("Continents_Islands.lua", "Continents and Islands"),
    ("Fractal.lua", "Fractal"),
    ("Small_Continents.lua", "Small Continents"),
    ("Seven_Seas.lua", "Seven Seas"),
    ("Island_Plates.lua", "Island Plates"),
    ("Archipelago_XP2.lua", "Archipelago"),
    ("InlandSea.lua", "Inland Sea"),
    ("Lakes.lua", "Lakes"),
    ("Primordial.lua", "Primordial"),
    ("Shuffle.lua", "Shuffle"),
    ("Splintered_Fractal.lua", "Splintered Fractal"),
    ("Terra.lua", "Terra"),
    ("Tilted_Axis.lua", "Tilted Axis"),
)
MAP_SIZES = (
    ("MAPSIZE_DUEL", "Duel (2 players)"),
    ("MAPSIZE_TINY", "Tiny (4 players)"),
    ("MAPSIZE_SMALL", "Small (6 players)"),
    ("MAPSIZE_STANDARD", "Standard (8 players)"),
    ("MAPSIZE_LARGE", "Large (10 players)"),
    ("MAPSIZE_HUGE", "Huge (12 players)"),
)
MAP_SIZE_PLAYERS = {
    "MAPSIZE_DUEL": 2,
    "MAPSIZE_TINY": 4,
    "MAPSIZE_SMALL": 6,
    "MAPSIZE_STANDARD": 8,
    "MAPSIZE_LARGE": 10,
    "MAPSIZE_HUGE": 12,
}
#: Defaults for the quick game: our single-player table (`civ6_hotseat.QUICK_TABLE`).
QUICK_DEFAULTS = {
    "leader": RANDOM_LEADER,
    "difficulty": "DIFFICULTY_DEITY",
    "speed": "GAMESPEED_ONLINE",
    "map_script": "Continents.lua",
    "map_size": "MAPSIZE_SMALL",
}
#: (key, what the player reads), the default first. `map` is the harness's
#: see-through wait, its default; `cover` asks it for `--no-see-through`.
WAITS = (
    ("map", "Keep my own map on screen"),
    ("cover", "Hide the screen"),
)
#: (key, what the player reads): the harness's `--cover-sound` (`COVER_SOUNDS`).
SOUNDS = (
    ("music", "Music only"),
    ("silent", "Silence"),
    ("all", "Every sound"),
)


def seat_choices(lanes: dict[str, str], handles: dict[str, str],
                 ratings: dict[str, float]) -> list[tuple[str, str]]:
    """(key, what the player reads) for one seat of the picker, in the order a
    click steps through them: the agents by published Elo, highest first (the
    ELO Rankings page's), then Civ VI's own AI, whose level is the game's."""
    order = sorted(lanes, key=lambda agent: (-ratings.get(agent, float("-inf")), agent))
    out = []
    for agent in order:
        words = [f"{CIVVIS_LEVEL} {handles.get(agent, agent)}", LANE_WORDS.get(lanes[agent], lanes[agent])]
        if agent in ratings:
            words.append(f"Elo {ratings[agent]:.0f}")
        out.append((agent, " · ".join(words)))
    return out + [(FIRAXIS, "Firaxis, at the game's level")]


def seat_text(label: str, setup: str) -> str:
    """A seat's choice as the window writes it. A CIVVIS agent in a Hot Seat
    row gets no AI bonuses. In Single Player the level is set in Civ VI."""
    if setup == SINGLE_SETUP and label.startswith(CIVVIS_LEVEL):
        return label.replace(CIVVIS_LEVEL, "CIVVIS", 1) + ", level set in Civ VI"
    return label


def top_civvis_agents(count: int = 3, ratings: dict[str, float] | None = None) -> list[str]:
    """Top `count` CIVVIS roster agents by published Elo (highest first)."""
    if ratings is None:
        ratings = published_ratings(PUBLISHED_ELO)
    if not any(agent in ratings for agent in AGENTS):
        return list(DEFAULT_TOP_AGENTS[:count])
    order = sorted(AGENTS, key=lambda agent: (-ratings.get(agent, float("-inf")), agent))
    return order[:count]


def default_crowded_seats(ratings: dict[str, float] | None = None) -> list[str]:
    """Default 6 opponent seats for Crowded 7/4P Pangaea: top 3 CIVVIS agents,
    2 Firaxis Deity AIs, and 1 no-cheat Prince AI."""
    return [*top_civvis_agents(3, ratings), FIRAXIS_DEITY, FIRAXIS_DEITY, FIRAXIS_PRINCE]


def crowded_seat_choices(lanes: dict[str, str], handles: dict[str, str],
                         ratings: dict[str, float], *,
                         allow_civvis: bool = True) -> list[tuple[str, str]]:
    """(key, label) choices for one opponent seat in Crowded 7/4P Pangaea."""
    if not allow_civvis:
        return [
            (FIRAXIS_PRINCE, FIRAXIS_CROWDED_LABELS[FIRAXIS_PRINCE]),
            (FIRAXIS_DEITY, FIRAXIS_CROWDED_LABELS[FIRAXIS_DEITY]),
        ]
    agents = seat_choices(lanes, handles, ratings)[:-1]  # drop generic FIRAXIS
    return agents + [
        (FIRAXIS_DEITY, FIRAXIS_CROWDED_LABELS[FIRAXIS_DEITY]),
        (FIRAXIS_PRINCE, FIRAXIS_CROWDED_LABELS[FIRAXIS_PRINCE]),
    ]


def published_ratings(path: Path) -> dict[str, float]:
    """The roster's published Elo (`data/strategy_elo.json`), or none."""
    try:
        ratings = json.loads(path.read_text(encoding="utf-8"))["ratings"]
        return {agent: float(row["elo"]) for agent, row in ratings.items()
                if isinstance(row, dict) and "elo" in row}
    except (OSError, ValueError, KeyError, TypeError, AttributeError):
        return {}


def _sort_key(text: str) -> str:
    folded = unicodedata.normalize("NFKD", text).encode("ascii", "ignore").decode("ascii")
    return folded.lower()


def load_leaders(path: Path = LEADERS_DATA) -> list[tuple[str, str]]:
    """(leader_type, display_label) for the Leader/Civ picker, Random first,
    then every Gathering Storm leader sorted alphabetically."""
    out = [(RANDOM_LEADER, "Random Leader")]
    try:
        raw = json.loads(path.read_text(encoding="utf-8")).get("leaders") or {}
    except (OSError, ValueError, AttributeError):
        return out
    rows = []
    for key, info in raw.items():
        if not isinstance(info, dict):
            continue
        rulesets = info.get("rows") or {}
        if rulesets and not any("RULESET_EXPANSION_2" in rs for rs in rulesets.values()):
            continue
        label = str(info.get("label") or key)
        civ = str(info.get("civilization_name") or "")
        display = f"{label} · {civ}" if civ else label
        rows.append((key, display))
    rows.sort(key=lambda item: (_sort_key(item[1]), item[0]))
    return out + rows


def poll_interval(phase: str | None) -> float:
    """Seconds between machine readings: snappy during startup/transitions,
    quiet once idle or in-game."""
    return FAST_POLL_S if phase in FAST_POLL_PHASES else POLL_S


def bundle_signing_state(path: Path | None = None) -> str | None:
    """Signing mode recorded in `bundle.json` (e.g. `notarized`, `adhoc`,
    `authenticode`, `unsigned`), or None when running from a checkout or an
    older manifest that predates the field."""
    manifest_path = BUNDLE_MANIFEST if path is None else path
    if not manifest_path.is_file():
        return None
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(manifest, dict):
        return None
    signing = str(manifest.get("signing") or "").strip()
    return signing or None


def first_run_guidance(platform_name: str | None = None, *,
                       signed: bool | None = None) -> str:
    """Clean macOS & Windows first-run guidance for signed vs unsigned builds."""
    plat = sys.platform if platform_name is None else platform_name
    if plat == "darwin":
        if signed is True:
            return ("Signed & notarized macOS build: opens directly after download without "
                    "a Gatekeeper block.")
        return ("Unsigned macOS build: if a browser download is stopped by Gatekeeper, "
                "click Done, open System Settings -> Privacy & Security -> Open Anyway "
                "(or install with the Terminal curl + ditto command on civvis.ai).")
    if plat == "win32":
        if signed is True:
            return ("Signed Windows build (Authenticode verified): opens with a verified "
                    "publisher; SmartScreen reputation builds as players run it.")
        return ("Unsigned Windows build: if Windows SmartScreen warns on first open, "
                "click More info -> Run anyway (or install with the PowerShell command "
                "on civvis.ai).")
    return "Running from a local checkout."


def bundle_info_line(path: Path | None = None) -> str:
    """One short line identifying the running bundle build for Details."""
    manifest_path = BUNDLE_MANIFEST if path is None else path
    if not manifest_path.is_file():
        return "CIVVIS checkout (dev)"
    try:
        manifest = json.loads(manifest_path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return "CIVVIS bundle"
    if not isinstance(manifest, dict):
        return "CIVVIS bundle"
    built = str(manifest.get("built_utc") or "")[:10]
    rev = str(manifest.get("revision") or "")[:8]
    plat = str(manifest.get("platform") or "")
    signing = str(manifest.get("signing") or "").strip()
    parts = [p for p in (built, f"rev {rev}" if rev else "", plat, signing) if p]
    return "CIVVIS bundle" + (f" ({', '.join(parts)})" if parts else "")


def truncate_label(text: str, max_chars: int = 28) -> str:
    """Shorten long picker labels (e.g., leader + civ) so neighbor pickers never clip."""
    if len(text) <= max_chars:
        return text
    return text[: max(1, max_chars - 1)].rstrip() + "…"


def format_save_age(age_s: float) -> str:
    """Human-friendly relative timestamp for a Hot Seat save file."""
    seconds = max(0.0, float(age_s))
    if seconds < 90:
        return "just now"
    minutes = int(seconds // 60)
    if minutes < 60:
        return f"{minutes}m ago"
    hours = int(seconds // 3600)
    if hours < 48:
        return f"{hours}h ago"
    days = int(seconds // 86400)
    return f"{days}d ago"


def discover_hotseat_saves(hotseat_saves_dir: Path, limit: int = 5, *,
                           now: float | None = None) -> list[dict]:
    """Newest `.Civ6Save` files in Civ VI's Hotseat saves folder (including `auto/`)."""
    if not hotseat_saves_dir.is_dir():
        return []
    clock = time.time() if now is None else now
    found: list[tuple[float, dict]] = []
    for folder, is_auto in ((hotseat_saves_dir, False), (hotseat_saves_dir / "auto", True)):
        if not folder.is_dir():
            continue
        try:
            entries = list(folder.iterdir())
        except OSError:
            continue
        for entry in entries:
            if not entry.is_file() or entry.suffix.lower() != ".civ6save":
                continue
            try:
                mtime = entry.stat().st_mtime
            except OSError:
                continue
            found.append((mtime, {
                "name": entry.stem,
                "mtime": mtime,
                "age": format_save_age(clock - mtime),
                "auto": is_auto,
                "path": str(entry),
            }))
    found.sort(key=lambda pair: (-pair[0], pair[1]["name"]))
    return [item for _mtime, item in found[:limit]]


def parse_utc_iso(stamp: str) -> float | None:
    """Parse an ISO-8601 UTC timestamp (`2026-12-14T11:20:00Z`) to epoch seconds."""
    if not isinstance(stamp, str) or not stamp.strip():
        return None
    raw = stamp.strip()
    if raw.endswith("Z"):
        raw = raw[:-1] + "+00:00"
    try:
        parsed = datetime.fromisoformat(raw)
    except ValueError:
        return None
    if parsed.tzinfo is None:
        parsed = parsed.replace(tzinfo=timezone.utc)
    return parsed.timestamp()


def is_newer_release(local_built_utc: str, release_utc: str,
                     cushion_s: float = UPDATE_CUSHION_S) -> bool:
    """True when the GitHub release is clearly newer than this bundle's build time."""
    local_ts = parse_utc_iso(local_built_utc)
    remote_ts = parse_utc_iso(release_utc)
    if local_ts is None or remote_ts is None:
        return False
    return remote_ts > local_ts + cushion_s


def _fetch_release_utc(url: str, timeout_s: float = 5.0) -> str | None:
    """HEAD the rolling `hotseat` release's `SHA256SUMS.txt` and return its
    `Last-Modified` timestamp as ISO-8601 UTC (no GitHub API rate-limit)."""
    import email.utils  # noqa: PLC0415
    import urllib.request  # noqa: PLC0415

    req = urllib.request.Request(
        url,
        method="HEAD",
        headers={"User-Agent": "CIVVIS-Player-App"},
    )
    with urllib.request.urlopen(req, timeout=timeout_s) as resp:  # noqa: S310 - fixed https URL
        modified = resp.headers.get("Last-Modified")
    if not modified:
        return None
    dt = email.utils.parsedate_to_datetime(modified)
    if dt.tzinfo is None:
        dt = dt.replace(tzinfo=timezone.utc)
    return dt.astimezone(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")


def check_update_available(manifest_path: Path | None = None,
                           fetcher=None) -> tuple[str, str] | None:
    """Check silently whether a newer `hotseat` release bundle is published.

    Returns `(label, url)` when an update is available, else None. Never raises.
    """
    path = BUNDLE_MANIFEST if manifest_path is None else manifest_path
    if not path.is_file():
        return None
    try:
        manifest = json.loads(path.read_text(encoding="utf-8"))
    except (OSError, ValueError):
        return None
    if not isinstance(manifest, dict):
        return None
    built_utc = str(manifest.get("built_utc") or "")
    if not built_utc:
        return None
    try:
        fetched = (fetcher or _fetch_release_utc)(RELEASE_CHECK_URL)
    except Exception:  # noqa: BLE001 - offline or network error: stay silent
        return None
    remote_utc = ""
    if isinstance(fetched, str):
        remote_utc = fetched
    elif isinstance(fetched, dict):
        remote_utc = str(fetched.get("last_modified") or fetched.get("published_at")
                         or fetched.get("created_at") or "")
        for asset in fetched.get("assets") or ():
            if isinstance(asset, dict):
                updated = str(asset.get("updated_at") or "")
                if updated and (not remote_utc or (parse_utc_iso(updated) or 0) > (parse_utc_iso(remote_utc) or 0)):
                    remote_utc = updated
    if not remote_utc or not is_newer_release(built_utc, remote_utc):
        return None
    date_part = remote_utc[:10] if len(remote_utc) >= 10 else ""
    label = f"Update available ({date_part})" if date_part else "Update available"
    return label, DOWNLOAD_URL


def mods_status_text(standard_mods: bool, bbs: bool,
                     states: dict[str, str] | None = None, *,
                     steam_running: bool | None = None) -> str:
    """One short line describing the selected companion mods and local readiness."""
    if not standard_mods and not bbs:
        return "No extra UI or map mods added — vanilla Gathering Storm."
    wanted: list[str] = []
    if standard_mods:
        wanted.extend(STANDARD_MOD_NAMES)
    if bbs:
        wanted.append(BBS_MOD_NAME)
    if standard_mods and bbs:
        base = f"7 standard UI mods + Better Balanced Starts ({STANDARD_MODS_SUMMARY})."
    elif standard_mods:
        base = f"{STANDARD_MODS_SUMMARY}."
    else:
        base = "Better Balanced Starts (BBS): fairer starting spawns and balanced maps."
    if not states:
        return base
    known = [states[name] for name in wanted if name in states]
    if len(known) != len(wanted):
        return base
    ready = sum(state != "missing" for state in known)
    missing = len(known) - ready
    if missing == 0:
        suffix = "Ready locally." if len(known) == 1 else f"All {len(known)} ready locally."
    elif ready == 0:
        if steam_running is False:
            suffix = ("Start Steam to fetch them on Play (no subscription)." if len(known) > 1
                      else "Start Steam to fetch it on Play (no subscription).")
        else:
            suffix = ("Steam fetches them on Play (no subscription)." if len(known) > 1
                      else "Steam fetches it on Play (no subscription).")
    elif steam_running is False:
        suffix = f"{ready}/{len(known)} ready; start Steam to fetch {missing} on Play."
    else:
        suffix = f"{ready}/{len(known)} ready; Steam fetches {missing} on Play."
    return f"{base} {suffix}"


def quick_note(options: "Options", leaders: dict[str, str] | None = None) -> str:
    """One short description of the quick game the player configured."""
    if (options.leader == QUICK_DEFAULTS["leader"]
            and options.difficulty == QUICK_DEFAULTS["difficulty"]
            and options.speed == QUICK_DEFAULTS["speed"]
            and options.map_script == QUICK_DEFAULTS["map_script"]
            and options.map_size == QUICK_DEFAULTS["map_size"]):
        return (QUICK_NOTE + " Better Balanced Starts (BBS) balances map spawns."
                if options.bbs else QUICK_NOTE)
    players = MAP_SIZE_PLAYERS.get(options.map_size, 6)
    size_word = dict(MAP_SIZES).get(options.map_size, options.map_size).split(" (", 1)[0]
    map_word = dict(MAPS).get(options.map_script, options.map_script)
    speed_word = dict(GAME_SPEEDS).get(options.speed, options.speed)
    diff_word = dict(DIFFICULTIES).get(options.difficulty, options.difficulty).split(" (", 1)[0]
    if options.leader == RANDOM_LEADER:
        who = "with a random leader for you"
    else:
        named = (leaders or {}).get(options.leader) or options.leader
        who = f"playing as {named}"
    map_desc = (map_word if map_word.lower().startswith(size_word.lower() + " ")
                else f"{size_word} {map_word}")
    text = (f"{players} players on a {map_desc} map at {speed_word} speed, "
            f"{diff_word} difficulty, no game modes, {who}."
            " CIVVIS seats play fairly whatever the difficulty, with no AI cheats or"
            " difficulty bonuses.")
    if players > SEATS + 1:
        text += f" CIVVIS takes up to {SEATS} opponent rows; the rest play as Civ VI's own AI."
    if options.bbs:
        text += " Better Balanced Starts (BBS) balances map spawns."
    return text


def crowded_note(options: "Options", leaders: dict[str, str] | None = None,
                 ratings: dict[str, float] | None = None) -> str:
    """One short description of Crowded 7/4P Pangaea and its active opponent lineup."""
    speed_word = dict(GAME_SPEEDS).get(options.speed, options.speed)
    if options.leader == RANDOM_LEADER:
        who = "with a random leader for you"
    else:
        named = (leaders or {}).get(options.leader) or options.leader
        who = f"playing as {named}"
    plan = options.crowded_plan(ratings)
    civvis_names = [AGENTS[seat][0] for seat in plan[:SEATS] if seat in AGENTS]
    deity_count = sum(1 for seat in plan if seat == FIRAXIS_DEITY)
    prince_count = sum(1 for seat in plan if seat == FIRAXIS_PRINCE)
    parts = ["you (Prince)"]
    if civvis_names:
        n = len(civvis_names)
        parts.append(
            f"{n} CIVVIS agent{'' if n == 1 else 's'} ({', '.join(civvis_names)} — no AI cheats)"
        )
    if deity_count:
        parts.append(f"{deity_count} Firaxis Deity AI{'' if deity_count == 1 else 's'}")
    if prince_count:
        parts.append(f"{prince_count} no-cheat Prince AI{'' if prince_count == 1 else 's'}")
    lineup = ", ".join(parts[:-1]) + f", and {parts[-1]}" if len(parts) > 1 else parts[0]
    text = (f"{CROWDED_PLAYERS} players on a Tiny (4P) Pangaea map at {speed_word} speed, "
            f"no game modes, {who}. Lineup: {lineup}.")
    if options.bbs:
        text += " Better Balanced Starts (BBS) balances map spawns."
    return text


def opponents_note(opponents: str, ratings: dict[str, float] | None = None) -> str:
    """One short plain-English summary of what the chosen opponent preset seats."""
    if opponents == "jack":
        return ("Seats JackOfAllTrades (adaptive all-rounder — pivots to whichever victory "
                "is most open) with zero AI cheats.")
    if opponents == "strongest":
        best = top_civvis_agents(1, ratings)[0]
        handle, lane = AGENTS[best]
        lane_word = LANE_WORDS.get(lane, lane)
        elo = f", Elo {ratings[best]:.0f}" if ratings and best in ratings else ""
        return (f"Seats the top-rated CIVVIS strategy ({handle}, {lane_word}{elo}) "
                "in every CIVVIS row with zero AI cheats.")
    if opponents == "mix":
        return ("Seats JackOfAllTrades, LeapOfFaith (religion), CultureShock (culture), "
                "MoonshotFactory (science), and SiegeTheDay (conquest) — zero AI cheats.")
    return ""


@dataclass
class Options:
    """What the player chose, as the harness is told it."""

    opponents: str = OPPONENTS[0][0]
    wait: str = WAITS[0][0]
    sound: str = SOUNDS[0][0]
    fast: bool = True
    #: With `opponents` EACH: each of the five seats' agent, or FIRAXIS.
    seats: list[str] = field(default_factory=lambda: ["jack"] * SEATS)
    #: `SETUPS`: "quick", "crowded", "single", "mine", or "resume".
    setup: str = SETUPS[0][0]
    #: Top selections of Civ VI's Create Game screen (used when `setup` is "quick").
    leader: str = QUICK_DEFAULTS["leader"]
    difficulty: str = QUICK_DEFAULTS["difficulty"]
    speed: str = QUICK_DEFAULTS["speed"]
    map_script: str = QUICK_DEFAULTS["map_script"]
    map_size: str = QUICK_DEFAULTS["map_size"]
    #: Companion Civ VI mods: 7 standard UI mods (on by default) and optional BBS.
    standard_mods: bool = True
    bbs: bool = False
    #: Optional user-located Civilization VI install directory (set from "Locate...").
    custom_install: str = ""
    #: Optional custom 6-opponent lineup for Crowded 7/4P Pangaea (None = live top 3
    #: CIVVIS agents, 2 Firaxis Deity AIs, and 1 no-cheat Prince AI).
    crowded_seats: list[str] | None = None

    def active_seats(self) -> int:
        """How many opponent rows (1..SEATS) are in play for the chosen setup/map size."""
        if self.setup == SETUPS[0][0]:
            return min(SEATS, max(1, MAP_SIZE_PLAYERS.get(self.map_size, 6) - 1))
        return SEATS

    def seat_plan(self) -> list[str]:
        """Each of the five rows after the player's: an agent, "strongest", or
        FIRAXIS."""
        if self.opponents == EACH:
            return list(self.seats)
        named = {key: agents for key, _label, agents in OPPONENTS}.get(self.opponents)
        return named.split(",") if named else ["jack"] * SEATS

    def crowded_plan(self, ratings: dict[str, float] | None = None) -> list[str]:
        """The 6 opponent rows (Players 2..7, Civ VI seats 1..6) for Crowded 7/4P Pangaea."""
        if (isinstance(self.crowded_seats, list)
                and len(self.crowded_seats) == CROWDED_OPPONENTS):
            plan = list(self.crowded_seats)
        else:
            plan = default_crowded_seats(ratings)
        # Seat 6 (Player 7) is past `MANUAL_SEATS` (1..5), so it stays Civ VI's AI.
        if plan[SEATS] not in FIRAXIS_CROWDED_DIFFICULTIES:
            plan[SEATS] = FIRAXIS_PRINCE
        if not any(seat in AGENTS for seat in plan[:SEATS]):
            plan[0] = top_civvis_agents(1, ratings)[0]
        return plan

    def _crowded_flags(self) -> list[str]:
        """Harness options after `--manual-lobby` for Crowded 7/4P Pangaea."""
        flags: list[str] = [FRONT_LOBBY, QUICK_GAME]
        if self.leader != QUICK_DEFAULTS["leader"]:
            flags += ["--quick-leader", self.leader]
        flags += ["--quick-difficulty", CROWDED_DIFFICULTY]
        if self.speed != QUICK_DEFAULTS["speed"]:
            flags += ["--quick-speed", self.speed]
        flags += ["--quick-map", CROWDED_MAP,
                  "--quick-map-size", CROWDED_MAP_SIZE,
                  "--quick-players", str(CROWDED_PLAYERS)]
        plan = self.crowded_plan()
        seat_diffs = [
            f"{row}={FIRAXIS_CROWDED_DIFFICULTIES[seat]}"
            for row, seat in enumerate(plan, start=1)
            if seat in FIRAXIS_CROWDED_DIFFICULTIES
        ]
        if seat_diffs:
            flags += ["--quick-seat-difficulties", ",".join(seat_diffs)]
        agents = [seat if seat in AGENTS else "jack" for seat in plan[:SEATS]]
        if any(agent != "jack" for agent in agents):
            flags += ["--agents", ",".join(agents)]
        civvis = [row for row, seat in enumerate(plan[:SEATS], start=1) if seat in AGENTS]
        if len(civvis) < SEATS:
            flags += ["--front-seats", ",".join(str(row) for row in civvis)]
        if self.wait == "cover":
            flags.append("--no-see-through")
        if self.sound in {key for key, _label in SOUNDS} and self.sound != SOUNDS[0][0]:
            flags += ["--cover-sound", self.sound]
        if self.fast:
            flags += ["--fast-turns", "--fast-animations"]
        if self.standard_mods:
            flags.append(STANDARD_MODS_FLAG)
        if self.bbs:
            flags.append(BBS_FLAG)
        return flags

    def flags(self) -> list[str]:
        """The harness options after `--manual-lobby`. A Single Player game has none:
        everything about it is chosen in Civ VI."""
        if self.setup == SINGLE_SETUP:
            return []
        if self.setup == CROWDED_SETUP:
            return self._crowded_flags()
        flags: list[str] = [FRONT_LOBBY]
        if self.setup == SETUPS[0][0]:
            flags.append(QUICK_GAME)
            if self.leader != QUICK_DEFAULTS["leader"]:
                flags += ["--quick-leader", self.leader]
            if self.difficulty != QUICK_DEFAULTS["difficulty"]:
                flags += ["--quick-difficulty", self.difficulty]
            if self.speed != QUICK_DEFAULTS["speed"]:
                flags += ["--quick-speed", self.speed]
            if self.map_script != QUICK_DEFAULTS["map_script"]:
                flags += ["--quick-map", self.map_script]
            if self.map_size != QUICK_DEFAULTS["map_size"]:
                flags += ["--quick-map-size", self.map_size]
        plan = self.seat_plan()
        # Prevent a Duel/Tiny quick game from launching with 0 active CIVVIS seats
        # when the player chose "Choose each seat" and left active rows as Firaxis AI.
        if self.setup == SETUPS[0][0] and self.opponents == EACH:
            active = self.active_seats()
            if all(seat == FIRAXIS for seat in plan[:active]):
                fallback = next((seat for seat in plan if seat != FIRAXIS), "jack")
                plan[0] = fallback
        # A row left to Civ VI still holds a place in `--agents`, which names
        # the five rows in order (`manual_seat_agents`): jack, never played.
        agents = ["jack" if seat == FIRAXIS else seat for seat in plan]
        if any(agent != "jack" for agent in agents):
            flags += ["--agents", ",".join(agents)]
        # Saved games already carry their Human/AI seat configuration; do not pass
        # `--front-seats` when resuming.
        if self.setup != "resume":
            civvis = [row for row, seat in enumerate(plan, start=1) if seat != FIRAXIS]
            if len(civvis) < len(plan):
                flags += ["--front-seats", ",".join(str(row) for row in civvis)]
        if self.wait == "cover":
            flags.append("--no-see-through")
        if self.sound in {key for key, _label in SOUNDS} and self.sound != SOUNDS[0][0]:
            flags += ["--cover-sound", self.sound]
        if self.fast:
            flags += ["--fast-turns", "--fast-animations"]
        if self.standard_mods:
            flags.append(STANDARD_MODS_FLAG)
        if self.bbs:
            flags.append(BBS_FLAG)
        return flags

    @classmethod
    def load(cls, path: Path) -> "Options":
        """The last choices, or the defaults: an unreadable or outdated file is
        the defaults, never an error at the first screen."""
        try:
            saved = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            return cls()
        if not isinstance(saved, dict):
            return cls()
        options = cls()
        allowed = {"opponents": {key for key, *_ in OPPONENTS},
                   "wait": {key for key, _ in WAITS}, "sound": {key for key, _ in SOUNDS},
                   "setup": {key for key, _ in SETUPS},
                   "difficulty": {key for key, _ in DIFFICULTIES},
                   "speed": {key for key, _ in GAME_SPEEDS},
                   "map_script": {key for key, _ in MAPS},
                   "map_size": {key for key, _ in MAP_SIZES}}
        for name, keys in allowed.items():
            if saved.get(name) in keys:
                setattr(options, name, saved[name])
        leader = saved.get("leader")
        if isinstance(leader, str) and (leader == RANDOM_LEADER
                                        or re.fullmatch(r"LEADER_[A-Z0-9_]+", leader)):
            options.leader = leader
        if isinstance(saved.get("fast"), bool):
            options.fast = saved["fast"]
        if isinstance(saved.get("standard_mods"), bool):
            options.standard_mods = saved["standard_mods"]
        if isinstance(saved.get("bbs"), bool):
            options.bbs = saved["bbs"]
        custom_install = saved.get("custom_install")
        if isinstance(custom_install, str) and custom_install.strip():
            options.custom_install = custom_install.strip()
        seats = saved.get("seats")
        known = set(SEAT_KEYS) | {FIRAXIS}
        if (isinstance(seats, list) and len(seats) == SEATS and all(s in known for s in seats)
                and any(s != FIRAXIS for s in seats)):
            options.seats = list(seats)
        crowded_seats = saved.get("crowded_seats")
        crowded_ai = set(FIRAXIS_CROWDED_DIFFICULTIES)
        crowded_known = set(SEAT_KEYS) | crowded_ai
        if (isinstance(crowded_seats, list) and len(crowded_seats) == CROWDED_OPPONENTS
                and all(s in crowded_known for s in crowded_seats[:SEATS])
                and crowded_seats[SEATS] in crowded_ai
                and any(s in AGENTS for s in crowded_seats[:SEATS])):
            options.crowded_seats = list(crowded_seats)
        return options

    def save(self, path: Path) -> None:
        try:
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(json.dumps(asdict(self), indent=2) + "\n", encoding="utf-8")
        except OSError:
            pass  # the choices are a convenience; the game does not wait on them


# ------------------------------------------------------- what the machine holds

@dataclass
class Snapshot:
    """One reading of the machine. Everything `derive` may look at."""

    #: The game's install folder, or None with `install_error` saying why.
    install: str | None = None
    install_error: str | None = None
    #: Whether the Steam client runs (macOS; None where it is not asked).
    steam: bool | None = None
    civ_running: bool = False
    #: The game's process, when the process table was asked (not in `selfcheck`).
    civ_pid: int | None = None
    #: The game finished loading its content since it started (Modding.log).
    menu_ready: bool = False
    #: The control mod is in the game's folder.
    mod_installed: bool = False
    #: This window's harness child: running, and its exit code once it ended.
    child_running: bool = False
    child_exit: int | None = None
    #: The harness wrote its install (`config.json` in the run folder).
    harness_installed: bool = False
    #: A harness this window did not start is playing (`current.json`).
    other_harness: str | None = None
    #: The game the person set up, as the game reported it (`hotseat_lobby`).
    lobby: dict | None = None
    civvis: list[int] = field(default_factory=list)
    problems: list[str] = field(default_factory=list)
    #: The newest `hotseat_turn` begin: {"turn", "player", "human"}.
    turn: dict | None = None
    #: What the harness said of a game Civ VI set up that CIVVIS cannot play
    #: (`game_verdict`): "not_hotseat", "not_loaded" or None.
    verdict: str | None = None
    #: The last lines of the harness's own log, for Details.
    log_tail: list[str] = field(default_factory=list)
    #: The harness's last record of how it ended (`summary.json` `reason`).
    ended_reason: str | None = None
    #: What the Single Player program is doing (`SINGLE_STATUS`), once it says.
    single: dict | None = None
    #: No reading has been taken yet: the window has only just opened.
    unread: bool = False
    #: The front lobby: this install carries it (the game's folder holds the
    #: menu script), and what the game has said of it since it started
    #: (`front_lobby`): "opened" (it is on the Hot Seat setup page), "declined"
    #: (it left the menu alone) or None; and how many rows it seated as CIVVIS
    #: once the settings were confirmed (None: not yet).
    front_installed: bool = False
    front: str | None = None
    front_seated: int | None = None
    #: The quick game: this install carries it (the setup page's and the
    #: staging room's scripts too), what the game has said of it (`quick_game`):
    #: "confirmed", "started", "confirm_yours" or "start_yours" (that press is
    #: left to the player), None; and the seconds since the page opened.
    quick_installed: bool = False
    quick: str | None = None
    front_opened_s: float | None = None
    #: Seconds since this window first saw the game finished loading.
    menu_ready_s: float | None = None
    #: The game has no start screen on record as accepted (`start_screen_owed`):
    #: it is waiting, or about to wait, for the player's Continue. And whether
    #: that is because the game was updated since (another version on record)
    #: rather than never started.
    start_screen: bool = False
    start_screen_update: bool = False
    #: Local availability of companion player mods (`player_mods.status_summary`),
    #: mapping registry name -> "subscribed" | "workshop" | "cached" | "missing".
    mods_ready: dict[str, str] = field(default_factory=dict)
    #: Active game ending (`victory` or player 0 / time `defeat`) from `events.jsonl`,
    #: cleared if the player continues into One More Turn or starts/loads a new game.
    game_result: dict | None = None
    #: Companion mod-fetch warnings logged by the harness (`⚠ player mod ...`).
    mod_warnings: list[str] = field(default_factory=list)
    #: Recent Hot Seat `.Civ6Save` files in Civ VI's Saves/Hotseat folder (idle only).
    recent_saves: list[dict] = field(default_factory=list)


@dataclass
class Want:
    """What the player asked for and what this window has done about it."""

    playing: bool = False
    #: The harness child was started for this Play.
    started: bool = False
    #: Whether this Play was started in "Resume a saved Hot Seat game" mode.
    resume: bool = False
    #: Whether it was started for a Single Player game (`SINGLE_SETUP`).
    single: bool = False
    #: Civ VI was open before this Play, and has to be started again (`restart`) or not
    #: (`theirs`): one that need not be is the player's to close, and stays closed.
    restart: bool = False
    theirs: bool = False
    #: When this window started the game, and how ("direct", "steam", None).
    launched_at: float | None = None
    launched_how: str | None = None
    #: When the process of the game this Play started was first seen, and
    #: whether it has been in front since (`Session.forward`).
    game_seen_at: float | None = None
    game_front: bool = False
    #: The game is running and is not the program in front (`BEHIND_NOTICE`).
    game_behind: bool = False
    #: Stop was pressed and the harness has not ended yet.
    stopping: bool = False
    #: A finished Play: how it ended, in the harness's words, or a failure. Both
    #: when a failure ended a Single Player game that CIVVIS was playing.
    ended: str | None = None
    failure: str | None = None
    now: float = 0.0


@dataclass(frozen=True)
class View:
    """One screen: what it is called, what it says and what can be pressed."""

    phase: str
    title: str
    body: str
    steps: tuple[str, ...] = ()
    #: (label, action) pairs; actions are the `App.act` names.
    primary: tuple[str, str] | None = None
    secondary: tuple[str, str] | None = None
    #: Something is under way with nothing for the player to do: a moving bar.
    busy: bool = False
    #: "plain", "good" (the player's move) or "warn".
    tone: str = "plain"
    #: The options are shown and can be changed.
    options: bool = False
    #: Said above everything else on the screen, in the title's size.
    notice: str = ""


LOBBY_STEPS = (
    "In the main menu choose Multiplayer, then Hot Seat.",
    "Pick the map, speed and anything else you like, then Confirm Settings.",
    "The first row is you. Add a player for each opponent CIVVIS should play and "
    "set it to Human (up to five). Rows left as AI are Civ VI's own AI.",
    "Press Start Game.",
)


#: The last step once CIVVIS's rows are seated by the game itself.
FRONT_START = ("Press Start Game. The rows named CIVVIS are your opponents; to have "
               "Civ VI's own AI in a row instead, switch that row to AI.")

#: Steps shown when resuming a saved Hot Seat game.
RESUME_OPENED_STEPS = (
    "Click Load Game, pick your saved Hot Seat game, and load it.",
    "Press Start Game. CIVVIS automatically resumes every Human opponent seat.",
)
RESUME_LOBBY_STEPS = (
    "In the main menu choose Multiplayer, then Hot Seat.",
    "Click Load Game, pick your saved Hot Seat game, and press Start Game.",
)

#: A Single Player game, from the main menu.
SINGLE_STEPS = (
    "Open Single Player. Choose Create Game or Load Game. Saves keep their original bonuses.",
    "With CIVVIS AI fix, pick your lineup under Choose AI. In Advanced Setup → CIVVIS bonuses, "
    "keep Match game difficulty or pick a level (try Lv 4 with no bonuses first for zero AI "
    "cheats, or scale up to Lv 10, in the Ancient Era or later eras).",
    "Press Start Game. After turn 1, open Reports → Global (top-right toolbar in Civ VI) and "
    "check for CIVVIS app (or CIVVIS active). To join a game already in progress, save it and "
    "load it again.",
)

VICTORY_LABELS = {
    "VICTORY_SCIENCE": "Science Victory",
    "VICTORY_CULTURE": "Culture Victory",
    "VICTORY_RELIGIOUS": "Religious Victory",
    "VICTORY_CONQUEST": "Domination Victory",
    "VICTORY_DIPLOMATIC": "Diplomatic Victory",
    "VICTORY_SCORE": "Score Victory",
    "VICTORY_TECHNOLOGY": "Science Victory",
}

_LEADER_NAMES_CACHE: dict[str, str] | None = None


def _leader_names_cached() -> dict[str, str]:
    global _LEADER_NAMES_CACHE
    if _LEADER_NAMES_CACHE is None:
        _LEADER_NAMES_CACHE = dict(load_leaders())
    return _LEADER_NAMES_CACHE


def _pretty_game_type(raw: str | None, prefix: str) -> str:
    if not raw or not isinstance(raw, str):
        return ""
    cleaned = raw.removeprefix(prefix).replace("_", " ").strip()
    return cleaned.title() if cleaned else ""


def opponent_label(snapshot: Snapshot, seat: int | None) -> str:
    """Friendly label for the CIVVIS opponent currently taking its turn, or ""."""
    if seat is None or not isinstance(snapshot.lobby, dict):
        return ""
    players = snapshot.lobby.get("players") or []
    entry = next((p for p in players if isinstance(p, dict) and p.get("id") == seat), None)
    if not entry:
        return ""
    leader_type = entry.get("leader")
    civ_type = entry.get("civ")
    name = str(entry.get("name") or "").strip()
    leader_display = ""
    if isinstance(leader_type, str) and leader_type:
        leader_display = _leader_names_cached().get(leader_type, "")
        if not leader_display:
            leader_display = _pretty_game_type(leader_type, "LEADER_")
            civ_pretty = _pretty_game_type(civ_type, "CIVILIZATION_")
            if civ_pretty:
                leader_display = f"{leader_display} ({civ_pretty})"
    elif isinstance(civ_type, str) and civ_type:
        leader_display = _pretty_game_type(civ_type, "CIVILIZATION_")
    if name and name.upper() != "CIVVIS" and leader_display and name not in leader_display:
        return f"{leader_display} [{name}]"
    return leader_display or (name if name and name.upper() != "CIVVIS" else "")


def game_over_summary(snapshot: Snapshot) -> tuple[str, str, str]:
    """(title, body, tone) for a finished game while Civilization VI stays open."""
    result = snapshot.game_result or {}
    kind = result.get("kind")
    turn = result.get("turn")
    turn_text = f" on Turn {turn}" if turn is not None else ""
    if kind == "victory":
        vtype = str(result.get("victory_type") or "")
        vlabel = VICTORY_LABELS.get(vtype) or _pretty_game_type(vtype, "VICTORY_") or "Victory"
        team = result.get("team")
        players = (snapshot.lobby or {}).get("players") or []
        human_entry = next((p for p in players if isinstance(p, dict) and p.get("id") == 0), {})
        human_team = human_entry.get("team", 0)
        won = team is not None and team == human_team
        if won:
            return (f"Victory! ({vlabel})",
                    f"You won a {vlabel}{turn_text}. You can click One More Turn in "
                    "Civilization VI, or stop CIVVIS here.",
                    "good")
        return (f"Game over ({vlabel})",
                f"Another civilization achieved a {vlabel}{turn_text}. You can click "
                "One More Turn in Civilization VI, or stop CIVVIS here.",
                "plain")
    if result.get("defeat_type") == "DEFEAT_TIME":
        return ("Game over (Turn limit)",
                f"The game reached its turn limit{turn_text}. You can click One More Turn "
                "in Civilization VI, or stop CIVVIS here.",
                "plain")
    return ("Defeat",
            f"Your civilization was defeated{turn_text}. You can start a new game or "
            "stop CIVVIS here.",
            "warn")


def lobby_steps(opened: bool, seated: int | None) -> tuple[str, ...]:
    """What is left for the player to do in the game: `LOBBY_STEPS` less what
    the front lobby did. `opened`: the game is on the Hot Seat setup page;
    `seated`: how many rows it made CIVVIS's (None: the settings are not
    confirmed yet, and with the page opened they will be)."""
    steps = [] if opened else [LOBBY_STEPS[0]]
    steps.append(LOBBY_STEPS[1])
    if seated or (opened and seated is None):
        steps.append(FRONT_START)
    else:
        steps += LOBBY_STEPS[2:]
    return tuple(steps)


def front_lobby(lines, state: tuple[str | None, int | None] = (None, None),
                ) -> tuple[str | None, int | None]:
    """`Snapshot.front` and `front_seated` after these lines of the game's
    Automation.log, from what they were. The words are CivvisFrontLobby.lua's."""
    front, seated = state
    for line in lines:
        at = line.find(FRONT_MARK)
        if at < 0:
            continue
        said = line[at + len(FRONT_MARK):].strip()
        if said.startswith("loaded") and " role=" in said:
            continue  # the quick game's other two copies: `quick_game` reads them
        if said.startswith("loaded ok=true"):
            front, seated = None, None  # a front end that has just loaded
        elif said.startswith(("loaded", "first show", "page ok=false")):
            front = "declined"
        elif said.startswith("page ok=true"):
            front = "opened"
        elif said.startswith("seats"):
            count = re.match(r"seats ok=true seated=(\d+)", said)
            seated = int(count.group(1)) if count else 0
    return front, seated


def quick_game(lines, state: str | None = None) -> str | None:
    """`Snapshot.quick` after these lines of the game's Automation.log, from
    what it was. The words are CivvisFrontLobby.lua's (`presser` and `seat`)."""
    for line in lines:
        at = line.find(FRONT_MARK)
        if at < 0:
            continue
        said = line[at + len(FRONT_MARK):].strip()
        if said.startswith("loaded"):
            if " role=" not in said:
                state = None  # a front end that has just loaded
            elif not said.startswith("loaded ok=true"):
                state = "confirm_yours"  # a copy that could not hook its script
        elif said.startswith("confirm ok=true"):
            state = "confirmed"
        elif said.startswith("start ok=true"):
            state = "started"
        elif said.startswith(("confirm declined", "confirm ok=false")):
            state = "confirm_yours"
        elif said.startswith(("start declined", "start ok=false")):
            state = "start_yours"
    return state


def own_front_lines(lines, armed: int | None, mine: bool = False) -> tuple[list[str], bool]:
    """The front lobby's lines that THIS install wrote, and whether the last
    "loaded" line read was its own. Automation.log is not this launch's until
    the game writes to it again: the last session's lines, megabytes of them,
    can still be there when the window first looks. Each "loaded" line names
    its install (`armed=`, the install's `FrontLobbyAt`), so what follows
    another install's is left out. `armed` None: every line counts."""
    kept = []
    for line in lines:
        at = line.find(FRONT_MARK)
        if at < 0:
            continue
        said = line[at + len(FRONT_MARK):].split()
        if said[:1] == ["loaded"]:
            mine = armed is None or f"armed={armed}" in said
        if mine or armed is None:
            kept.append(line)
    return kept, mine


def game_verdict(line: str) -> str | None:
    """Whether a line of the harness's log says Civ VI set up a game CIVVIS
    cannot play (`civ6_hotseat.modding_verdict`; the test holds this to its
    text): "not_hotseat", "not_loaded", or None."""
    if "CIVVIS plays only Hot Seat games" in line:
        return "not_hotseat"
    if "without the CIVVIS mod" in line:
        return "not_loaded"
    return None


def failure_kind(text: str) -> str:
    """What a failed start was, from the harness's output: "permission",
    "busy" (another run holds the game), "broken" (the download lacks its
    decider) or "other"."""
    lowered = text.lower()
    if ("operation not permitted" in lowered or "permission denied" in lowered
            or "permissionerror" in lowered or "access is denied" in lowered):
        return "permission"
    if ("another run holds civ vi" in lowered or "another civvis" in lowered
            or "exit code 6" in lowered):
        return "busy"
    if "no civvis_orders binary" in lowered:
        return "broken"
    return "other"


_BOILERPLATE_LAST_RE = re.compile(
    r"^(?:\[[\d:]+\]\s*)?(?:done\s*\(|record in\s+|stopping:)", re.IGNORECASE,
)


def last_line(text: str) -> str:
    """The last meaningful thing a failed harness said, skipping trailing exit boilerplate."""
    lines = [line.strip() for line in text.splitlines() if line.strip()]
    if not lines:
        return "it ended without saying why"
    for line in reversed(lines):
        if not _BOILERPLATE_LAST_RE.match(line):
            return line
    return lines[-1]


def checks_text(snapshot: Snapshot, single: bool) -> str:
    """The line of what was found, at the window's foot. Single Player has an add-on of its
    own, which its program puts in before it says anything (`SINGLE_STATUS`): the Hot Seat
    mod (`mod_installed`) is never added for it, and is not what a player waits for."""
    if snapshot.install is None:
        return ""
    marks = ["Civilization VI found"]
    if snapshot.steam is False:
        marks.append("Steam is not running")
    if single:
        # The last run's status stays on disk even after Remove. A stopped
        # process can also leave a stale "playing" record behind.
        if snapshot.child_running and (snapshot.single or {}).get("phase") in ("restart", "ready", "playing"):
            marks.append("CIVVIS added for Single Player")
    else:
        marks.append("CIVVIS mod added" if snapshot.mod_installed else "CIVVIS mod not added yet")
    return "   ·   ".join(marks)


def ended_text(reason: str | None, mod_installed: bool, civ_running: bool,
               single: bool = False) -> str:
    """How a Play ended, for a person, from the harness's `reason`."""
    reason = reason or ""
    if single and not reason.startswith("Civ VI closed"):
        return ("Civilization VI's own AI plays your opponents from here. Save and reload with "
                "CIVVIS AI fix enabled to switch to the built-in mod engine, or press Play and "
                "load your game again to have this app take them back.")
    if reason.startswith("Civ VI closed"):
        said = "Civilization VI was closed, so CIVVIS stopped with it."
    elif reason.startswith("another game"):
        said = ("Civilization VI started a different game, so CIVVIS stopped: its orders "
                "belonged to the first one. Press Play to have it join a new game.")
    elif reason.startswith("stopped"):
        said = "Every seat in your game is a person's again."
    elif reason.startswith("game over") or reason.startswith("finished"):
        said = "That game is over."
    else:
        said = "Press Play again whenever you like."
    if mod_installed and civ_running:
        said += (" Its mod stays inside Civilization VI until you quit the game, and does "
                 "nothing by itself.")
    return said


def seat_count(snapshot: Snapshot) -> str:
    count = len(snapshot.civvis)
    return f"{count} opponent{'' if count == 1 else 's'}"


def starting_screen(snapshot: Snapshot, want: Want, stop: tuple[str, str]) -> View | None:
    """Civilization VI is not at its main menu yet; None once it is."""
    since = None if want.launched_at is None else want.now - want.launched_at
    if not snapshot.civ_running:
        if since is not None and since < LAUNCH_LATE_S:
            return View("launching", "Starting Civilization VI",
                        "This takes a minute or two. If a launcher window appears, "
                        "press PLAY in it.", secondary=stop, busy=True)
        return View("closed", "Start Civilization VI",
                    "CIVVIS is ready and waiting for the game. Start Civilization VI "
                    "here, or from Steam as you always do."
                    if since is None or sys.platform != "win32" else
                    "The game has not started. If Steam is asking to stream it from "
                    "another computer, press Cancel there. Then start it here.",
                    primary=("Start Civilization VI", "launch"), secondary=stop)
    if not snapshot.menu_ready:
        late = since is not None and since > LOAD_LATE_S
        return View("loading", "Civilization VI is loading",
                    ("This takes a minute or two." if not late else
                     "Still loading. If macOS is showing a message that Civilization VI "
                     "is damaged or cannot be opened, press Cancel there, open System "
                     "Settings, Privacy & Security, and choose Open Anyway."
                     if sys.platform == "darwin" else
                     "Still loading, which a slow PC can take. If Civilization VI is "
                     "already at its main menu or in a game, CIVVIS cannot hear it: quit "
                     "Civilization VI, press Stop CIVVIS here, then Play again."),
                    secondary=stop, busy=True, tone="warn" if late else "plain")
    return None


def _bonus_name(level: int | None) -> str:
    names = ai_bonuses.PICKER_NAMES
    return names[level - 1] if type(level) is int and 1 <= level <= len(names) else ""


def single_screen(snapshot: Snapshot, want: Want, stop: tuple[str, str]) -> View:
    """The screen of a Single Player game, once its program is up (`SINGLE_STATUS`)."""
    now = snapshot.single or {}
    if now.get("phase") == "restart" and snapshot.civ_running:
        focus = ("Switch to Civ VI", "focus_civ") if snapshot.civ_pid is not None else None
        return View("single_restart", "Quit Civilization VI and start it again",
                    "It was already open when CIVVIS was added, and it only looks for add-ons "
                    "while it starts. Save your game and quit from its own menu (Exit to "
                    "Desktop): CIVVIS then starts it again by itself.",
                    primary=focus, secondary=stop, tone="warn")
    if now.get("phase") == "playing" and snapshot.civ_running:
        seats, turn = now.get("seats") or [], now.get("turn")
        if now.get("all_defeated"):
            return View("single_none", "All CIVVIS opponents have been defeated",
                        "Keep this window open if you want CIVVIS to play any opponent that returns to the game.",
                        secondary=stop)
        if not seats:
            return View("single_none", "CIVVIS has no opponent in this game",
                        "Choose AI gives this game's computer players to Civilization VI's own "
                        "AI. Start a game with another choice and CIVVIS joins it by itself.",
                        secondary=stop, tone="warn")
        opponents = "your computer opponent" if len(seats) == 1 else f"your {len(seats)} computer opponents"
        levels = now.get("levels") or {}

        def name(level):
            label = _bonus_name(level)
            if label and level == 4 and now.get("requested") == 4:
                label += " with no bonuses" if now.get("fair_prince") else " with Firaxis bonuses"
            return label

        selected = name(now.get("requested"))
        # Older saves can have different levels. Only living opponents count.
        reported = {name(levels.get(str(seat))) for seat in seats}
        known = reported - {""}
        detail = ""
        if len(known) > 1:
            detail = "CIVVIS opponents reported different bonus levels."
        elif selected and known and selected not in known:
            detail = f"You selected {selected}. The game reported {next(iter(known))}."
        elif now.get("bonus_error"):
            detail = f"The game could not verify {selected or 'the selected bonuses'} for every opponent."
        if detail:
            return View("single_playing", "Check CIVVIS bonuses",
                        f"Turn {turn}. {detail} To change bonuses, start a new game "
                        "with the standard starting rules.", secondary=stop, tone="warn")
        if now.get("pending_units"):
            return View("single_playing", "Waiting for room for bonus units",
                        f"Turn {turn}. CIVVIS plays {opponents}. The game will retry "
                        "each turn until there is space.",
                        secondary=stop, tone="warn")
        confirmed = ""
        if "" not in reported:
            # Older Workshop saves report the level even when a unit is still waiting.
            confirmed = f" CIVVIS bonus level confirmed at {next(iter(known))}."
        elif selected:
            confirmed = f" Checking {selected} as each opponent takes a turn."
        return View("single_playing", "CIVVIS is playing your opponents",
                    f"Turn {turn}. CIVVIS plays {opponents}.{confirmed} Keep this window open. "
                    "Save, load or start another game as usual.",
                    secondary=stop, tone="good")
    return (starting_screen(snapshot, want, stop)
            or View("single_ready", "Start your Single Player game", "In Civilization VI:",
                    steps=SINGLE_STEPS, secondary=stop))


def derive(snapshot: Snapshot, want: Want) -> View:
    """The screen for this reading of the machine. Pure: no clock, no files."""
    view = derive_screen(snapshot, want)
    if (want.game_behind and want.playing and want.started and snapshot.civ_running
            and want.failure is None and want.ended is None):
        # Whatever the screen says, the player cannot see the game it is about.
        return replace(view, notice=BEHIND_NOTICE)
    return view


def derive_screen(snapshot: Snapshot, want: Want) -> View:
    """`derive` before what is said of where the game's window is."""
    stop = ("Stop CIVVIS", "stop")
    if snapshot.unread:
        # The first reading takes a moment (it starts a `ps` and imports the
        # harness). Until it is in, nothing is known: saying "not found" here
        # was the first thing every player saw (live trace, 2026-12-01).
        return View("checking", "Looking for Civilization VI", "One moment.", busy=True)
    if snapshot.install is None:
        return View("missing", "Civilization VI was not found",
                    "CIVVIS plays inside Sid Meier's Civilization VI from Steam, with the "
                    "Gathering Storm expansion. Install it from Steam, start it once, and "
                    "then look again — or locate your install folder directly.",
                    primary=("Look again", "refresh"),
                    secondary=("Locate Civilization VI...", "locate"), tone="warn")
    if want.failure is not None:
        if want.ended is not None:
            return View("gave_up", "CIVVIS stopped playing",
                        f"{want.ended.rstrip('.')}. {ended_text(want.ended, False, True, True)} If this "
                        "computer is short of memory, close other programs first.",
                        primary=("Play again", "play"), secondary=("Show details", "details"),
                        tone="warn")
        kind = failure_kind(want.failure)
        if kind == "permission" and sys.platform == "darwin":
            return View("permission", "macOS needs your permission",
                        "CIVVIS adds its mod inside the Civilization VI app, and macOS asks "
                        "before one app changes another. Open System Settings, go to "
                        "Privacy & Security, then App Management, and switch CIVVIS on. "
                        "macOS then offers Quit & Reopen: choose it, and press Play when "
                        "CIVVIS comes back.", primary=("Try again", "play"),
                        secondary=("Open System Settings", "settings"), tone="warn")
        if kind == "permission":
            return View("permission", "CIVVIS could not write its mod folder",
                        "Windows refused writes to both the Steam DLC folder and your "
                        "Documents Mods folder (or an existing DLC copy is locked). Allow "
                        "CIVVIS in Windows Security (Controlled Folder Access), or close "
                        "this window, right-click CIVVIS, choose Run as administrator, and "
                        "press Play again.", primary=("Try again", "play"), tone="warn")
        if kind == "busy":
            return View("busy", "CIVVIS is already running",
                        "Another CIVVIS is holding Civilization VI on this computer. Close "
                        "it, then try again.", primary=("Try again", "play"), tone="warn")
        if kind == "broken":
            return View("broken", "This download is incomplete",
                        "The program that decides CIVVIS's moves is missing from this "
                        "copy. Download CIVVIS again and open the new copy.",
                        secondary=("Help", "help"), tone="warn")
        return View("failed", "CIVVIS could not start",
                    last_line(want.failure), primary=("Try again", "play"),
                    secondary=("Show details", "details"), tone="warn")
    if not want.playing:
        if (snapshot.other_harness or "").startswith("single-"):
            # `civ6_solo.py --person` names its own runs so: started with Civ VI
            # (`start_with_civ.py`) or from a terminal, and no window's.
            return View("other", "CIVVIS is already playing",
                        "It is running beside Civilization VI and plays the computer opponents of "
                        "your Single Player games. It needs nothing from this window, and ends "
                        "when you quit the game. For a Hot Seat game, stop it here first.",
                        primary=("Look again", "refresh"),
                        secondary=("Stop that CIVVIS", "stop_other"))
        if snapshot.other_harness:
            return View("other", "CIVVIS is already playing",
                        f"A game is being played from another window ({snapshot.other_harness}). "
                        "This one stays out of its way. If that window is gone, stop its "
                        "CIVVIS here: Civilization VI and the game stay as they are.",
                        primary=("Look again", "refresh"),
                        secondary=("Stop that CIVVIS", "stop_other"))
        if want.ended is not None:
            return View("stopped", "CIVVIS has stopped",
                        ended_text(want.ended, snapshot.mod_installed and not want.single,
                                   snapshot.civ_running, want.single),
                        primary=("Play again", "play"), options=True)
        return View("ready", "Play Civilization VI against CIVVIS",
                    "Press Play. CIVVIS adds itself to Civilization VI (normal rules, no modded "
                    "units or balance changes), starts the game, and plays every opponent you "
                    "seat it in with zero hidden cheats. Your own turns play like single player.",
                    primary=("Play", "play"), options=True)
    # The player pressed Play.
    if want.stopping:
        return View("stopping", "Stopping CIVVIS",
                    "Civilization VI and your game stay as they are.", busy=True)
    if not want.started:
        if snapshot.civ_running and not want.single:
            focus = ("Switch to Civ VI", "focus_civ") if snapshot.civ_pid is not None else None
            return View("quit_civ", "Quit Civilization VI first",
                        "The game only looks for add-ons while it starts. Quit it from its "
                        "own menu (Exit to Desktop) and this carries on by itself.",
                        primary=focus, secondary=("Cancel", "cancel"), busy=True)
        return View("installing", "Adding CIVVIS to Civilization VI",
                    "Setting up CIVVIS and any selected Civ VI mods. The first time may take "
                    "a moment while Steam fetches missing mods.", busy=True)
    if not snapshot.harness_installed:
        return View("installing", "Adding CIVVIS to Civilization VI",
                    "Setting up CIVVIS and any selected Civ VI mods. The first time may take "
                    "a moment while Steam fetches missing mods.", secondary=stop, busy=True)
    if want.single:
        return single_screen(snapshot, want, stop)
    if snapshot.lobby is None:
        coming = starting_screen(snapshot, want, stop)
        if coming is not None:
            return coming
        if snapshot.verdict == "not_loaded":
            return View("restart_civ", "Quit Civilization VI and start it again",
                        "That game started without CIVVIS, because Civilization VI was "
                        "already open when CIVVIS was added. Quit the game completely "
                        "(Exit to Desktop), then start it again from here.",
                        secondary=stop, tone="warn")
        if snapshot.verdict == "not_hotseat":
            return View("wrong_mode", "That was not a Hot Seat game",
                        "CIVVIS plays only Hot Seat games. Go back to the main menu, then:",
                        steps=LOBBY_STEPS, secondary=stop, tone="warn")
        if snapshot.start_screen and snapshot.front is None and snapshot.front_seated is None:
            # Nothing of CIVVIS's runs until the main menu, and the main menu
            # comes after this screen. Said for as long as the game has it on
            # record as not accepted, however long the player takes.
            when = ("After an update of the game" if snapshot.start_screen_update
                    else "The first time it runs")
            return View("start_screen", "Press Continue in Civilization VI",
                        f"{when}, Civilization VI stops on its own start "
                        "screen. When you see it, press Continue there. CIVVIS carries on "
                        "from the main menu by itself.", secondary=stop, busy=True)
        if (snapshot.front_installed and snapshot.front is None
                and snapshot.front_seated is None
                and (snapshot.menu_ready_s or 0.0) < FRONT_LATE_S):
            # The game's menu is not usable the moment its content is loaded
            # (live trace, 2026-12-01: the steps came 40 s early). With the
            # front lobby it says when it is: it opens the page.
            late = (snapshot.menu_ready_s or 0.0) >= START_SCREEN_HINT_S
            return View("opening", "Opening the Hot Seat setup page",
                        "Civilization VI goes there by itself. One moment."
                        + (" " + START_SCREEN_HINT if late else ""),
                        secondary=stop, busy=True)
        opened = snapshot.front == "opened"
        yours = snapshot.quick in ("confirm_yours", "start_yours")
        quick_active = snapshot.quick in ("confirmed", "started")
        if (snapshot.quick_installed and opened and not yours
                and (quick_active or (snapshot.front_opened_s or 0.0) < QUICK_LATE_S)):
            # The game says each press it makes, and each it leaves, within
            # seconds; silence past `QUICK_LATE_S` and the steps are shown.
            # Once confirmed or started, map generation on Large/Huge or BBS
            # maps can legitimately exceed `QUICK_LATE_S` — stay on "quick".
            quick_body = (
                "Civilization VI is generating the map and starting your game. "
                "Nothing to press."
                if snapshot.quick == "started"
                else "Civilization VI is setting up your Hot Seat game and starting it "
                     "by itself. Nothing to press."
            )
            return View("quick", "Starting your game", quick_body,
                        secondary=stop, busy=True)
        if want.resume:
            if opened:
                return View("setup", "Load your saved game",
                            "Civilization VI is on its Hot Seat setup page:",
                            steps=RESUME_OPENED_STEPS, secondary=stop)
            unheard = snapshot.front_installed and snapshot.front is None
            return View("lobby", "Load your saved game",
                        START_SCREEN_HINT + " Otherwise, in Civilization VI:" if unheard
                        else "In Civilization VI:", steps=RESUME_LOBBY_STEPS, secondary=stop)
        steps = lobby_steps(opened, snapshot.front_seated)
        if snapshot.quick == "start_yours" and snapshot.front_seated:
            steps = (FRONT_START,)  # the settings are confirmed: one press is left
        if steps == LOBBY_STEPS:
            # With the front lobby installed, these steps mean the game never
            # said it reached its menu: a start screen this window could not
            # foresee is one reason, and the first thing to look for.
            unheard = snapshot.front_installed and snapshot.front is None
            return View("lobby", "Set up your game",
                        START_SCREEN_HINT + " Otherwise, in Civilization VI:" if unheard
                        else "In Civilization VI:", steps=steps, secondary=stop)
        return View("setup", "Set up your game",
                    "Civilization VI is on its Hot Seat setup page:"
                    if opened and snapshot.front_seated is None else "In Civilization VI:",
                    steps=steps, secondary=stop)
    if not snapshot.civvis:
        return View("problem", "CIVVIS has no seat in this game",
                    " ".join(snapshot.problems) or
                    "Only your row is Human. Quit to the main menu and set the Hot Seat "
                    "game up again with at least one more player set to Human.",
                    secondary=stop, tone="warn")
    if snapshot.game_result is not None:
        title, body, tone = game_over_summary(snapshot)
        return View("game_over", title, body, secondary=stop, tone=tone)
    notes = (" " + " ".join(snapshot.problems)) if snapshot.problems else ""
    turn = snapshot.turn
    if turn is None:
        return View("starting", "The game is starting",
                    f"CIVVIS plays {seat_count(snapshot)}.{notes}", secondary=stop, busy=True)
    number = turn.get("turn")
    if turn.get("human"):
        return View("your_turn", "Your turn",
                    f"Turn {number}. CIVVIS plays {seat_count(snapshot)} and waits for you "
                    f"to end your turn.{notes}", secondary=stop, tone="good")
    seat = turn.get("player")
    place = (f", opponent {snapshot.civvis.index(seat) + 1} of {len(snapshot.civvis)}"
             if seat in snapshot.civvis and len(snapshot.civvis) > 1 else "")
    who = opponent_label(snapshot, seat)
    after = (f"{who} is moving — your turn comes back by itself."
             if who else "Your turn comes back by itself.")
    return View("civvis_turn", "CIVVIS is playing",
                f"Turn {number}{place}. {after}{notes}",
                secondary=stop, busy=True)


# --------------------------------------------------------- reading the machine

def backend():
    """The harness's own modules, screen-free: (civ6_env, civ6_hotseat,
    launcher, install). Imported on first use, off the window's thread: the
    harness imports the whole live-play toolchain."""
    os.environ["CIVVIS_SCREEN_FREE"] = "1"
    import civ6_env as env  # noqa: PLC0415
    import civ6_hotseat as hotseat  # noqa: PLC0415
    from civ6_control import install as modinstall  # noqa: PLC0415
    from civ6_control import launcher  # noqa: PLC0415
    return env, hotseat, launcher, modinstall


def harness_program(frozen: bool | None = None, windows: bool | None = None,
                    program: str | None = None) -> list[str]:
    """The harness as a child process is started. Frozen on Windows it is the
    console program beside the window's own (a windowed program has no
    standard output for the harness and its workers to write to)."""
    frozen = FROZEN if frozen is None else frozen
    windows = os.name == "nt" if windows is None else windows
    program = program or sys.executable
    if not frozen:
        return [program, str(HERE / "civvis_hotseat_app.py")]
    console = os.path.join(os.path.dirname(program), CONSOLE_PROGRAM)
    return [console if windows and os.path.isfile(console) else program]


def harness_command(options: Options, tag: str) -> list[str]:
    if options.setup == SINGLE_SETUP:
        return [*harness_program(), SINGLE_PLAYER_COMMAND, "--tag", tag]
    return [*harness_program(), MANUAL_LOBBY, "--tag", tag, "--no-notify", *options.flags()]


def new_tag(runs: Path | None = None) -> str:
    base = "hotseat-" + datetime.now(timezone.utc).strftime("%Y%m%dT%H%M%SZ")
    if runs is None or not (runs / base).exists():
        return base
    for suffix in range(2, 100):
        candidate = f"{base}-{suffix}"
        if not (runs / candidate).exists():
            return candidate
    return f"{base}-{os.getpid()}"


def game_version(install: Path) -> str | None:
    """The running game's version as it writes it on accepting its start screen.

    Read from the macOS install's own `App.json` (`GAME_VERSION_FILE`); None
    where there is no such file (Windows) or it does not say.
    """
    try:
        text = (install / GAME_VERSION_FILE).read_text(encoding="utf-8", errors="replace")
    except OSError:
        return None
    said = dict(re.findall(r'"App\.(WinProductVersion|WinProductVersionStr)"\s*:\s*"([^"]*)"', text))
    number, build = said.get("WinProductVersion"), said.get("WinProductVersionStr")
    return f"{number} {build}" if number and build else None


#: Not read yet (None is an answer: this install does not say).
_UNREAD = object()


def start_screen_record(options: Path) -> str:
    """The version whose start screen was accepted, as the game keeps it; "" for none."""
    try:
        text = options.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return ""
    for line in text.splitlines():
        name, _, value = line.partition(" ")
        if name == START_SCREEN_OPTION:
            return value.strip()
    return ""


def start_screen_owed(options: Path, version: str | None = None) -> bool:
    """Whether the game will stop on its start screen for the player's Continue.

    True when `UserOptions.txt` records no accepted version: the file is not
    there yet (the game has never run) or its `CopyrightAccept` is empty. The
    game writes the version the moment Continue is pressed. An older version on
    record also stops the game: known when the running game's `version` is
    (`game_version`), and otherwise left to `START_SCREEN_HINT_S`.
    """
    record = start_screen_record(options)
    return not record or (version is not None and record != version)


def menu_ready(log: Path, markers: tuple[str, ...], since: float | None) -> bool:
    """Whether the running game finished loading: its Modding.log, written
    since `since` (when this window started the game; None: whenever), holds
    the line the front end writes once its content is configured."""
    try:
        if since is not None and log.stat().st_mtime < since - 1.0:
            return False
        text = log.read_text(encoding="utf-8", errors="replace")
    except OSError:
        return False
    return any(marker in text for marker in markers)


def _strip_log_stamp(line: str) -> str:
    return re.sub(r"^\[[\d:]+\]\s*", "", line.strip())


def _windows_steam_running(env) -> bool | None:
    """Fast Toolhelp32 Steam check on Windows; None on other platforms or failure."""
    if sys.platform != "win32" or os.name != "nt":
        return None
    try:
        return any(name.lower() == "steam.exe" for _pid, name in env.windows_processes())
    except Exception:  # noqa: BLE001 - advisory only
        return None


class Reader:
    """Reads the machine into `Snapshot`s. One instance per window; `run_dir`,
    `child` and `launched_wall` are set by the window as it starts things."""

    def __init__(self) -> None:
        self._lock = threading.Lock()
        self._generation = 0
        self.run_dir: Path | None = None
        self.child: subprocess.Popen | None = None
        self.launched_wall: float | None = None
        #: Asked instead of the process table when set (`selfcheck`, which must
        #: pass on a machine where somebody's game is running).
        self.game_running = None
        self._journal = None
        self._journal_dir: Path | None = None
        self._lobby: dict | None = None
        self._turn: dict | None = None
        self._result: dict | None = None
        self._log_at = 0
        self._verdict: str | None = None
        self._mod_warnings: list[str] = []
        self._menu_ready_at: float | None = None
        #: The game's own version (read once), and when a start screen owed to
        #: an update was first seen in this launch.
        self._version: object = _UNREAD
        self._start_screen_at: float | None = None
        self._said = Follower()
        self._front: tuple[str | None, int | None] = (None, None)
        self._front_mine = False
        self._armed: tuple[float, int | None] | None = None
        self._quick: str | None = None
        self._opened_at: float | None = None
        #: (pid, whether it is a harness, when its command line was read).
        self._harness: tuple[int, bool, float] | None = None
        #: (monotonic timestamp, {mod_name: state}) cached from `player_mods`.
        self._mods_ready: tuple[float, dict[str, str]] | None = None
        #: (monotonic timestamp, [save_info, ...]) cached from Saves/Hotseat.
        self._recent_saves: tuple[float, list[dict]] | None = None

    def reset_session(self) -> None:
        """Clear all per-Play state atomically before starting a fresh Play."""
        with self._lock:
            self._generation += 1
            self.child = None
            self.run_dir = None
            self.launched_wall = None
            self._journal = None
            self._journal_dir = None
            self._lobby = None
            self._turn = None
            self._result = None
            self._log_at = 0
            self._verdict = None
            self._mod_warnings = []
            self._menu_ready_at = None
            self._start_screen_at = None
            self._said = Follower()
            self._front = (None, None)
            self._front_mine = False
            self._armed = None
            self._quick = None
            self._opened_at = None

    def set_child(self, child: subprocess.Popen, run_dir: Path) -> None:
        with self._lock:
            self.child = child
            self.run_dir = run_dir

    def set_launched(self, wall: float) -> None:
        with self._lock:
            self.launched_wall = wall

    def clear_child(self) -> None:
        with self._lock:
            self.child = None

    def invalidate_caches(self) -> None:
        """Force immediate re-check of install version, mods, and saves on next read."""
        with self._lock:
            self._version = _UNREAD
            self._mods_ready = None
            self._recent_saves = None

    def read(self) -> Snapshot:
        env, hotseat, launcher, modinstall = backend()
        with self._lock:
            gen = self._generation
            child = self.child
            run_dir = self.run_dir
            launched_wall = self.launched_wall
            in_game = self._lobby is not None and run_dir is not None and self._journal_dir == run_dir
        snapshot = Snapshot()
        try:
            snapshot.install = str(env.install_dir())
        except SystemExit as missing:
            snapshot.install_error = str(missing)
            return snapshot
        if self.game_running:
            snapshot.civ_running = bool(self.game_running())
        else:
            pids = env.game_pids()
            snapshot.civ_running = bool(pids)
            snapshot.civ_pid = pids[0] if pids else None
        if not (in_game and snapshot.civ_running):
            if sys.platform == "darwin":
                snapshot.steam = launcher.steam_running()
            elif sys.platform == "win32":
                snapshot.steam = _windows_steam_running(env)
        try:
            from civ6_control import workshop  # noqa: PLC0415
            # The DLC install, or a Workshop copy (subscribed or sideloaded),
            # which the harness hands its settings to instead of installing.
            snapshot.mod_installed = (modinstall.mod_present()
                                      or workshop.copy_in_use() is not None)
            snapshot.front_installed = (snapshot.mod_installed and (
                modinstall.install_dir() / modinstall.FRONT_MENU).is_file())
            snapshot.quick_installed = snapshot.front_installed and all(
                (modinstall.install_dir() / name).is_file() for name in modinstall.FRONT_FILES)
        except SystemExit:
            snapshot.mod_installed = False
        if child is None:
            now = time.monotonic()
            if self._mods_ready is None or now - self._mods_ready[0] >= 5.0:
                try:
                    from civ6_control import player_mods  # noqa: PLC0415
                    summary = player_mods.status_summary()
                    self._mods_ready = (
                        now, {name: info["state"] for name, info in summary["items"].items()})
                except Exception:  # noqa: BLE001 - local status is advisory only
                    self._mods_ready = (now, {})
            if self._recent_saves is None or now - self._recent_saves[0] >= 5.0:
                try:
                    saves = discover_hotseat_saves(env.saves_dir() / "Hotseat", limit=5)
                    self._recent_saves = (now, saves)
                except Exception:  # noqa: BLE001 - local saves list is advisory only
                    self._recent_saves = (now, [])
        if self._mods_ready is not None:
            snapshot.mods_ready = dict(self._mods_ready[1])
        if self._recent_saves is not None:
            snapshot.recent_saves = list(self._recent_saves[1])
        if snapshot.civ_running:
            if in_game:
                snapshot.menu_ready = True
            else:
                snapshot.menu_ready = menu_ready(env.logs_dir() / "Modding.log",
                                                 launcher.MAIN_MENU_READY_MARKERS,
                                                 launched_wall)
                # Asked only while it matters: the game is up and no lobby yet.
                if snapshot.menu_ready:
                    options = env.user_dir() / "UserOptions.txt"
                    if self._version is _UNREAD:
                        try:
                            self._version = game_version(env.install_dir())
                        except SystemExit:
                            self._version = None
                    record = start_screen_record(options)
                    now = time.monotonic()
                    if not start_screen_owed(options, self._version):
                        self._start_screen_at = None
                    elif not record:
                        snapshot.start_screen = True  # nothing accepted, ever
                    else:
                        # Another version on record: believed for a while only.
                        if self._start_screen_at is None:
                            self._start_screen_at = now
                        snapshot.start_screen = now - self._start_screen_at < START_SCREEN_TRUST_S
                        snapshot.start_screen_update = snapshot.start_screen
        with self._lock:
            if gen != self._generation:
                return snapshot
            if snapshot.menu_ready and not snapshot.start_screen:
                # The wait for the page starts when the menu can be reached: once
                # loaded, and past the start screen.
                now = time.monotonic()
                if self._menu_ready_at is None:
                    self._menu_ready_at = now
                snapshot.menu_ready_s = now - self._menu_ready_at
            elif snapshot.menu_ready:
                self._menu_ready_at = None
            else:
                # A game that is closed or still loading has said nothing yet.
                self._menu_ready_at, self._front, self._front_mine = None, (None, None), False
                self._quick, self._opened_at = None, None
                self._start_screen_at = None
                self._said = Follower()
        if child is not None:
            snapshot.child_exit = child.poll()
            snapshot.child_running = snapshot.child_exit is None
        else:
            current = hotseat.read_current()
            if current and self.harness_running(env, hotseat, current.get("pid", -1)):
                snapshot.other_harness = str(current.get("tag"))
        if run_dir is None:
            return snapshot
        snapshot.harness_installed = (run_dir / "config.json").is_file()
        with self._lock:
            if gen != self._generation:
                return snapshot
            if self._journal_dir != run_dir:
                self._journal = hotseat.Journal(run_dir / "events.jsonl")
                self._journal_dir, self._lobby, self._turn = run_dir, None, None
                self._result = None
                self._log_at, self._verdict = 0, None
                self._mod_warnings = []
            for event in self._journal.read():
                kind = event.get("kind")
                if kind == "hotseat_lobby":
                    # On Turn 1 `hotseat_turn` (PlayerChange) arrives ~1 s before
                    # the first `hotseat_lobby` (TopPanel heartbeat). Keep that
                    # opening turn so the window says "Your turn" instead of
                    # sticking on "The game is starting"; only a subsequent lobby
                    # (a different game) clears the previous game's turn.
                    if self._lobby is not None:
                        self._turn = None
                    self._result = None
                    self._lobby = event
                elif kind == "hotseat_turn" and event.get("phase") == "begin":
                    turn_no = event.get("turn")
                    self._turn = {"turn": turn_no, "player": event.get("player"),
                                  "human": bool(event.get("human"))}
                    # If the player clicked "One More Turn" after a victory/defeat,
                    # a later turn resumes normal turn tracking.
                    if (self._result is not None and isinstance(turn_no, int)
                            and isinstance(self._result.get("turn"), int)
                            and turn_no > self._result["turn"]):
                        self._result = None
                elif kind == "victory" and self._result is None:
                    self._result = {
                        "kind": "victory",
                        "team": event.get("team"),
                        "victory_type": event.get("victory_type"),
                        "turn": event.get("turn") or (self._turn or {}).get("turn"),
                    }
                elif kind == "defeat" and self._result is None:
                    if event.get("player") == 0 or event.get("defeat_type") == "DEFEAT_TIME":
                        self._result = {
                            "kind": "defeat",
                            "player": event.get("player"),
                            "defeat_type": event.get("defeat_type"),
                            "turn": event.get("turn") or (self._turn or {}).get("turn"),
                        }
            snapshot.lobby, snapshot.turn = self._lobby, self._turn
            snapshot.game_result = dict(self._result) if self._result else None
            if snapshot.lobby is not None:
                snapshot.civvis, snapshot.problems = hotseat.lobby_seats(snapshot.lobby)
            elif snapshot.menu_ready and snapshot.front_installed:
                # Only until the game starts: in a game the log grows by megabytes.
                lines, self._front_mine = own_front_lines(
                    self._said.new(env.logs_dir() / "Automation.log"),
                    self.front_armed(modinstall), self._front_mine)
                self._front = front_lobby(lines, self._front)
                self._quick = quick_game(lines, self._quick)
            snapshot.front, snapshot.front_seated = self._front
            snapshot.quick = self._quick
            if snapshot.front == "opened":
                now = time.monotonic()
                if self._opened_at is None:
                    self._opened_at = now
                snapshot.front_opened_s = now - self._opened_at
            else:
                self._opened_at = None
            snapshot.log_tail = tail(run_dir / "hotseat.log", lines=120, limit=65536)
            for line in self.new_log_lines(run_dir / "hotseat.log"):
                self._verdict = game_verdict(line) or self._verdict
                if "⚠ player mod " in line:
                    cleaned = _strip_log_stamp(line)
                    if cleaned not in self._mod_warnings and len(self._mod_warnings) < 8:
                        self._mod_warnings.append(cleaned)
            if not snapshot.civ_running or snapshot.lobby is not None:
                self._verdict = None  # that game is gone, or a game CIVVIS plays began
            snapshot.verdict = self._verdict
            snapshot.mod_warnings = list(self._mod_warnings)
        try:
            said = json.loads((run_dir / SINGLE_STATUS).read_text(encoding="utf-8"))
            if isinstance(said, dict):
                snapshot.single, snapshot.ended_reason = said, said.get("reason")
        except (OSError, ValueError):
            pass
        if not snapshot.child_running and snapshot.single is None:
            try:
                summary = json.loads((run_dir / "summary.json").read_text(encoding="utf-8"))
                snapshot.ended_reason = summary.get("reason")
            except (OSError, ValueError):
                pass
        return snapshot

    def harness_running(self, env, hotseat, pid) -> bool:
        """`hotseat.harness_alive` for the harness current.json names, its
        command line read again only every `HARNESS_RECHECK_S` while the same
        pid stays up. On Windows each read starts PowerShell (0.6-0.8 s of CPU),
        and this window reads the machine about once a second for as long as
        another window's game runs."""
        now = time.monotonic()
        seen = self._harness
        if seen is not None and seen[0] == pid and now - seen[2] < HARNESS_RECHECK_S:
            return seen[1] and env.pid_alive(pid)
        running = hotseat.harness_alive(pid)
        self._harness = (pid, running, now)
        return running

    def front_armed(self, modinstall) -> int | None:
        """The installed front lobby's `FrontLobbyAt`, read once per install."""
        try:
            path = modinstall.install_dir() / "config.json"
            stamp = path.stat().st_mtime
            if self._armed is None or self._armed[0] != stamp:
                at = json.loads(path.read_text(encoding="utf-8")).get("FrontLobbyAt")
                self._armed = (stamp, at if isinstance(at, int) else None)
        except (OSError, ValueError, SystemExit):
            return None
        return self._armed[1]

    def new_log_lines(self, path: Path) -> list[str]:
        """The complete lines the harness's log gained since the last reading."""
        try:
            with path.open("rb") as handle:
                handle.seek(self._log_at)
                chunk = handle.read()
        except OSError:
            return []
        end = chunk.rfind(b"\n")
        if end < 0:
            return []
        self._log_at += end + 1
        return chunk[:end].decode("utf-8", errors="replace").splitlines()


class Follower:
    """The complete lines a growing text file gained since the last look. A
    file that got shorter is a new file and is read from its start."""

    def __init__(self) -> None:
        self.at = 0

    def new(self, path: Path) -> list[str]:
        try:
            with path.open("rb") as handle:
                if handle.seek(0, os.SEEK_END) < self.at:
                    self.at = 0
                handle.seek(self.at)
                chunk = handle.read()
        except OSError:
            return []
        end = chunk.rfind(b"\n")
        if end < 0:
            return []
        self.at += end + 1
        return chunk[:end].decode("utf-8", errors="replace").splitlines()


def tail(path: Path, lines: int = 14, limit: int = 16384) -> list[str]:
    try:
        with path.open("rb") as handle:
            handle.seek(0, os.SEEK_END)
            size = handle.tell()
            handle.seek(max(0, size - limit))
            text = handle.read().decode("utf-8", errors="replace")
    except OSError:
        return []
    return text.splitlines()[-lines:]


# ------------------------------------------------------ doing what was asked

def start_harness(options: Options, runs: Path,
                  extra_flags: list[str] | None = None) -> tuple[subprocess.Popen, Path, Path]:
    """Start `--manual-lobby` for a new run: the child, its run folder and the
    file its own output goes to (what it says before its log exists)."""
    tag = new_tag(runs)
    run_dir = runs / tag
    run_dir.mkdir(parents=True, exist_ok=True)
    output = run_dir / "player-app.out"
    clean = {key: value for key, value in os.environ.items() if key != "CIVVIS_SCREEN_FREE"}
    if options.custom_install and Path(options.custom_install).is_dir():
        clean.setdefault("CIV6_INSTALL", options.custom_install)
    extra = {}
    if os.name == "nt":
        # A console child without a console window; its workers inherit it.
        extra["creationflags"] = subprocess.CREATE_NO_WINDOW
    with output.open("w", encoding="utf-8") as stream:
        child = subprocess.Popen([*harness_command(options, tag), *(extra_flags or [])],
                                 stdout=stream,
                                 stderr=subprocess.STDOUT, stdin=subprocess.DEVNULL,
                                 env=clean, cwd=str(runs), **extra)
    return child, run_dir, output


def stop_harness(child: subprocess.Popen, run_dir: Path) -> None:
    """Ask the harness to stop as `civvis-hotseat --stop` does: the request on
    disk (Windows polls for it), and the signal where there is one. Civ VI and
    the game stay up."""
    if child.poll() is not None:
        return
    try:
        (run_dir / "stop.json").write_text(json.dumps({
            "quit_game": False, "resign": False,
            "utc": datetime.now(timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")}))
    except OSError:
        pass
    if os.name != "nt":
        try:
            child.send_signal(signal.SIGTERM)
        except OSError:
            pass


def start_game(run_dir: Path | None = None) -> str:
    """Start Civilization VI; how it was done: "direct" (macOS, the game's own
    binary, as `civ6_hotseat.py` launches it: no LaunchPad to click through)
    or "steam" (Steam is asked to, as a person does)."""
    _env, _hotseat, launcher, _modinstall = backend()
    if sys.platform == "darwin" and os.environ.get("CIVVIS_PLAY_LAUNCH") != "steam":
        try:
            if launcher.steam_running() and launcher.game_binary().is_file():
                launcher.launch(stdout=(run_dir / "civ-stdout.log") if run_dir else None)
                return "direct"
        except (OSError, SystemExit):
            pass
    open_url(STEAM_URL)
    return "steam"


def start_here() -> str | None:
    """Windows: start the game's own program, past Steam's questions; "direct",
    or None where Steam has to be asked.

    Steam can answer Play with a question of its own: to stream the game from
    another computer that has it (asked again after every start of Steam), or
    which DirectX to use. Cancelled, it starts nothing, and asking Steam again
    only brings the question back (seen 2026-12-25)."""
    if sys.platform != "win32":
        return None
    env, *_ = backend()
    try:
        exe = env.windows_game_exe() if _windows_steam_running(env) and not env.game_pids() else None
        if exe is not None:
            env.start_windows_game(exe)
            return "direct"
    except (OSError, SystemExit):
        pass
    return None


_COCOA_CACHE = None


def cocoa():
    """(send, look up a class, name a selector) over the Objective-C runtime,
    with AppKit loaded: what `bring_forward` talks to macOS through. A message
    is `send(result type, target, selector name, (type, value)...)`, typed
    for each call (no message here is variadic). Cached after first load."""
    global _COCOA_CACHE
    if _COCOA_CACHE is not None:
        return _COCOA_CACHE
    import ctypes  # noqa: PLC0415

    objc = ctypes.CDLL("/usr/lib/libobjc.A.dylib")
    ctypes.CDLL("/System/Library/Frameworks/AppKit.framework/AppKit")
    objc.objc_getClass.restype = ctypes.c_void_p
    objc.objc_getClass.argtypes = [ctypes.c_char_p]
    objc.sel_registerName.restype = ctypes.c_void_p
    objc.sel_registerName.argtypes = [ctypes.c_char_p]
    ident = ctypes.c_void_p

    def send(result, target, name: bytes, *arguments):
        call = ctypes.CFUNCTYPE(result, ident, ident, *[kind for kind, _ in arguments])(
            ("objc_msgSend", objc))
        return call(target, objc.sel_registerName(name), *[value for _, value in arguments])

    _COCOA_CACHE = (send, objc.objc_getClass, objc.sel_registerName)
    return _COCOA_CACHE


def _bring_forward_windows(pid: int, ask: bool) -> str:
    """Windows: check foreground status and optionally activate `pid`'s main window."""
    try:
        import ctypes  # noqa: PLC0415
        from ctypes import wintypes  # noqa: PLC0415

        user32 = ctypes.windll.user32
    except (OSError, AttributeError):
        return "off"
    try:
        fg = user32.GetForegroundWindow()
        if fg:
            fg_pid = wintypes.DWORD(0)
            user32.GetWindowThreadProcessId(fg, ctypes.byref(fg_pid))
            if fg_pid.value == pid:
                return "front"
        found: list[int] = []
        enum_proc = ctypes.WINFUNCTYPE(wintypes.BOOL, wintypes.HWND, wintypes.LPARAM)

        def callback(hwnd, _lparam):
            if user32.IsWindowVisible(hwnd):
                win_pid = wintypes.DWORD(0)
                user32.GetWindowThreadProcessId(hwnd, ctypes.byref(win_pid))
                if win_pid.value == pid:
                    found.append(hwnd)
                    return False
            return True

        user32.EnumWindows(enum_proc(callback), 0)
        if not found:
            return "none"
        if not ask:
            return "behind"
        hwnd = found[0]
        if user32.IsIconic(hwnd):
            user32.ShowWindow(hwnd, 9)  # SW_RESTORE
        user32.SetForegroundWindow(hwnd)
        return "asked"
    except Exception:  # noqa: BLE001 - a courtesy: never the reason a Play fails
        return "off"


def bring_forward(pid: int, ask: bool = True, runtime=None) -> str:
    """macOS/Windows: make the program `pid` the one in front, as a program started
    from the Dock/Taskbar is. "front": it already is; "asked": the OS was asked;
    "none": it is not on the screen yet; "off": unsupported OS, or it could not be
    asked. Without `ask` it only looks: "behind" where it would have asked.

    The game is started as this window's own child (no launcher to click
    through), and macOS puts a child in front of nobody. No permission is
    involved: an application may hand its place to another (`AppKit`, through
    the Objective-C runtime, so the frozen program needs no extra package).
    macOS grants it to the program in front and may refuse any other (live
    2026-12-03: refused with a browser in front). Call it on the window's own
    thread. `runtime`: `cocoa`'s three, for tests."""
    if sys.platform == "win32" and runtime is None:
        return _bring_forward_windows(pid, ask)
    if sys.platform != "darwin" and runtime is None:
        return "off"
    try:
        import ctypes  # noqa: PLC0415

        send, lookup, selector = runtime or cocoa()
        ident, flags, yes = ctypes.c_void_p, ctypes.c_ulong, ctypes.c_bool
        running = lookup(b"NSRunningApplication")
        game = send(ident, running, b"runningApplicationWithProcessIdentifier:",
                    (ctypes.c_int, pid))
        if not game:
            return "none"
        if send(yes, game, b"isActive"):
            return "front"
        if not ask:
            return "behind"
        handover = b"activateFromApplication:options:"
        if send(yes, game, b"respondsToSelector:", (ident, selector(handover))):
            # macOS 14 on: the program in front gives its place away.
            shared = send(ident, lookup(b"NSApplication"), b"sharedApplication")
            send(None, shared, b"yieldActivationToApplication:", (ident, game))
            send(yes, game, handover,
                 (ident, send(ident, running, b"currentApplication")), (flags, 1))
        # All windows, over other programs (the second is ignored from macOS 14).
        send(yes, game, b"activateWithOptions:", (flags, 3))
        return "asked"
    except Exception:  # noqa: BLE001 - a courtesy: never the reason a Play fails
        return "off"


def without_names(text: str, home: Path | None = None) -> str:
    """`text` with nobody's name in its folders, for a report everybody can read.

    A log names folders, and a folder under `Users` is a person's name (on
    Windows often with the employer's after `OneDrive - `). Theirs goes
    wherever it stands, being the one name known here; a name of one or two
    letters only in a folder, where it cannot be part of another word.
    """
    slash = r"(?:\\\\|\\|/)"
    text = re.sub(rf"(?i)((?:[a-z]:)?{slash}(?:Users|home|Documents and Settings){slash})[^\\/\r\n\":;,)]+",
                  lambda found: found[1] + "(you)", text)
    text = re.sub(r"(?i)\bOneDrive - [^\\/\r\n\"]+", "OneDrive", text)
    name = (Path.home() if home is None else home).name
    if len(name) > 2:
        text = re.sub(rf"(?i)(?<![^\W_]){re.escape(name)}(?![^\W_])", "(you)", text)
    return text


def report_text(bundle: str, view: "View | None", snapshot: "Snapshot", setup: str,
                lines: list[str], home: Path | None = None) -> str:
    """What to paste into the report form: this build and computer, what the
    window says, and as much of the end of the log as the form takes."""
    said = [bundle, f"{platform.platform()}, {platform.machine()}, {os.cpu_count()} cores",
            f"Setup: {setup}"]
    if view is not None:
        said.append("On screen: " + " ".join(f"{view.title} {view.body}".split()))
    checks = checks_text(snapshot, setup == SINGLE_SETUP)
    if checks:
        said.append(checks)
    head = without_names("\n".join(said), home)[:REPORT_LIMIT // 2]
    log = without_names("\n".join(lines).strip(), home)
    room = REPORT_LIMIT - len(head) - len("\n\nLog:\n")
    if len(log) > room:
        # From the start of a line: the end is where a fault is said.
        log = log[-room:].partition("\n")[2] or log[-room:]
    return f"{head}\n\nLog:\n{log or 'none yet'}"


def open_url(url: str) -> None:
    try:
        if sys.platform == "darwin":
            subprocess.Popen(["open", url])
        elif os.name == "nt":
            os.startfile(url)  # noqa: S606 - a fixed URL or a folder of ours
        else:
            subprocess.Popen(["xdg-open", url])
    except OSError:
        pass


def stop_other() -> str:
    """Stop a harness this window did not start, as `civvis-hotseat --stop`
    does (it is that command); what it said last, for a person."""
    try:
        done = subprocess.run([*harness_program(), "--stop"], capture_output=True, text=True,
                              encoding="utf-8", errors="replace", timeout=240,
                              stdin=subprocess.DEVNULL)
    except (OSError, subprocess.SubprocessError) as error:
        return f"Could not stop it: {error}"
    return last_line(done.stdout + done.stderr)


def with_civ(on: bool) -> str:
    """Have the engine start with Civ VI from now on, or not (`civvis-hotseat with-civ`);
    what came of it, for a person."""
    try:
        done = subprocess.run([*harness_program(), "with-civ", "on" if on else "off"], capture_output=True,
                              text=True, encoding="utf-8", errors="replace", timeout=60,
                              stdin=subprocess.DEVNULL)
    except (OSError, subprocess.SubprocessError) as error:
        return f"Could not change it: {error}"
    return last_line(done.stdout + done.stderr)


def remove_mod(closing: bool = False) -> str:
    """On window close, keep auto-start and the bonus rules needed by old saves.
    The Remove button explicitly removes the helper and turns off auto-start."""
    env, hotseat, _launcher, modinstall = backend()
    if env.game_pids():
        return "Quit Civilization VI first: the game is using the mod."
    current = hotseat.read_current()
    if current and hotseat.harness_alive(current.get("pid", -1)):
        return "Stop CIVVIS first."
    from civ6_control import solo  # noqa: PLC0415
    try:
        single = False
        if not (closing and start_with_civ.agent().is_file()):
            start_with_civ.turn_off()
            single = solo.remove(keep_bonuses=closing)
        return ("CIVVIS is removed from Civilization VI." if modinstall.uninstall() or single
                else "CIVVIS is not in Civilization VI: there is nothing to remove.")
    except SystemExit as missing:
        return str(missing)
    except OSError as error:
        return f"Could not remove it: {error}"


def closing_loss(snapshot: Snapshot) -> str | None:
    """What closing the window ends in the game it plays; None where it ends nothing."""
    if snapshot.lobby is not None:
        return "Civilization VI stays open, and every seat becomes a person's."
    now = snapshot.single or {}
    if snapshot.civ_running and now.get("phase") == "playing" and now.get("seats"):
        return ("Civilization VI stays open, and its own AI plays your opponents from here "
                "(save and reload with CIVVIS AI fix enabled to switch to the built-in mod engine).")
    return None


class Session:
    """One window's Play, without the window: what was asked (`Want`), the
    machine as last read (`Snapshot`), and the steps that carry a Play forward.
    `civvis-hotseat selfcheck` drives one with no display and no game."""

    def __init__(self, runs: Path, options: Options | None = None, *,
                 start_game=start_game, extra_flags: list[str] | None = None,
                 bring_forward=bring_forward, start_here=start_here) -> None:
        self.runs = runs
        self.options = options or Options()
        self.start_game = start_game
        self.start_here = start_here
        self.bring_forward = bring_forward
        #: Harness options beyond the player's (`--orders-bin` from a checkout).
        self.extra_flags = list(extra_flags or [])
        self.want = Want()
        self.reader = Reader()
        self.snapshot = Snapshot(unread=True)
        #: What the harness child printed (before its own log exists).
        self.output: Path | None = None
        #: The harness installed the mod during this window's life.
        self.installed_here = False

    def view(self) -> View:
        self.want.now = time.monotonic()
        return derive(self.snapshot, self.want)

    def take(self, snapshot: Snapshot) -> None:
        """A new reading of the machine: keep it and carry the Play forward."""
        self.snapshot = snapshot
        want = self.want
        if not want.playing:
            return
        if not want.started:
            # A Single Player game needs no restart where its mod is in place already;
            # its program says when one is needed.
            if want.stopping or snapshot.install is None or (
                    snapshot.civ_running and not want.single):
                return
            try:
                child, run_dir, self.output = start_harness(self.options, self.runs,
                                                            self.extra_flags)
            except OSError as error:
                self.want = Want(failure=f"could not start CIVVIS: {error}")
                return
            self.reader.set_child(child, run_dir)
            want.started = True
            return
        if self.reader.child is None or (snapshot.child_exit is None
                                         and not snapshot.child_running):
            return  # a reading taken before this Play's child was started
        if snapshot.child_exit is not None:
            self.finished(snapshot)
            return
        if snapshot.harness_installed and not want.stopping:
            self.installed_here = True
            if want.single and want.launched_at is None and snapshot.single:
                want.restart = want.restart or snapshot.single.get("phase") == "restart"
                want.theirs = not want.restart and (want.theirs or snapshot.civ_running)
            if want.launched_at is None and not snapshot.civ_running and not want.theirs:
                self.launch()
            elif want.launched_at is not None:
                self.forward(snapshot)

    def launch(self) -> None:
        """Start Civilization VI, off the caller's thread. Pressed again
        because Steam was asked and no game came, without Steam where that works."""
        want = self.want
        here = want.launched_how == "steam"
        want.launched_at = time.monotonic()
        self.reader.set_launched(time.time())
        run_dir = self.reader.run_dir

        def work() -> None:
            want.launched_how = (self.start_here() if here else None) or self.start_game(run_dir)

        threading.Thread(target=work, daemon=True).start()

    def forward(self, snapshot: Snapshot) -> None:
        """Put the game this Play started in front, until it has been there
        once or `FORWARD_FOR_S` have passed since its process appeared. A game
        the person started themselves is never touched (`launched_at`)."""
        want = self.want
        if snapshot.civ_pid is None:
            want.game_behind = False
            return
        now = time.monotonic()
        if want.game_seen_at is None:
            want.game_seen_at = now
        age = now - want.game_seen_at
        # Asked for until it has been in front once; after that, and after
        # `FORWARD_FOR_S`, only looked at, so the window can say where it is.
        said = self.bring_forward(snapshot.civ_pid,
                                  not want.game_front and age <= FORWARD_FOR_S)
        if said == "front":
            want.game_front = True
        want.game_behind = said in ("asked", "behind") and age >= BEHIND_AFTER_S

    def finished(self, snapshot: Snapshot) -> None:
        """The harness child ended: by request, with the game, or in failure."""
        failed = snapshot.child_exit != 0 or not snapshot.harness_installed
        single = self.want.single
        if self.want.stopping:
            self.want = Want(ended="stopped", single=single)
        elif failed:
            said = "\n".join(self.own_output() + snapshot.log_tail)
            # `civ6_solo.keep_going` gave up a game CIVVIS had been playing.
            gave_up = single and (snapshot.ended_reason or "").startswith("CIVVIS could not prepare")
            self.want = Want(failure=said or "it ended without saying why", single=single,
                             ended=snapshot.ended_reason if gave_up else None)
        else:
            self.want = Want(ended=snapshot.ended_reason or "stopped", single=single)
        self.reader.clear_child()

    def own_output(self) -> list[str]:
        return tail(self.output, lines=120, limit=65536) if self.output else []

    def play(self) -> None:
        self.want = Want(playing=True, resume=self.options.setup == "resume",
                         single=self.options.setup == SINGLE_SETUP, now=time.monotonic())
        self.reader.reset_session()

    def cancel(self) -> None:
        self.want = Want()

    def stop(self) -> None:
        """Stop CIVVIS; Civilization VI and the game stay as they are."""
        child, run_dir = self.reader.child, self.reader.run_dir
        if child is None or run_dir is None:
            self.want = Want()
            return
        self.want.stopping = True
        stop_harness(child, run_dir)

    def running(self) -> bool:
        child = self.reader.child
        return child is not None and child.poll() is None


# ----------------------------------------------------------------- the window

INK, PANEL, LINE = "#07110f", "#0d1817", "#29413b"
GOLD, GOLD_HI, GOLD_INK = "#d7b66a", "#f6e4ac", "#15221c"
TEXT, MUTED, GOOD, WARN = "#e6efe9", "#8fa69d", "#8fd6a4", "#f0b072"
WIDTH, HEIGHT = 660, 650
#: The shortest the window may be made: a quarter of a 1920x1200 screen beside
#: the game leaves 500, and at 560 the links along its bottom were off the screen.
MIN_HEIGHT = 440


class App:
    """The Tk window: draws `derive`'s View and carries out its actions."""

    def __init__(self, root, runs: Path, smoke: bool = False) -> None:
        import tkinter as tk  # noqa: PLC0415
        from tkinter import font as tkfont  # noqa: PLC0415

        self.tk, self.root, self.runs, self.smoke = tk, root, runs, smoke
        self.options_path = runs / "player-app.json"
        loaded_options = Options.load(self.options_path)
        if (loaded_options.custom_install and not os.environ.get("CIV6_INSTALL")
                and Path(loaded_options.custom_install).is_dir()):
            os.environ["CIV6_INSTALL"] = loaded_options.custom_install
        self.session = Session(runs, loaded_options, extra_flags=extra_flags())
        self.options = self.session.options
        self.view: View | None = None
        self.details_open = False
        self.note = ""
        self.results: queue.Queue = queue.Queue()
        self._poll_wake = threading.Event()
        self.closing = False
        self._closing_in_progress = False
        self.bar_at = 0.0
        self.bundle_line = bundle_info_line()
        self._update_url = DOWNLOAD_URL
        self._last_details_text: str | None = None
        self._last_saves_key: tuple = ()
        #: What is drawn around the card (the checks, the note, Details).
        self.around: tuple | None = None

        family = tkfont.nametofont("TkDefaultFont").actual()["family"]
        base = 13 if sys.platform == "darwin" else 10
        self.fonts = {
            "mark": tkfont.Font(family="Georgia", size=base + 13, weight="bold"),
            "sub": tkfont.Font(family=family, size=base),
            "title": tkfont.Font(family=family, size=base + 7, weight="bold"),
            "body": tkfont.Font(family=family, size=base + 1),
            "small": tkfont.Font(family=family, size=base - 1),
            "button": tkfont.Font(family=family, size=base + 3, weight="bold"),
            "mono": tkfont.Font(family="Menlo" if sys.platform == "darwin" else "Consolas",
                                size=base - 2),
        }
        root.title("CIVVIS for Civilization VI")
        root.configure(bg=INK)
        root.geometry(f"{WIDTH}x{HEIGHT}")
        root.minsize(WIDTH, MIN_HEIGHT)
        self._fitted = (HEIGHT, HEIGHT)  # the last resize `fit` made: from, to
        root.protocol("WM_DELETE_WINDOW", self.close)
        self.build()
        self.draw(self.session.view())
        if not smoke:
            threading.Thread(target=self.poll_machine, daemon=True).start()
            if FROZEN and BUNDLE_MANIFEST.is_file():
                threading.Thread(target=self._check_update, daemon=True).start()
            root.after(100, self.tick)

    def _check_update(self) -> None:
        found = check_update_available()
        if found is not None and not self.closing:
            self.results.put(("update", found))

    # ---- layout

    def build(self) -> None:
        tk, root = self.tk, self.root
        pad = 24
        head = tk.Frame(root, bg=INK)
        head.pack(fill="x", padx=pad, pady=(14, 4))
        logo = tk.Canvas(head, width=38, height=38, bg=INK, highlightthickness=0)
        logo.create_oval(2, 2, 36, 36, fill=GOLD, outline=GOLD_HI, width=2)
        logo.create_text(19, 20, text="V", fill=GOLD_INK, font=("Georgia", 18, "bold"))
        logo.pack(side="left")
        words = tk.Frame(head, bg=INK)
        words.pack(side="left", padx=12)
        tk.Label(words, text="CIVVIS", bg=INK, fg=GOLD, font=self.fonts["mark"],
                 anchor="w").pack(anchor="w")
        tk.Label(words, text="for Civilization VI", bg=INK, fg=MUTED,
                 font=self.fonts["sub"], anchor="w").pack(anchor="w")
        self.update_badge = tk.Label(head, text="", bg=PANEL, fg=GOLD,
                                     font=self.fonts["small"], padx=10, pady=4,
                                     cursor="hand2", highlightbackground=GOLD,
                                     highlightthickness=1)
        self.update_badge.bind("<Button-1>", lambda _e: open_url(self._update_url))

        self.checks = tk.Label(root, bg=INK, fg=MUTED, font=self.fonts["small"],
                               anchor="w", justify="left")
        self.checks.pack(fill="x", padx=pad, pady=(0, 8))

        card = tk.Frame(root, bg=PANEL, highlightbackground=LINE, highlightthickness=1)
        card.pack(fill="x", padx=pad)
        inner = tk.Frame(card, bg=PANEL)
        inner.pack(fill="x", padx=20, pady=14)
        wrap = WIDTH - 2 * pad - 42
        self.notice = tk.Label(inner, bg=PANEL, fg=WARN, font=self.fonts["title"],
                               anchor="w", justify="left", wraplength=wrap)
        self.notice_action = tk.Label(inner, text="Switch to Civilization VI →",
                                      bg=PANEL, fg=GOLD, font=self.fonts["small"],
                                      anchor="w", cursor="hand2")
        self.notice_action.bind("<Button-1>", lambda _e: self.act("focus_civ"))
        self.title = tk.Label(inner, bg=PANEL, fg=TEXT, font=self.fonts["title"],
                              anchor="w", justify="left", wraplength=wrap)
        self.title.pack(fill="x")
        self.body = tk.Label(inner, bg=PANEL, fg=TEXT, font=self.fonts["body"],
                             anchor="w", justify="left", wraplength=wrap)
        self.body.pack(fill="x", pady=(6, 0))
        self.steps = tk.Frame(inner, bg=PANEL)
        self.steps.pack(fill="x")
        self.bar = tk.Canvas(inner, height=4, bg=LINE, highlightthickness=0)
        self.buttons = tk.Frame(inner, bg=PANEL)
        self.buttons.pack(fill="x", pady=(12, 0))
        self.primary = tk.Label(self.buttons, bg=GOLD, fg=GOLD_INK, font=self.fonts["button"],
                                padx=24, pady=7, cursor="hand2")
        self.primary.bind("<Button-1>", lambda _e: self.press("primary"))
        self.primary.bind("<Enter>", lambda _e: self.primary.configure(bg=GOLD_HI))
        self.primary.bind("<Leave>", lambda _e: self.primary.configure(bg=GOLD))
        self.secondary = tk.Label(self.buttons, bg=PANEL, fg=GOLD, font=self.fonts["body"],
                                  padx=4, pady=7, cursor="hand2")
        self.secondary.bind("<Button-1>", lambda _e: self.press("secondary"))
        self.message = tk.Label(inner, bg=PANEL, fg=MUTED, font=self.fonts["small"],
                                anchor="w", justify="left", wraplength=wrap)

        # The choices scroll where the screen is too short for them all (a
        # 768-point display with the seat picker or the lesser options open):
        # a frame inside a canvas, as wide as the canvas and as tall as it asks.
        self.choices_box = tk.Frame(root, bg=INK)
        self.choices_view = tk.Canvas(self.choices_box, bg=INK, highlightthickness=0, height=10)
        # A mark at the edge, only while something is out of sight, showing
        # how much and where: without it a cut-off last line is the only sign.
        self.choices_mark = tk.Canvas(self.choices_box, bg=INK, highlightthickness=0, width=5)
        self.choices_mark.pack(side="right", fill="y", padx=(6, 0))
        self.choices_view.pack(side="left", fill="both", expand=True)
        self.choices_view.configure(yscrollcommand=self.mark_scroll)
        self.choices = tk.Frame(self.choices_view, bg=INK)
        held = self.choices_view.create_window(0, 0, anchor="nw", window=self.choices)
        self.choices.bind("<Configure>", lambda _event: self.choices_view.configure(
            scrollregion=self.choices_view.bbox("all")))
        self.choices_view.bind("<Configure>", lambda event: self.choices_view.itemconfigure(
            held, width=event.width))
        root.bind_all("<MouseWheel>", self.wheel)
        self.build_choices(self.choices)

        foot = tk.Frame(root, bg=INK)
        foot.pack(side="bottom", fill="x", padx=pad, pady=(6, 14))
        for label, action in (("Remove CIVVIS from Civ VI", "remove"), ("Game records", "records"),
                              ("Details", "details"), ("Help", "help"),
                              ("Report a problem", "report"), ("Open CIVVIS.ai", "site")):
            link = tk.Label(foot, text=label, bg=INK, fg=MUTED, font=self.fonts["small"],
                            cursor="hand2")
            link.pack(side="left", padx=(0, 16))
            link.bind("<Button-1>", lambda _e, name=action: self.act(name))
        self.last_foot_link = link
        self.details_frame = tk.Frame(root, bg=PANEL, highlightbackground=LINE,
                                      highlightthickness=1)
        details_top = tk.Frame(self.details_frame, bg=PANEL)
        details_top.pack(fill="x", padx=8, pady=(4, 2))
        tk.Label(details_top, text=self.bundle_line, bg=PANEL, fg=MUTED,
                 font=self.fonts["small"], anchor="w").pack(side="left")
        self.copy_log_btn = tk.Label(details_top, text="Copy log", bg=PANEL, fg=GOLD,
                                     font=self.fonts["small"], cursor="hand2")
        self.copy_log_btn.pack(side="right")
        self.copy_log_btn.bind("<Button-1>", lambda _e: self.act("copy_log"))
        details_body = tk.Frame(self.details_frame, bg=PANEL)
        details_body.pack(fill="both", expand=True, padx=(4, 0), pady=(0, 4))
        details_scroll = tk.Scrollbar(details_body, orient="vertical")
        self.details = tk.Text(details_body, height=8, bg=PANEL, fg=MUTED,
                               font=self.fonts["mono"], relief="flat", highlightthickness=0,
                               wrap="word", state="disabled", yscrollcommand=details_scroll.set)
        details_scroll.configure(command=self.details.yview)
        self.details.pack(side="left", fill="both", expand=True)
        details_scroll.pack(side="right", fill="y")
        root.bind("<Return>", lambda _e: self.press("primary"))

    def build_choices(self, parent) -> None:
        """The choices, drawn here rather than by the system's own radio
        buttons, which are grey on grey on this background."""
        tk = self.tk
        self.vars = {"setup": tk.StringVar(value=self.options.setup),
                     "leader": tk.StringVar(value=self.options.leader),
                     "difficulty": tk.StringVar(value=self.options.difficulty),
                     "speed": tk.StringVar(value=self.options.speed),
                     "map_script": tk.StringVar(value=self.options.map_script),
                     "map_size": tk.StringVar(value=self.options.map_size),
                     "standard_mods": tk.BooleanVar(value=self.options.standard_mods),
                     "bbs": tk.BooleanVar(value=self.options.bbs),
                     "opponents": tk.StringVar(value=self.options.opponents),
                     "wait": tk.StringVar(value=self.options.wait),
                     "sound": tk.StringVar(value=self.options.sound),
                     "fast": tk.BooleanVar(value=self.options.fast),
                     "with_civ": tk.BooleanVar(value=start_with_civ.is_on())}
        self.with_civ = self.vars["with_civ"].get()
        #: (canvas, option name, key or None for a tick box).
        self.marks: list[tuple] = []
        self._leader_popup = None

        def heading(text: str, into=None) -> None:
            tk.Label(into or parent, text=text, bg=INK, fg=MUTED, font=self.fonts["small"],
                     anchor="w").pack(fill="x", pady=(8, 2))

        def choice(name: str, key: str | None, label: str, row=None, into=None) -> None:
            holder = tk.Frame(row or into or parent, bg=INK, cursor="hand2")
            mark = tk.Canvas(holder, width=18, height=18, bg=INK, highlightthickness=0)
            text = tk.Label(holder, text=label, bg=INK, fg=TEXT, font=self.fonts["body"],
                            anchor="w")
            mark.pack(side="left")
            text.pack(side="left", padx=(7, 0))
            if row is None:
                holder.pack(anchor="w", pady=1)
            else:
                holder.pack(side="left", padx=(0, 18), pady=1)

            def pressed(_event=None) -> None:
                variable = self.vars[name]
                variable.set((not variable.get()) if key is None else key)
                self.chose()

            for widget in (holder, mark, text):
                widget.bind("<Button-1>", pressed)
            self.marks.append((mark, name, key))

        heading("THE GAME")
        self.setup_box = tk.Frame(parent, bg=INK)
        self.setup_box.pack(fill="x")
        self.setup_row = tk.Frame(self.setup_box, bg=INK)
        self.setup_row.pack(fill="x")
        for key, label in SETUPS[:2]:
            choice("setup", key, label, row=self.setup_row)
        for key, label in SETUPS[2:]:
            choice("setup", key, label, into=self.setup_box)
        self.build_quick_setup(parent)
        self.build_crowded_setup(parent)
        self.build_resume_setup(parent)
        self.single_note = tk.Label(parent, text=SINGLE_NOTE, bg=INK, fg=MUTED,
                                    font=self.fonts["small"], anchor="w", justify="left",
                                    wraplength=WIDTH - 80)
        self.mine_note = tk.Label(parent, text=MINE_NOTE, bg=INK, fg=MUTED,
                                  font=self.fonts["small"], anchor="w", justify="left",
                                  wraplength=WIDTH - 80)
        #: Under the note, on a Mac: the engine without this window (start_with_civ.py).
        self.with_civ_box = tk.Frame(parent, bg=INK)
        choice("with_civ", None, "Start by itself with Civ VI from now on", into=self.with_civ_box)
        self.mods_section = tk.Frame(parent, bg=INK)
        self.mods_section.pack(fill="x")
        heading("MODS", self.mods_section)
        mods_row = tk.Frame(self.mods_section, bg=INK)
        mods_row.pack(fill="x")
        choice("standard_mods", None, "Standard UI mods (7)", row=mods_row)
        choice("bbs", None, "Better Balanced Starts (BBS)", row=mods_row)
        self.mods_note_label = tk.Label(self.mods_section, text="", bg=INK, fg=MUTED,
                                        font=self.fonts["small"], anchor="w", justify="left",
                                        wraplength=WIDTH - 64)
        self.mods_note_label.pack(fill="x", padx=(25, 0), pady=(1, 0))
        self.opponents_section = tk.Frame(parent, bg=INK)
        heading("CIVVIS PLAYS AS", self.opponents_section)
        for key, label, _agents in OPPONENTS:
            choice("opponents", key, label, into=self.opponents_section)
        self.opponents_note_label = tk.Label(self.opponents_section, text="", bg=INK, fg=MUTED,
                                             font=self.fonts["small"], anchor="w", justify="left",
                                             wraplength=WIDTH - 64)
        self.build_seats(self.opponents_section)
        self.build_crowded_seats(parent)
        # What few players change, one click away: with it open the first
        # screen did not fit a 768-point display (CI's picture, 2026-12-03).
        self.more_open = False
        self.more_toggle = tk.Label(parent, text="", bg=INK, fg=MUTED, cursor="hand2",
                                    font=self.fonts["small"], anchor="w")
        self.more_toggle.pack(fill="x", pady=(8, 0))
        self.more_toggle.bind("<Button-1>", lambda _event: self.toggle_more())
        self.more = tk.Frame(parent, bg=INK)
        for title, name, pairs in (("WHILE CIVVIS TAKES ITS TURNS", "wait", WAITS),
                                   ("WHAT YOU HEAR MEANWHILE", "sound", SOUNDS)):
            heading(title, self.more)
            row = tk.Frame(self.more, bg=INK)
            row.pack(fill="x")
            for key, label in pairs:
                choice(name, key, label, row)
        heading("SPEED", self.more)
        choice("fast", None, "Shorter waits: CIVVIS's turns run faster", into=self.more)
        self.paint_single()
        self.paint_quick()
        self.paint_crowded()
        self.paint_mine()
        self.paint_resume()
        self.paint_mods()
        self.paint_more()
        self.paint_marks()
        self.paint_seats()
        self.paint_crowded_seats()

    def paint_single(self) -> None:
        """A Single Player game is set up in Civ VI: its note stands in for every other
        choice, which only Hot Seat games have. Before the other painters: they place
        their parts by the ones this puts back."""
        want = self.vars["setup"].get() == SINGLE_SETUP
        if want == bool(self.single_note.winfo_manager()):
            return
        if want:
            for part in (self.mods_section, self.opponents_section, self.crowded_seats_section,
                         self.more_toggle, self.more):
                part.pack_forget()
            self.single_note.pack(after=self.setup_box, fill="x", padx=(25, 0), pady=(6, 4))
            if start_with_civ.available():
                self.with_civ_box.pack(after=self.single_note, fill="x", padx=(25, 0), pady=(4, 4))
        else:
            self.single_note.pack_forget()
            self.with_civ_box.pack_forget()
            self.mods_section.pack(after=self.setup_box, fill="x")
            self.more_toggle.pack(fill="x", pady=(8, 0))
        self.fit()

    def paint_mine(self) -> None:
        want = self.vars["setup"].get() == "mine"
        showing = bool(self.mine_note.winfo_manager())
        if want and not showing:
            self.mine_note.pack(after=self.setup_box, fill="x", padx=(25, 0), pady=(4, 4))
            self.fit()
        elif not want and showing:
            self.mine_note.pack_forget()
            self.fit()

    def build_resume_setup(self, parent) -> None:
        """Guidance and recent Hot Seat saves shown under 'Resume a saved Hot Seat game'."""
        tk = self.tk
        self.resume_frame = tk.Frame(parent, bg=INK)
        tk.Label(
            self.resume_frame,
            text=("Press Play, then in Civ VI's Hot Seat setup click Load Game, choose your "
                  "save, and press Start Game. Keep the same mods (Standard UI / BBS) enabled "
                  "as when you saved."),
            bg=INK, fg=MUTED, font=self.fonts["small"], anchor="w", justify="left",
            wraplength=WIDTH - 80,
        ).pack(fill="x", padx=(25, 0), pady=(2, 4))
        self.resume_saves_box = tk.Frame(self.resume_frame, bg=INK)
        self.resume_saves_box.pack(fill="x", padx=(25, 0), pady=(0, 2))
        open_saves = tk.Label(self.resume_frame, text="Open Hot Seat saves folder ↗",
                              bg=INK, fg=GOLD, font=self.fonts["small"],
                              anchor="w", cursor="hand2")
        open_saves.pack(anchor="w", padx=(25, 0), pady=(2, 2))
        open_saves.bind("<Button-1>", lambda _e: self.act("saves"))

    def paint_resume(self) -> None:
        tk = self.tk
        snap = self.session.snapshot if self.session else None
        saves = list(snap.recent_saves) if snap else []
        saves_key = tuple((s.get("name"), s.get("age"), s.get("auto")) for s in saves)
        if saves_key != self._last_saves_key or not self.resume_saves_box.winfo_children():
            self._last_saves_key = saves_key
            for child in self.resume_saves_box.winfo_children():
                child.destroy()
            if not saves:
                tk.Label(self.resume_saves_box, text="No Hot Seat saves found yet.",
                         bg=INK, fg=MUTED, font=self.fonts["small"], anchor="w").pack(anchor="w")
            else:
                tk.Label(self.resume_saves_box, text="Recent Hot Seat saves:",
                         bg=INK, fg=MUTED, font=self.fonts["small"], anchor="w").pack(anchor="w")
                for save in saves:
                    tag = " (auto)" if save.get("auto") else ""
                    line = f"• {truncate_label(str(save.get('name') or ''), 44)}{tag}  ·  {save.get('age', '')}"
                    tk.Label(self.resume_saves_box, text=line, bg=INK, fg=TEXT,
                             font=self.fonts["small"], anchor="w").pack(anchor="w", padx=(8, 0))
        showing = bool(self.resume_frame.winfo_manager())
        want = self.vars["setup"].get() == "resume"
        if want and not showing:
            self.resume_frame.pack(after=self.setup_box, anchor="w", fill="x")
            self.fit()
        elif not want and showing:
            self.resume_frame.pack_forget()
            self.fit()

    def build_quick_setup(self, parent) -> None:
        """The top selections of Civ VI's Create Game screen (Leader/Civ,
        Difficulty, Game Speed, Map Type, Map Size), shown under Quick game."""
        tk = self.tk
        self.leader_options = load_leaders()
        self.leader_names = dict(self.leader_options)
        self.quick_frame = tk.Frame(parent, bg=INK)
        self.quick_pickers: dict[str, tuple] = {}

        def make_picker(container, label: str, var_name: str, items, opener,
                        registry: dict[str, tuple] | None = None):
            col = tk.Frame(container, bg=INK)
            tk.Label(col, text=label, bg=INK, fg=MUTED, font=self.fonts["small"],
                     anchor="w").pack(fill="x", pady=(0, 2))
            box = tk.Frame(col, bg=PANEL, highlightbackground=LINE, highlightthickness=1,
                           cursor="hand2")
            box.pack(fill="x")
            shown = tk.Label(box, text="", bg=PANEL, fg=GOLD, font=self.fonts["body"],
                             anchor="w", padx=8, pady=2)
            shown.pack(side="left", fill="x", expand=True)
            arrow = tk.Label(box, text="▾", bg=PANEL, fg=MUTED, font=self.fonts["small"],
                             padx=6, pady=2)
            arrow.pack(side="right")

            def enter(_e=None):
                box.configure(highlightbackground=GOLD)

            def leave(_e=None):
                box.configure(highlightbackground=LINE)

            def open_it(_e=None):
                opener(box, var_name, items)

            for widget in (box, shown, arrow):
                widget.bind("<Enter>", enter)
                widget.bind("<Leave>", leave)
                widget.bind("<Button-1>", open_it)
            target = self.quick_pickers if registry is None else registry
            target[var_name] = (shown, dict(items))
            return col

        self._make_picker = make_picker

        row1 = tk.Frame(self.quick_frame, bg=INK)
        row1.pack(fill="x", padx=(25, 0), pady=(2, 4))
        row1.columnconfigure(0, weight=3, uniform="quick1")
        row1.columnconfigure(1, weight=2, uniform="quick1")
        make_picker(row1, "Leader / Civ", "leader", self.leader_options,
                    self.open_leader_picker).grid(row=0, column=0, sticky="ew", padx=(0, 5))
        make_picker(row1, "Difficulty", "difficulty", DIFFICULTIES,
                    self.open_menu_picker).grid(row=0, column=1, sticky="ew", padx=(5, 0))

        row2 = tk.Frame(self.quick_frame, bg=INK)
        row2.pack(fill="x", padx=(25, 0), pady=(0, 4))
        row2.columnconfigure(0, weight=2, uniform="quick2")
        row2.columnconfigure(1, weight=3, uniform="quick2")
        row2.columnconfigure(2, weight=3, uniform="quick2")
        make_picker(row2, "Game speed", "speed", GAME_SPEEDS,
                    self.open_menu_picker).grid(row=0, column=0, sticky="ew", padx=(0, 5))
        make_picker(row2, "Map", "map_script", MAPS,
                    self.open_menu_picker).grid(row=0, column=1, sticky="ew", padx=(5, 5))
        make_picker(row2, "Map size", "map_size", MAP_SIZES,
                    self.open_menu_picker).grid(row=0, column=2, sticky="ew", padx=(5, 0))

        self.quick_note_label = tk.Label(self.quick_frame, text=QUICK_NOTE, bg=INK, fg=MUTED,
                                         font=self.fonts["small"], anchor="w", justify="left",
                                         wraplength=WIDTH - 80)
        self.quick_note_label.pack(fill="x", padx=(25, 0), pady=(0, 2))

    def build_crowded_setup(self, parent) -> None:
        """Leader/Civ, Game speed, and summary shown under Crowded 7/4P Pangaea."""
        tk = self.tk
        self.crowded_frame = tk.Frame(parent, bg=INK)
        self.crowded_pickers: dict[str, tuple] = {}
        row = tk.Frame(self.crowded_frame, bg=INK)
        row.pack(fill="x", padx=(25, 0), pady=(2, 4))
        row.columnconfigure(0, weight=3, uniform="crowded1")
        row.columnconfigure(1, weight=2, uniform="crowded1")
        self._make_picker(row, "Leader / Civ", "leader", self.leader_options,
                          self.open_leader_picker, self.crowded_pickers).grid(
            row=0, column=0, sticky="ew", padx=(0, 5))
        self._make_picker(row, "Game speed", "speed", GAME_SPEEDS,
                          self.open_menu_picker, self.crowded_pickers).grid(
            row=0, column=1, sticky="ew", padx=(5, 0))
        self.crowded_note_label = tk.Label(self.crowded_frame, text="", bg=INK, fg=MUTED,
                                           font=self.fonts["small"], anchor="w", justify="left",
                                           wraplength=WIDTH - 80)
        self.crowded_note_label.pack(fill="x", padx=(25, 0), pady=(0, 2))

    def select_quick(self, var_name: str, value: str) -> None:
        self.vars[var_name].set(value)
        self.chose()

    def open_menu_picker(self, box, var_name: str, items) -> None:
        tk = self.tk
        self.close_leader_picker()
        menu = tk.Menu(self.root, tearoff=0)
        current = self.vars[var_name].get()
        for key, label in items:
            prefix = "✓ " if key == current else "   "
            menu.add_command(label=prefix + label,
                             command=lambda k=key: self.select_quick(var_name, k))
        try:
            menu.tk_popup(box.winfo_rootx(), box.winfo_rooty() + box.winfo_height())
        finally:
            menu.grab_release()

    def close_leader_picker(self) -> None:
        popup = self._leader_popup
        self._leader_popup = None
        if popup is not None:
            try:
                popup.destroy()
            except Exception:  # noqa: BLE001
                pass

    def open_leader_picker(self, box, var_name: str, items) -> None:
        """Searchable Leader / Civ picker dialog: keeps keyboard focus working
        natively on macOS and Windows without overflowing a 78-row menu."""
        tk = self.tk
        if self._leader_popup is not None:
            self.close_leader_picker()
            return
        popup = tk.Toplevel(self.root)
        self._leader_popup = popup
        popup.title("Choose Leader / Civ")
        popup.configure(bg=PANEL)
        popup.transient(self.root)
        popup.resizable(False, False)
        popup.protocol("WM_DELETE_WINDOW", self.close_leader_picker)
        width = max(box.winfo_width(), 380)
        height = 360
        screen_w = self.root.winfo_screenwidth()
        screen_h = self.root.winfo_screenheight()
        x = max(16, min(box.winfo_rootx(), screen_w - width - 16))
        y = box.winfo_rooty() + box.winfo_height() + 4
        if y + height > screen_h - 48:
            y = max(24, box.winfo_rooty() - height - 4)
        popup.geometry(f"{width}x{height}+{x}+{y}")

        shell = tk.Frame(popup, bg=PANEL)
        shell.pack(fill="both", expand=True, padx=10, pady=10)
        tk.Label(shell, text="Filter by leader or civilization", bg=PANEL, fg=MUTED,
                 font=self.fonts["small"], anchor="w").pack(fill="x", pady=(0, 4))
        query = tk.StringVar()
        search = tk.Entry(shell, textvariable=query, bg=INK, fg=TEXT, insertbackground=GOLD,
                          font=self.fonts["body"], relief="flat", highlightbackground=LINE,
                          highlightcolor=GOLD, highlightthickness=1)
        search.pack(fill="x", pady=(0, 8))

        body = tk.Frame(shell, bg=PANEL)
        body.pack(fill="both", expand=True)
        scroll = tk.Scrollbar(body, orient="vertical")
        listbox = tk.Listbox(body, bg=INK, fg=TEXT, selectbackground=GOLD,
                             selectforeground=GOLD_INK, activestyle="none",
                             font=self.fonts["body"], relief="flat", highlightthickness=0,
                             yscrollcommand=scroll.set)
        scroll.configure(command=listbox.yview)
        listbox.pack(side="left", fill="both", expand=True)
        scroll.pack(side="right", fill="y")

        shown_keys: list[str] = []

        def populate(*_args) -> None:
            needle = _sort_key(query.get().strip())
            listbox.delete(0, "end")
            shown_keys.clear()
            current = self.vars[var_name].get()
            pick_at = 0
            for key, label in items:
                if needle and needle not in _sort_key(label):
                    continue
                if key == current:
                    pick_at = len(shown_keys)
                shown_keys.append(key)
                listbox.insert("end", label)
            if shown_keys:
                listbox.configure(fg=TEXT)
                listbox.selection_clear(0, "end")
                listbox.selection_set(pick_at)
                listbox.see(pick_at)
            else:
                listbox.configure(fg=MUTED)
                listbox.insert("end", "No matching leaders")

        def commit(_event=None) -> str:
            if not shown_keys:
                return "break"
            sel = listbox.curselection()
            if sel and sel[0] < len(shown_keys):
                self.select_quick(var_name, shown_keys[sel[0]])
                self.close_leader_picker()
            return "break"

        def on_click_release(event) -> str:
            if not shown_keys:
                return "break"
            index = listbox.nearest(event.y)
            bbox = listbox.bbox(index)
            if not bbox or not (bbox[1] <= event.y <= bbox[1] + bbox[3]):
                return "break"
            listbox.selection_clear(0, "end")
            listbox.selection_set(index)
            return commit()

        def move(delta: int) -> str:
            if not shown_keys:
                return "break"
            sel = listbox.curselection()
            at = (sel[0] + delta) % len(shown_keys) if sel else 0
            listbox.selection_clear(0, "end")
            listbox.selection_set(at)
            listbox.see(at)
            return "break"

        def on_focus_out(_event=None) -> None:
            def check() -> None:
                if self._leader_popup is not popup:
                    return
                try:
                    focused = popup.focus_get()
                    if focused is None or focused.winfo_toplevel() is not popup:
                        self.close_leader_picker()
                except Exception:  # noqa: BLE001
                    pass

            try:
                popup.after(120, check)
            except Exception:  # noqa: BLE001
                pass

        query.trace_add("write", populate)
        populate()
        listbox.bind("<ButtonRelease-1>", on_click_release)
        listbox.bind("<Return>", commit)
        search.bind("<Return>", commit)
        search.bind("<Down>", lambda _e: move(1))
        search.bind("<Up>", lambda _e: move(-1))
        popup.bind("<Escape>", lambda _e: (self.close_leader_picker(), "break")[1])
        popup.bind("<FocusOut>", on_focus_out)
        search.focus_set()

    def paint_quick(self) -> None:
        for var_name, (label_widget, names) in self.quick_pickers.items():
            value = self.vars[var_name].get()
            label = names.get(value, value)
            if var_name == "leader":
                label = truncate_label(label, 28)
            label_widget.configure(text=label)
        self.quick_note_label.configure(text=quick_note(self.options, self.leader_names))
        showing = bool(self.quick_frame.winfo_manager())
        want = self.vars["setup"].get() == SETUPS[0][0]
        if want and not showing:
            self.quick_frame.pack(after=self.setup_box, anchor="w", fill="x")
            self.fit()
        elif not want and showing:
            self.close_leader_picker()
            self.quick_frame.pack_forget()
            self.fit()

    def paint_crowded(self) -> None:
        for var_name, (label_widget, names) in self.crowded_pickers.items():
            value = self.vars[var_name].get()
            label = names.get(value, value)
            if var_name == "leader":
                label = truncate_label(label, 28)
            label_widget.configure(text=label)
        self.crowded_note_label.configure(
            text=crowded_note(self.options, self.leader_names, self.seat_ratings))
        showing = bool(self.crowded_frame.winfo_manager())
        want = self.vars["setup"].get() == CROWDED_SETUP
        if want and not showing:
            self.crowded_frame.pack(after=self.setup_box, anchor="w", fill="x")
            self.fit()
        elif not want and showing:
            self.close_leader_picker()
            self.crowded_frame.pack_forget()
            self.fit()

    def toggle_more(self) -> None:
        self.more_open = not self.more_open
        self.paint_more()
        self.fit()
        if self.more_open:
            # What was opened is the last thing on the screen: show it.
            self.root.update_idletasks()
            self.choices_view.configure(scrollregion=self.choices_view.bbox("all"))
            self.choices_view.yview_moveto(1.0)

    def paint_more(self) -> None:
        """The line that opens the lesser options says what they are set to,
        so a choice made there is never out of sight."""
        if self.vars["setup"].get() == SINGLE_SETUP:
            return
        waits, sounds = dict(WAITS), dict(SOUNDS)
        now = " · ".join((waits.get(self.vars["wait"].get(), ""),
                          sounds.get(self.vars["sound"].get(), ""),
                          "Shorter waits" if self.vars["fast"].get() else "Full-length waits"))
        if self.more_open:
            self.more_toggle.configure(text="▾  FEWER OPTIONS")
            self.more.pack(fill="x", after=self.more_toggle)
        else:
            self.more_toggle.configure(text=f"▸  MORE OPTIONS   ({now})")
            self.more.pack_forget()

    def mark_scroll(self, first, last) -> None:
        """Draw which part of the choices is in sight (the canvas reports it)."""
        try:
            first, last = float(first), float(last)
            mark = self.choices_mark
            mark.delete("all")
            if (first, last) != (0.0, 1.0):
                height = max(1, mark.winfo_height())
                mark.create_rectangle(0, 0, 5, height, fill=LINE, outline="")
                mark.create_rectangle(0, first * height, 5, max(last * height, first * height + 12),
                                      fill=GOLD, outline="")
        except Exception:  # noqa: BLE001 - a mark is never worth an error
            pass

    @staticmethod
    def _is_descendant(widget, ancestor) -> bool:
        cur = widget
        while cur is not None:
            if cur is ancestor:
                return True
            cur = getattr(cur, "master", None)
        return False

    def wheel(self, event) -> None:
        """The mouse wheel moves the choices when they do not all fit, without
        hijacking scrolling inside Details or the Leader picker popup."""
        try:
            widget = getattr(event, "widget", None)
            if widget is not None:
                if self._is_descendant(widget, self.details_frame):
                    return
                if self._leader_popup is not None and self._is_descendant(widget, self._leader_popup):
                    return
            first, last = self.choices_view.yview()
            if (first, last) != (0.0, 1.0) and self.choices_box.winfo_ismapped():
                self.choices_view.yview_scroll(-1 if event.delta > 0 else 1, "units")
        except Exception:  # noqa: BLE001 - a wheel is never worth an error
            pass

    def fit(self) -> None:
        """Make the window as tall as what it shows, within the screen: the
        seat picker and the lesser options each add rows. What still does not
        fit scrolls (`choices_view`). Preserves any wider width the user chose,
        and the height once they have made it their own: `fit` runs on every
        change of screen, and used to grow a window back over what it was tiled
        beside."""
        root = self.root
        try:
            root.update_idletasks()
            self.choices_view.configure(height=self.choices.winfo_reqheight())
            root.update_idletasks()
            room = root.winfo_screenheight() - 96
            height = max(560, min(max(HEIGHT, root.winfo_reqheight()), room))
            cur_w, cur_h = root.winfo_width(), root.winfo_height()
            # Neither what `fit` set last nor what it set it from (a resize the
            # window manager has not carried out yet): the player's own.
            if cur_h > 1 and cur_h not in self._fitted:
                height = cur_h
            width = cur_w if cur_w > WIDTH else WIDTH
            if height != cur_h or width != cur_w:
                root.geometry(f"{width}x{height}")
                if height != cur_h:
                    self._fitted = (cur_h, height)
        except Exception:  # noqa: BLE001 - a size is never worth a failed draw
            pass

    def build_seats(self, parent) -> None:
        """The seat picker, under "Choose each seat": one line per row of the
        Hot Seat table after the player's. A click steps a seat to the next
        choice (`seat_choices`), a right click back. Shown only while that
        preset is chosen; `pack_forget` while not, or the frame keeps its
        height."""
        tk = self.tk
        self.seat_ratings = published_ratings(PUBLISHED_ELO)
        lanes = {k: lane for k, (_h, lane) in AGENTS.items()}
        handles = {k: handle for k, (handle, _l) in AGENTS.items()}
        self.seat_options = seat_choices(lanes, handles, self.seat_ratings)
        self.seat_frame = tk.Frame(parent, bg=INK)
        self.seat_labels = []
        for row in range(SEATS):
            line = tk.Frame(self.seat_frame, bg=INK, cursor="hand2")
            line.pack(anchor="w", pady=1, padx=(25, 0))
            tk.Label(line, text=f"Player {row + 2}", width=9, anchor="w", bg=INK, fg=MUTED,
                     font=self.fonts["small"]).pack(side="left")
            shown = tk.Label(line, text="", anchor="w", bg=INK, fg=GOLD, font=self.fonts["body"])
            shown.pack(side="left")
            self.seat_labels.append(shown)

            for widget in (line, shown):
                widget.bind("<Button-1>", lambda e, row=row: self.step_seat(row, 1))
                widget.bind("<Button-2>", lambda e, row=row: self.step_seat(row, -1))
                widget.bind("<Button-3>", lambda e, row=row: self.step_seat(row, -1))
        tk.Label(self.seat_frame, text="Click a seat to change it. Rows past your map's player "
                 "count are left out.", anchor="w", bg=INK, fg=MUTED,
                 font=self.fonts["small"]).pack(anchor="w", padx=(25, 0), pady=(2, 0))

    def build_crowded_seats(self, parent) -> None:
        """The 6-opponent seat picker for Crowded 7/4P Pangaea (Players 2..7):
        defaults to top 3 CIVVIS agents, 2 Firaxis Deity AIs, and 1 no-cheat Prince AI."""
        tk = self.tk
        lanes = {k: lane for k, (_h, lane) in AGENTS.items()}
        handles = {k: handle for k, (handle, _l) in AGENTS.items()}
        self.crowded_seat_options = crowded_seat_choices(
            lanes, handles, self.seat_ratings, allow_civvis=True)
        self.crowded_ai_seat_options = crowded_seat_choices(
            lanes, handles, self.seat_ratings, allow_civvis=False)
        self.crowded_seats_section = tk.Frame(parent, bg=INK)
        header = tk.Frame(self.crowded_seats_section, bg=INK)
        header.pack(fill="x", pady=(8, 2))
        tk.Label(header, text="CROWDED 7/4P LINEUP (6 OPPONENTS)", bg=INK, fg=MUTED,
                 font=self.fonts["small"], anchor="w").pack(side="left")
        self.crowded_reset_btn = tk.Label(header, text="Reset defaults", bg=INK, fg=GOLD,
                                          font=self.fonts["small"], cursor="hand2")
        self.crowded_reset_btn.bind("<Button-1>", lambda _e: self.reset_crowded_seats())
        self.crowded_seat_labels = []
        for row in range(CROWDED_OPPONENTS):
            line = tk.Frame(self.crowded_seats_section, bg=INK, cursor="hand2")
            line.pack(anchor="w", pady=1, padx=(25, 0))
            tk.Label(line, text=f"Player {row + 2}", width=9, anchor="w", bg=INK, fg=MUTED,
                     font=self.fonts["small"]).pack(side="left")
            shown = tk.Label(line, text="", anchor="w", bg=INK, fg=GOLD, font=self.fonts["body"])
            shown.pack(side="left")
            self.crowded_seat_labels.append(shown)
            for widget in (line, shown):
                widget.bind("<Button-1>", lambda e, row=row: self.step_crowded_seat(row, 1))
                widget.bind("<Button-2>", lambda e, row=row: self.step_crowded_seat(row, -1))
                widget.bind("<Button-3>", lambda e, row=row: self.step_crowded_seat(row, -1))
        tk.Label(self.crowded_seats_section,
                 text="Click a seat to change it (Player 7 stays Civ VI's AI; CIVVIS plays up to "
                      "5 seats with no AI cheats).",
                 anchor="w", bg=INK, fg=MUTED, font=self.fonts["small"],
                 justify="left", wraplength=WIDTH - 80).pack(anchor="w", padx=(25, 0), pady=(2, 0))

    def step_crowded_seat(self, row: int, by: int) -> None:
        options = self.crowded_seat_options if row < SEATS else self.crowded_ai_seat_options
        keys = [key for key, _label in options]
        seats = list(self.options.crowded_plan(self.seat_ratings))
        at = keys.index(seats[row]) if seats[row] in keys else 0
        next_idx = (at + by) % len(keys)
        seats[row] = keys[next_idx]
        if row < SEATS and not any(seat in AGENTS for seat in seats[:SEATS]):
            # Keep at least one active CIVVIS seat.
            for step in range(2, len(keys) + 1):
                candidate = keys[(at + step * by) % len(keys)]
                if candidate in AGENTS:
                    seats[row] = candidate
                    break
        self.options.crowded_seats = (
            None if seats == default_crowded_seats(self.seat_ratings) else seats
        )
        self.chose()

    def reset_crowded_seats(self) -> None:
        self.options.crowded_seats = None
        self.chose()

    def step_seat(self, row: int, by: int) -> None:
        keys = [key for key, _label in self.seat_options]
        seats = list(self.options.seats)
        at = keys.index(seats[row]) if seats[row] in keys else 0
        seats[row] = keys[(at + by) % len(keys)]
        active = self.options.active_seats()
        if all(seat == FIRAXIS for seat in seats) or (
                self.options.setup == SETUPS[0][0] and row < active
                and all(seat == FIRAXIS for seat in seats[:active])):
            seats[row] = keys[(at + 2 * by) % len(keys)]  # one active seat stays CIVVIS's
        self.options.seats = seats
        self.chose()

    def paint_mods(self) -> None:
        snap = self.session.snapshot if self.session else None
        states = snap.mods_ready if snap else None
        steam = snap.steam if snap else None
        self.mods_note_label.configure(
            text=mods_status_text(bool(self.vars["standard_mods"].get()),
                                  bool(self.vars["bbs"].get()), states,
                                  steam_running=steam))

    def paint_seats(self) -> None:
        names = dict(self.seat_options)
        active = self.options.active_seats()
        size_word = dict(MAP_SIZES).get(self.options.map_size, "").split(" (", 1)[0]
        for idx, (label, seat) in enumerate(zip(self.seat_labels, self.options.seats)):
            text = seat_text(names.get(seat, seat), self.options.setup)
            unused = self.options.setup == SETUPS[0][0] and idx >= active
            if unused and size_word:
                text = f"{text}  (not used on {size_word} map)"
            label.configure(text=text, fg=MUTED if (seat == FIRAXIS or unused) else GOLD)
        note = opponents_note(self.vars["opponents"].get(), self.seat_ratings)
        self.opponents_note_label.configure(text=note)
        note_showing = bool(self.opponents_note_label.winfo_manager())
        if note and not note_showing:
            self.opponents_note_label.pack(after=self.marks_holder(EACH), fill="x", padx=(25, 0), pady=(2, 0))
        elif not note and note_showing:
            self.opponents_note_label.pack_forget()
        showing = bool(self.seat_frame.winfo_manager())
        if self.vars["opponents"].get() == EACH and not showing:
            # Right under the preset that opened it.
            self.seat_frame.pack(after=self.marks_holder(EACH), anchor="w", fill="x")
            self.fit()
            try:
                self.root.update_idletasks()
                bbox = self.choices_view.bbox("all")
                if bbox:
                    self.choices_view.configure(scrollregion=bbox)
                    total = max(1, bbox[3] - bbox[1])
                    view_h = max(1, self.choices_view.winfo_height())
                    if total > view_h:
                        bottom = self.seat_frame.winfo_y() + self.seat_frame.winfo_reqheight()
                        target = 1.0 if not self.more_open else max(
                            0.0, min(1.0, (bottom - view_h + 16) / total))
                        self.choices_view.yview_moveto(target)
            except Exception:  # noqa: BLE001 - scrolling is advisory
                pass
        elif self.vars["opponents"].get() != EACH and showing:
            self.seat_frame.pack_forget()
            self.fit()

    def paint_crowded_seats(self) -> None:
        if self.vars["setup"].get() == SINGLE_SETUP:
            return  # `paint_single` has the page
        want_crowded = self.vars["setup"].get() == CROWDED_SETUP
        names = dict(self.crowded_seat_options)
        names.update(dict(self.crowded_ai_seat_options))
        plan = self.options.crowded_plan(self.seat_ratings)
        for label, seat in zip(self.crowded_seat_labels, plan):
            label.configure(
                text=names.get(seat, seat),
                fg=GOLD if seat in AGENTS else MUTED,
            )
        custom = self.options.crowded_seats is not None
        reset_showing = bool(self.crowded_reset_btn.winfo_manager())
        if custom and not reset_showing:
            self.crowded_reset_btn.pack(side="right")
        elif not custom and reset_showing:
            self.crowded_reset_btn.pack_forget()
        opponents_showing = bool(self.opponents_section.winfo_manager())
        crowded_showing = bool(self.crowded_seats_section.winfo_manager())
        changed = False
        if want_crowded:
            if opponents_showing:
                self.opponents_section.pack_forget()
                changed = True
            if not crowded_showing:
                self.crowded_seats_section.pack(before=self.more_toggle, fill="x")
                changed = True
        else:
            if crowded_showing:
                self.crowded_seats_section.pack_forget()
                changed = True
            if not opponents_showing:
                self.opponents_section.pack(before=self.more_toggle, fill="x")
                changed = True
        if changed:
            self.fit()

    def choice_holder(self, option: str, key: str):
        """The line of the choice `(option, key)`."""
        for mark, name, choice_key in self.marks:
            if name == option and choice_key == key:
                return mark.master
        raise KeyError((option, key))

    def marks_holder(self, key: str):
        """The line of the opponents choice `key`."""
        return self.choice_holder("opponents", key)

    def follow_civ(self) -> None:
        """The "Start by itself" box was pressed: done beside the window, and said below."""
        on = bool(self.vars["with_civ"].get())
        if on != self.with_civ:
            self.with_civ, self.note = on, ""
            threading.Thread(target=lambda: self.results.put(("with_civ", with_civ(on))), daemon=True).start()

    def paint_marks(self) -> None:
        for mark, name, key in self.marks:
            value = self.vars[name].get()
            on = bool(value) if key is None else value == key
            mark.delete("all")
            if key is None:
                mark.create_rectangle(3, 3, 15, 15, outline=GOLD if on else MUTED,
                                      fill=GOLD if on else INK, width=1.5)
                if on:
                    mark.create_line(5.5, 9.5, 8, 12, 12.5, 6, fill=GOLD_INK, width=2)
            else:
                mark.create_oval(3, 3, 15, 15, outline=GOLD if on else MUTED, width=1.5)
                if on:
                    mark.create_oval(6.5, 6.5, 11.5, 11.5, fill=GOLD, outline=GOLD)

    def chose(self) -> None:
        self.options = Options(self.vars["opponents"].get(), self.vars["wait"].get(),
                               self.vars["sound"].get(), bool(self.vars["fast"].get()),
                               list(self.options.seats), setup=self.vars["setup"].get(),
                               leader=self.vars["leader"].get(),
                               difficulty=self.vars["difficulty"].get(),
                               speed=self.vars["speed"].get(),
                               map_script=self.vars["map_script"].get(),
                               map_size=self.vars["map_size"].get(),
                               standard_mods=bool(self.vars["standard_mods"].get()),
                               bbs=bool(self.vars["bbs"].get()),
                               custom_install=self.options.custom_install,
                               crowded_seats=(list(self.options.crowded_seats)
                                              if self.options.crowded_seats is not None else None))
        self.session.options = self.options
        self.options.save(self.options_path)
        self.follow_civ()
        self.paint_marks()
        self.paint_single()
        self.paint_quick()
        self.paint_crowded()
        self.paint_mine()
        self.paint_resume()
        self.paint_mods()
        self.paint_seats()
        self.paint_crowded_seats()
        self.paint_more()

    # ---- drawing

    def draw(self, view: View) -> None:
        tk = self.tk
        changed = self.view is None or view != self.view
        if (self.view is None or view.phase != self.view.phase
                or view.notice != self.view.notice):
            trace(view)
        self.view = view
        if changed:
            colour = {"good": GOOD, "warn": WARN}.get(view.tone, TEXT)
            self.title.configure(text=view.title, fg=colour)
            if view.notice:
                self.notice.configure(text=view.notice)
                self.notice.pack(fill="x", pady=(0, 4), before=self.title)
                if self.session.snapshot.civ_pid is not None:
                    self.notice_action.pack(anchor="w", pady=(0, 10), after=self.notice)
                else:
                    self.notice_action.pack_forget()
            else:
                self.notice.pack_forget()
                self.notice_action.pack_forget()
            self.body.configure(text=view.body)
            for child in self.steps.winfo_children():
                child.destroy()
            # An emptied frame keeps the height its rows gave it: take it out.
            self.steps.pack_forget()
            if view.steps:
                self.steps.pack(fill="x", after=self.body)
            for number, step in enumerate(view.steps, 1):
                row = tk.Frame(self.steps, bg=PANEL)
                row.pack(fill="x", pady=(8, 0))
                tk.Label(row, text=str(number), bg=PANEL, fg=GOLD, font=self.fonts["title"],
                         width=2, anchor="n").pack(side="left", anchor="n")
                tk.Label(row, text=step, bg=PANEL, fg=TEXT, font=self.fonts["body"],
                         anchor="w", justify="left",
                         wraplength=WIDTH - 140).pack(side="left", fill="x")
            self.primary.pack_forget()
            self.secondary.pack_forget()
            if view.primary:
                self.primary.configure(text=view.primary[0])
                self.primary.pack(side="left")
            if view.secondary:
                self.secondary.configure(text=view.secondary[0])
                self.secondary.pack(side="left", padx=(14 if view.primary else 0, 0))
            if view.busy:
                self.bar.pack(fill="x", pady=(14, 0), before=self.buttons)
            else:
                self.bar.pack_forget()
            if view.options:
                self.choices_box.pack(fill="both", expand=True, padx=(24, 13), pady=(6, 0))
            else:
                self.close_leader_picker()
                self.choices_box.pack_forget()
            self.fit()
        snapshot = self.session.snapshot
        checks = checks_text(snapshot, self.vars["setup"].get() == SINGLE_SETUP)
        lines = ((snapshot.log_tail or self.session.own_output())
                 if self.details_open else None)
        mods_text = mods_status_text(self.options.standard_mods, self.options.bbs,
                                     snapshot.mods_ready, steam_running=snapshot.steam)
        path_warning = (
            f"Runs folder ({self.runs}) contains an apostrophe ('): set CIVVIS_HOTSEAT_RUNS "
            f"to a path without apostrophes before pressing Play."
            if "'" in str(self.runs) else ""
        )
        note_text = (self.note or path_warning
                     or ("  ".join(snapshot.mod_warnings[:2]) if snapshot.mod_warnings else ""))
        note_warn = not self.note and (bool(path_warning) or bool(snapshot.mod_warnings))
        saves_key = tuple((s.get("name"), s.get("age"), s.get("auto")) for s in snapshot.recent_saves)
        around = (checks, note_text, note_warn, lines, mods_text, saves_key)
        if around == self.around:
            return
        self.around = around
        self.checks.configure(text=around[0])
        self.mods_note_label.configure(text=mods_text)
        if self.vars["setup"].get() == "resume":
            self.paint_resume()
        if note_text:
            self.message.configure(text=note_text, fg=WARN if note_warn else MUTED)
            self.message.pack(fill="x", pady=(12, 0))
        else:
            self.message.pack_forget()
        if lines is not None:
            sig_state = bundle_signing_state()
            signed = sig_state in ("notarized", "developer-id", "authenticode") if sig_state else None
            default_detail = first_run_guidance(signed=signed) if FROZEN else "Nothing yet."
            body_text = "\n".join(lines) or default_detail
            if body_text != self._last_details_text:
                self._last_details_text = body_text
                self.details.configure(state="normal")
                self.details.delete("1.0", "end")
                self.details.insert("1.0", body_text)
                self.details.configure(state="disabled")
                self.details.see("end")

    def animate(self) -> None:
        """The moving bar: a third of the track sweeping left to right."""
        if self.view is None or not self.view.busy:
            return
        width = max(self.bar.winfo_width(), 1)
        self.bar_at = (self.bar_at + 0.02) % 1.4
        left = (self.bar_at - 0.4) * width
        self.bar.delete("all")
        self.bar.create_rectangle(left, 0, left + 0.4 * width, 4, fill=GOLD, width=0)

    # ---- the loop

    def poll_machine(self) -> None:
        """Off the window's thread: reading the machine starts a `ps` and the
        first reading imports the harness. Wakes immediately on user actions
        and polls faster during startup/transition phases."""
        while not self.closing:
            started = time.monotonic()
            try:
                self.results.put(("snapshot", self.session.reader.read()))
            except (Exception, SystemExit) as error:  # noqa: BLE001 - shown, never fatal
                self.results.put(("note", f"{type(error).__name__}: {error}"))
            phase = self.view.phase if self.view is not None else "checking"
            wait = max(0.05, poll_interval(phase) - (time.monotonic() - started))
            self._poll_wake.wait(wait)
            self._poll_wake.clear()

    def tick(self) -> None:
        if self.closing:
            return
        try:
            while True:
                kind, payload = self.results.get_nowait()
                if kind == "snapshot":
                    self.session.take(payload)
                elif kind == "update":
                    label, url = payload
                    self._update_url = url
                    self.update_badge.configure(text=f"{label} ↗")
                    self.update_badge.pack(side="right", anchor="center")
                else:
                    self.note = payload
                    if kind == "with_civ":  # what is so, whatever was asked for
                        self.with_civ = start_with_civ.is_on()
                        self.vars["with_civ"].set(self.with_civ)
                        self.paint_marks()
        except queue.Empty:
            pass
        self.draw(self.session.view())
        self.animate()
        self.root.after(50, self.tick)

    # ---- actions

    def press(self, which: str) -> None:
        pair = getattr(self.view, which, None) if self.view else None
        if pair:
            self.act(pair[1])

    def act(self, action: str) -> None:
        self.note = ""
        if action == "play":
            self.session.play()
            self._poll_wake.set()
        elif action == "cancel":
            self.session.cancel()
            self._poll_wake.set()
        elif action == "stop":
            self.session.stop()
            self._poll_wake.set()
        elif action == "launch":
            self.session.launch()
            self._poll_wake.set()
        elif action == "refresh":
            self.note = "Looking again."
            self._poll_wake.set()
        elif action == "settings":
            open_url(APP_MANAGEMENT_URL)
        elif action == "help":
            open_url(HELP_URL)
        elif action == "site":
            # In the player's own default browser, and only when asked: the
            # home page runs a live game, which costs a small computer dearly
            # beside Civilization VI.
            open_url(SITE_URL)
        elif action == "records":
            self.runs.mkdir(parents=True, exist_ok=True)
            open_url(str(self.runs))
        elif action == "details":
            self.details_open = not self.details_open
            if self.details_open:
                # Pack before choices_box so Tk allocates Details' height before
                # the scrollable choices cavity, preventing 0px starvation on 768p screens.
                pack_kw = {"side": "bottom", "fill": "x", "padx": 24, "pady": (8, 0)}
                if self.choices_box.winfo_manager():
                    pack_kw["before"] = self.choices_box
                self.details_frame.pack(**pack_kw)
            else:
                self.details_frame.pack_forget()
            self.fit()
        elif action == "report":
            snapshot = self.session.snapshot
            text = report_text(self.bundle_line, self.view, snapshot, self.vars["setup"].get(),
                               snapshot.log_tail or self.session.own_output())
            try:
                self.root.clipboard_clear()
                self.root.clipboard_append(text)
                self.note = ("The technical details are copied. In the form that opened in your browser, "
                             "say what happened and paste them below it. Anybody can read a report.")
            except Exception:  # noqa: BLE001
                self.note = "Say what happened in the form that opened in your browser."
            open_url(REPORT_URL)
        elif action == "copy_log":
            text = without_names(f"{self.bundle_line}\n{self._last_details_text or ''}".strip())
            try:
                self.root.clipboard_clear()
                self.root.clipboard_append(text)
                self.copy_log_btn.configure(text="Copied ✓")
                self.root.after(1500, lambda: self.copy_log_btn.configure(text="Copy log"))
            except Exception:  # noqa: BLE001
                pass
        elif action == "focus_civ":
            pid = self.session.snapshot.civ_pid
            if pid is not None:
                res = self.session.bring_forward(pid, True)
                if res == "off":
                    self.note = "Switch to Civilization VI from your Dock or Taskbar."
            else:
                self.note = "Civilization VI is not running right now."
        elif action == "locate":
            from tkinter import filedialog  # noqa: PLC0415

            chosen = filedialog.askdirectory(title="Select Civilization VI install folder")
            if chosen:
                folder = Path(chosen)
                if folder.name == "Civ6.app" and folder.parent.is_dir():
                    folder = folder.parent
                looks_valid = any((folder / marker).exists() for marker in (
                    "Civ6.app", "Base", "Assets", "DLC",
                    "CivilizationVI.exe", "CivilizationVI_DX12.exe",
                    Path("Base/Binaries/Win64Steam/CivilizationVI.exe"),
                    Path("Base/Binaries/Win64Steam/CivilizationVI_DX12.exe")))
                if not looks_valid:
                    self.note = ("That folder does not look like a Civilization VI install. "
                                 "Choose the folder containing Civ6.app or Base/.")
                else:
                    os.environ["CIV6_INSTALL"] = str(folder)
                    self.options.custom_install = str(folder)
                    self.options.save(self.options_path)
                    self.session.reader.invalidate_caches()
                    self.note = f"Using {folder}"
                    self._poll_wake.set()
        elif action == "saves":
            try:
                env, _hotseat, _launcher, _modinstall = backend()
                target = env.saves_dir() / "Hotseat"
                if not target.exists():
                    target = env.saves_dir()
                if target.exists():
                    open_url(str(target))
                else:
                    self.note = "No Civilization VI saves folder found yet."
            except Exception as error:  # noqa: BLE001
                self.note = f"Could not open saves folder: {error}"
        elif action == "stop_other":
            self.note = "Stopping it."
            threading.Thread(target=lambda: (self.results.put(("note", stop_other())),
                                             self._poll_wake.set()),
                             daemon=True).start()
        elif action == "remove":
            if self.session.want.playing or self.session.running():
                self.note = "Stop CIVVIS first."
                return
            self.note = "Removing CIVVIS from Civilization VI."
            threading.Thread(target=lambda: (self.results.put(("note", remove_mod())),
                                             self._poll_wake.set()),
                             daemon=True).start()

    def _finish_close(self) -> None:
        try:
            self.root.destroy()
        except Exception:  # noqa: BLE001
            pass

    def close(self) -> None:
        """Stop CIVVIS and clean up temporary mods after Civ VI exits.
        Work off the Tk thread so the window stays responsive."""
        from tkinter import messagebox  # noqa: PLC0415

        if self._closing_in_progress:
            return
        session = self.session
        running = session.running()
        loss = closing_loss(session.snapshot) if running else None
        if loss and not messagebox.askokcancel(
                "CIVVIS", f"CIVVIS is playing in your game. Stop it and close this window?\n\n{loss}"):
            return
        self._closing_in_progress = True
        self.closing = True
        self._poll_wake.set()
        if not running and not session.installed_here:
            self._finish_close()
            return
        try:
            self.title.configure(text="Closing CIVVIS…", fg=TEXT)
            self.body.configure(text="Cleaning up cleanly. Civilization VI stays open.")
            self.primary.pack_forget()
            self.secondary.pack_forget()
            self.root.update_idletasks()
        except Exception:  # noqa: BLE001
            pass

        def cleanup() -> None:
            if running:
                child = session.reader.child
                session.stop()
                if child is not None:
                    try:
                        child.wait(timeout=8)
                    except subprocess.TimeoutExpired:
                        try:
                            child.terminate()
                            child.wait(timeout=2)
                        except Exception:  # noqa: BLE001
                            pass
            elif session.installed_here:
                try:
                    remove_mod(closing=True)
                except Exception:  # noqa: BLE001
                    pass
            try:
                self.root.after(0, self._finish_close)
            except Exception:  # noqa: BLE001
                pass

        threading.Thread(target=cleanup, daemon=True).start()


# ------------------------------------------------------------------ entry

#: One fabricated reading per screen, for `--smoke` and the tests: every phase
#: `derive` can return, each reachable from the pair beside its name.
#: The sample screen `--smoke` opens the seat picker on: the first screen a
#: player meets that shows the choices.
PICKER_SCREEN = "ready"


def sample_screens() -> list[tuple[str, Snapshot, Want]]:
    here = "/Applications/Civ VI"
    lobby = {"hotseat": True, "players": [{"id": 0, "slot": "human"}, {"id": 1, "slot": "human"},
                                          {"id": 2, "slot": "human"}]}
    game = dict(install=here, civ_running=True, menu_ready=True, mod_installed=True,
                child_running=True, harness_installed=True)
    playing = dict(playing=True, started=True, launched_at=0.0, now=10.0)
    return [
        ("checking", Snapshot(unread=True), Want()),
        ("missing", Snapshot(install_error="not found"), Want()),
        ("ready", Snapshot(install=here), Want()),
        ("other", Snapshot(install=here, other_harness="hotseat-1"), Want()),
        ("stopped", Snapshot(install=here), Want(ended="stopped (signal 15)")),
        ("quit_civ", Snapshot(install=here, civ_running=True), Want(playing=True)),
        ("stopping", Snapshot(**game), Want(**playing, stopping=True)),
        ("restart_civ", Snapshot(**game, verdict="not_loaded"), Want(**playing)),
        ("wrong_mode", Snapshot(**game, verdict="not_hotseat"), Want(**playing)),
        ("installing", Snapshot(install=here), Want(playing=True, started=True)),
        ("launching", Snapshot(install=here, harness_installed=True, child_running=True),
         Want(**playing)),
        ("closed", Snapshot(install=here, harness_installed=True, child_running=True),
         Want(playing=True, started=True, launched_at=0.0, now=LAUNCH_LATE_S + 1)),
        ("loading", Snapshot(**{**game, "menu_ready": False}), Want(**playing)),
        ("lobby", Snapshot(**game), Want(**playing)),
        ("start_screen", Snapshot(**game, front_installed=True, start_screen=True),
         Want(**playing)),
        ("opening", Snapshot(**game, front_installed=True, menu_ready_s=5.0), Want(**playing)),
        ("setup", Snapshot(**game, front_installed=True, front="opened", menu_ready_s=20.0),
         Want(**playing)),
        ("quick", Snapshot(**game, front_installed=True, quick_installed=True, front="opened",
                           menu_ready_s=20.0, front_opened_s=2.0), Want(**playing)),
        ("problem", Snapshot(**game, lobby={"players": [{"id": 0, "slot": "human"}]},
                             problems=["Only your row is Human, so CIVVIS has no seat to play."]),
         Want(**playing)),
        ("starting", Snapshot(**game, lobby=lobby, civvis=[1, 2]), Want(**playing)),
        ("your_turn", Snapshot(**game, lobby=lobby, civvis=[1, 2],
                               turn={"turn": 12, "player": 0, "human": True}), Want(**playing)),
        ("civvis_turn", Snapshot(**game, lobby=lobby, civvis=[1, 2],
                                 turn={"turn": 12, "player": 2, "human": False}), Want(**playing)),
        ("single_ready", Snapshot(**game, single={"phase": "ready"}), Want(**playing, single=True)),
        ("single_restart", Snapshot(**game, civ_pid=1, single={"phase": "restart"}),
         Want(**playing, single=True)),
        ("single_playing", Snapshot(**game, single={"phase": "playing", "seats": [1, 2, 3, 4, 5],
                                                    "turn": 12}), Want(**playing, single=True)),
        ("single_none", Snapshot(**game, single={"phase": "playing", "seats": [], "turn": 1}),
         Want(**playing, single=True)),
        ("game_over", Snapshot(**game, lobby=lobby, civvis=[1, 2],
                               game_result={"kind": "victory", "team": 0,
                                            "victory_type": "VICTORY_SCIENCE", "turn": 180}),
         Want(**playing)),
        ("permission", Snapshot(install=here),
         Want(failure="PermissionError: [Errno 1] Operation not permitted")),
        ("busy", Snapshot(install=here), Want(failure="another run holds Civ VI: ladder-7")),
        ("broken", Snapshot(install=here), Want(failure="no civvis_orders binary found")),
        ("gave_up", Snapshot(install=here),
         Want(failure="stopped", ended="CIVVIS could not prepare the rivals' turns. Disk full", single=True)),
        ("failed", Snapshot(install=here), Want(failure="Traceback\nValueError: something else")),
    ]


def trace(view: View, environ: dict | None = None) -> None:
    """One line for a screen the window began to show, where `CIVVIS_PLAY_TRACE` says."""
    target = (os.environ if environ is None else environ).get(TRACE_ENV)
    if not target:
        return
    try:
        with open(target, "a", encoding="utf-8") as handle:
            handle.write(json.dumps({"utc": datetime.now(timezone.utc).strftime(
                "%Y-%m-%dT%H:%M:%SZ"), "phase": view.phase, "title": view.title,
                **({"notice": view.notice} if view.notice else {})}) + "\n")
    except OSError:
        pass


def extra_flags(environ: dict | None = None) -> list[str]:
    """`CIVVIS_PLAY_EXTRA_FLAGS`, as harness options."""
    import shlex  # noqa: PLC0415
    return shlex.split((os.environ if environ is None else environ).get(EXTRA_FLAGS_ENV, ""))


def runs_folder() -> Path:
    """Where the harness keeps its runs (`civ6_hotseat.RUN_ROOT`), read the way
    it reads it, without importing the harness for the first screen."""
    named = os.environ.get("CIVVIS_HOTSEAT_RUNS", "")
    return Path(named).expanduser() if named else Path.home() / "civvis-civ6-runs" / "hotseat"


def shoot(root, target: Path) -> bool:
    """A picture of the window as the screen shows it (macOS: `screencapture`
    of its rectangle). False where there is no way to take one."""
    if sys.platform != "darwin":
        return False
    root.update()
    time.sleep(0.25)  # the window server draws after Tk says it has
    root.update()
    box = f"{root.winfo_rootx()},{root.winfo_rooty()},{root.winfo_width()},{root.winfo_height()}"
    try:
        done = subprocess.run(["screencapture", "-x", "-R", box, str(target)],
                              capture_output=True, timeout=60)
    except (OSError, subprocess.SubprocessError):
        return False
    return done.returncode == 0 and target.is_file()


def smoke(report: Path | None, shots: Path | None = None) -> int:
    """Draw every screen in a real window and leave: the frozen program's Tk
    works, and no screen's text breaks the layout code. With `shots`, a
    picture of each is kept there (macOS)."""
    import tempfile  # noqa: PLC0415
    import tkinter as tk  # noqa: PLC0415

    root = tk.Tk()
    drawn = []
    pictures = 0
    if shots:
        shots.mkdir(parents=True, exist_ok=True)
        root.attributes("-topmost", True)
    with tempfile.TemporaryDirectory() as scratch:
        app = App(root, Path(scratch), smoke=True)
        for name, snapshot, want in sample_screens():
            app.session.snapshot = snapshot
            view = derive(snapshot, want)
            app.draw(view)
            app.animate()
            root.update()
            if view.phase != name:
                raise SystemExit(f"app smoke: {name} drew {view.phase}")
            drawn.append(name)
            if shots:
                pictures += shoot(root, shots / f"{len(drawn):02d}-{name}.png")
        # The top selections under Quick game: visible on "quick", hidden on "mine",
        # tested on a screen that shows the choices (the last sample, "failed", does not).
        name, snapshot, want = next(s for s in sample_screens() if s[0] == PICKER_SCREEN)
        app.session.snapshot = snapshot
        app.draw(derive(snapshot, want))
        root.update()
        if not app.quick_frame.winfo_ismapped():
            raise SystemExit("app smoke: the quick game setup selectors are not on screen")
        app.open_leader_picker(app.quick_pickers["leader"][0].master, "leader", app.leader_options)
        root.update()
        app.close_leader_picker()
        root.update()
        app.select_quick("leader", "LEADER_TRAJAN")
        app.select_quick("speed", "GAMESPEED_STANDARD")
        app.select_quick("difficulty", "DIFFICULTY_EMPEROR")
        app.vars["bbs"].set(True)
        app.chose()
        root.update()
        if "Trajan" not in app.quick_note_label.cget("text"):
            raise SystemExit("app smoke: choosing a leader did not update the game note")
        if "Better Balanced Starts" not in app.quick_note_label.cget("text"):
            raise SystemExit("app smoke: enabling BBS did not update the game note")
        if "Better Balanced Starts" not in app.mods_note_label.cget("text"):
            raise SystemExit("app smoke: enabling BBS did not update the mods note")
        app.vars["standard_mods"].set(False)
        app.vars["bbs"].set(False)
        app.chose()
        root.update()
        if "vanilla" not in app.mods_note_label.cget("text").lower():
            raise SystemExit("app smoke: disabling mods did not update the mods note")
        app.vars["standard_mods"].set(True)
        app.vars["setup"].set(CROWDED_SETUP)
        app.chose()
        root.update()
        if (not app.crowded_frame.winfo_ismapped()
                or not app.crowded_seats_section.winfo_ismapped()
                or app.quick_frame.winfo_ismapped()
                or app.opponents_section.winfo_ismapped()):
            raise SystemExit("app smoke: Crowded 7/4P Pangaea panels did not appear cleanly")
        crowded_text = app.crowded_note_label.cget("text")
        for expected in ("7 players", "Tiny (4P) Pangaea", "3 CIVVIS agents",
                         "2 Firaxis Deity AIs", "1 no-cheat Prince AI"):
            if expected not in crowded_text:
                raise SystemExit(f"app smoke: Crowded note missing {expected!r}: {crowded_text!r}")
        drawn.append("crowded-7-4p")
        if shots:
            pictures += shoot(root, shots / f"{len(drawn):02d}-crowded-7-4p.png")
        app.step_crowded_seat(5, 1)
        root.update()
        if not app.crowded_reset_btn.winfo_ismapped():
            raise SystemExit("app smoke: Reset defaults link did not appear after customizing crowded seat")
        app.reset_crowded_seats()
        root.update()
        if app.crowded_reset_btn.winfo_ismapped():
            raise SystemExit("app smoke: Reset defaults link stayed after resetting crowded seats")
        app.vars["setup"].set("mine")
        app.chose()
        root.update()
        if app.quick_frame.winfo_ismapped() or app.crowded_frame.winfo_ismapped():
            raise SystemExit("app smoke: the quick/crowded selectors stayed under 'mine'")
        if not app.mine_note.winfo_ismapped():
            raise SystemExit("app smoke: the custom Hot Seat setup note did not appear under 'mine'")
        if not app.opponents_section.winfo_ismapped() or app.crowded_seats_section.winfo_ismapped():
            raise SystemExit("app smoke: normal opponents section did not return under 'mine'")
        if not app.opponents_note_label.winfo_ismapped() or "JackOfAllTrades" not in app.opponents_note_label.cget("text"):
            raise SystemExit("app smoke: opponent preset description did not appear for default opponents")
        foot_end = app.last_foot_link.winfo_x() + app.last_foot_link.winfo_width()
        if foot_end > app.last_foot_link.master.winfo_width():
            raise SystemExit(f"app smoke: the links along the bottom end at {foot_end}, past the window's edge")
        app.vars["setup"].set(SINGLE_SETUP)
        app.chose()
        root.update()
        if not app.single_note.winfo_ismapped() or app.mine_note.winfo_ismapped() or any(part.winfo_ismapped() for part in (
                app.mods_section, app.opponents_section, app.more_toggle, app.quick_frame)):
            raise SystemExit("app smoke: Single Player shows choices that only Hot Seat games have")
        if app.with_civ_box.winfo_ismapped() != start_with_civ.available():
            raise SystemExit("app smoke: 'Start by itself with Civ VI' belongs to the CIVVIS app for Mac")
        drawn.append("single-player")
        if shots:
            pictures += shoot(root, shots / f"{len(drawn):02d}-single-player.png")
        app.vars["setup"].set("resume")
        app.chose()
        root.update()
        if app.single_note.winfo_ismapped() or not all(part.winfo_ismapped() for part in (
                app.mods_section, app.opponents_section, app.more_toggle)):
            raise SystemExit("app smoke: the Hot Seat choices did not come back after Single Player")
        if not app.resume_frame.winfo_ismapped() or app.quick_frame.winfo_ismapped():
            raise SystemExit("app smoke: the resume panel did not appear under 'resume'")
        app.vars["setup"].set(SETUPS[0][0])
        app.select_quick("leader", QUICK_DEFAULTS["leader"])
        app.select_quick("speed", QUICK_DEFAULTS["speed"])
        app.select_quick("difficulty", QUICK_DEFAULTS["difficulty"])
        root.update()
        if not app.quick_frame.winfo_ismapped() or app.resume_frame.winfo_ismapped():
            raise SystemExit("app smoke: the quick game selectors did not return under 'quick'")
        # The seat picker open, with a row left to Civ VI and one stepped by a click,
        # on a screen that shows the choices (the first sample, "checking", does not).
        name, snapshot, want = next(s for s in sample_screens() if s[0] == PICKER_SCREEN)
        app.options.seats = ["holy", "siege", FIRAXIS, "jack", "tourist"]
        app.vars["opponents"].set(EACH)
        app.chose()
        app.step_seat(4, 1)
        app.session.snapshot = snapshot
        app.draw(derive(snapshot, want))
        root.update()
        if not app.seat_frame.winfo_ismapped() or app.opponents_note_label.winfo_ismapped():
            raise SystemExit("app smoke: the seat picker is not on screen or opponent summary stayed visible")
        drawn.append("seat-picker")
        if shots:
            pictures += shoot(root, shots / f"{len(drawn):02d}-seat-picker.png")
        app.vars["opponents"].set(OPPONENTS[0][0])
        app.chose()
        root.update()
        if app.seat_frame.winfo_ismapped():
            raise SystemExit("app smoke: the seat picker stayed after another choice")
        # The game behind other windows: said above a screen of a running game.
        name, snapshot, want = next(s for s in sample_screens() if s[0] == "quick")
        want.game_behind = True
        app.session.snapshot = snapshot
        view = derive(snapshot, want)
        app.draw(view)
        root.update()
        if view.notice != BEHIND_NOTICE or not app.notice.winfo_ismapped():
            raise SystemExit("app smoke: a game behind other windows is not said")
        drawn.append("behind")
        if shots:
            pictures += shoot(root, shots / f"{len(drawn):02d}-behind.png")
        name, snapshot, want = next(s for s in sample_screens() if s[0] == PICKER_SCREEN)
        app.session.snapshot = snapshot
        app.draw(derive(snapshot, want))
        root.update()
        if app.notice.winfo_ismapped():
            raise SystemExit("app smoke: the notice stayed on a screen with no game")
        # The lesser options, opened and shut again.
        if app.more.winfo_ismapped():
            raise SystemExit("app smoke: the lesser options are open before anyone opened them")
        app.toggle_more()
        root.update()
        root.update()
        top, bottom = app.choices_view.yview()
        if not app.more.winfo_ismapped() or bottom < 0.999:
            raise SystemExit(f"app smoke: More options opened nothing in sight "
                             f"(mapped {app.more.winfo_ismapped()}, showing {top:.2f}-{bottom:.2f})")
        drawn.append("more-options")
        if shots:
            pictures += shoot(root, shots / f"{len(drawn):02d}-more-options.png")
        app.toggle_more()
        root.update()
        if app.more.winfo_ismapped():
            raise SystemExit("app smoke: the lesser options stayed open")
        # Verify Details stays visible even on compact 768p-class windows (height 640).
        root.geometry(f"{WIDTH}x640")
        app.act("details")
        root.update()
        if not app.details_frame.winfo_ismapped() or app.details_frame.winfo_height() < 20:
            raise SystemExit(
                f"app smoke: Details panel did not open "
                f"(mapped={app.details_frame.winfo_ismapped()}, h={app.details_frame.winfo_height()})"
            )
        app.act("details")
        root.update()
        patch = root.tk.call("info", "patchlevel")
        root.destroy()
    line = f"app smoke: {len(drawn)} screens drawn with Tk {patch}: {', '.join(drawn)}"
    if shots:
        line += f"; {pictures} pictures in {shots}"
    print(line, flush=True)
    if report:
        report.write_text(line + "\n", encoding="utf-8")
    return 0


def _enable_windows_dpi_awareness() -> None:
    """Ask Windows for sharp HiDPI scaling before Tk creates its root window."""
    if sys.platform != "win32":
        return
    try:
        import ctypes  # noqa: PLC0415

        try:
            ctypes.windll.shcore.SetProcessDpiAwareness(1)
        except (OSError, AttributeError):
            ctypes.windll.user32.SetProcessDPIAware()
    except Exception:  # noqa: BLE001 - best-effort visual polish
        pass


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(prog="civvis-hotseat app",
                                 description="The CIVVIS window: play Civilization VI against "
                                             "CIVVIS with one button.")
    ap.add_argument("--play", action="store_true",
                    help="press Play as the window opens")
    ap.add_argument("--smoke", action="store_true",
                    help="draw every screen once in a real window and exit")
    ap.add_argument("--smoke-report", type=Path, default=None, metavar="FILE",
                    help="with --smoke: also write the result line here (a windowed "
                         "program has no terminal to print to)")
    ap.add_argument("--smoke-shots", type=Path, default=None, metavar="DIR",
                    help="with --smoke: keep a picture of each screen there (macOS)")
    args = ap.parse_args(argv)
    _enable_windows_dpi_awareness()
    try:
        import tkinter as tk  # noqa: PLC0415
    except ImportError as missing:
        print(f"this Python has no Tk ({missing}), so the window cannot open; "
              f"play from the terminal instead: civvis-hotseat {MANUAL_LOBBY}", file=sys.stderr)
        return 3
    if args.smoke:
        return smoke(args.smoke_report, args.smoke_shots)
    root = tk.Tk()
    app = App(root, runs_folder())
    if args.play:
        app.act("play")
    root.mainloop()
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
