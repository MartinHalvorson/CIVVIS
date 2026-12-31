"""The hot seat harness's command line (`civ6_hotseat.py`).

`build_parser` is every option, in the order `--help` lists them; the values an
option offers stand above it. What a command may not ask for together is
`civ6_hotseat.main`'s, beside the code that acts on it.

Import this after `civ6_hotseat`'s own screen-free switch: `civ6_play` loads
the screen modules unless `CIVVIS_SCREEN_FREE` is set by then.
"""

from __future__ import annotations

import argparse

import civ6_play as play
from civ6_control import install as modinstall
from civ6_control import player_mods, rival_mods

#: `--speed`, and the turn limit each speed plays to.
SPEED_TURNS = {"GAMESPEED_ONLINE": 250, "GAMESPEED_QUICK": 330,
               "GAMESPEED_STANDARD": 500, "GAMESPEED_EPIC": 750,
               "GAMESPEED_MARATHON": 1500}

#: The scale of cheating: `--agent-cheat-level` N is the bonuses Civ VI hands
#: its own AI N steps above Prince. 1 to 4 copy King to Deity. 5 and 6 are
#: Lv 9 and Lv 10, the two steps past Deity the game has no difficulty for
#: (operator 2026-12-08: "add a lv 5 and lv 6 on the cheat scale (so what a lv
#: 9 ai and a lv 10 ai would cheat at)"): each shipped per-step amount carried
#: on.
CHEAT_PRESETS = ("Prince", "King", "Emperor", "Immortal", "Deity", "Lv 9", "Lv 10")
#: Each level's key in the ladder data: 0 to 4 in data/difficulties.json (the
#: game's own rungs), 5 and 6 in data/cheat_scale.json.
CHEAT_RUNGS = ("prince", "king", "emperor", "immortal", "deity", "lv9", "lv10")
TOP_CHEAT_LEVEL = len(CHEAT_PRESETS) - 1

#: Roster agents a live seat can play: each is the deployment chassis with no
#: genes, so the live decider IS that agent when given the agent's victory lane
#: (`src/strategies.rs` ROSTER: jack = no target, holy = Religion, ...).
AGENT_LANES = {"jack": "civvis", "holy": "religious", "tourist": "culture",
               "moonshot": "science", "siege": "domination", "swing": "diplomatic",
               "tally": "score"}
AGENT_HANDLES = {"jack": "JackOfAllTrades", "holy": "LeapOfFaith", "tourist": "CultureShock",
                 "moonshot": "MoonshotFactory", "siege": "SiegeTheDay", "swing": "SwingVote",
                 "tally": "RunUpTheScore"}

#: `--cover-sound`: what is heard while the cover is up (CivvisHotseatCover.lua,
#: `BUSES`); the first is the default.
COVER_SOUNDS = ("music", "silent", "all")
COVER_SOUND = COVER_SOUNDS[0]
#: `--fast-animations [N]`: the engine's debug timescale for the CIVVIS seats'
#: covered turns. The default is the ladder's (`deploy/live-mod-arms.txt`
#: `debug-timescale-3`); the mod takes 1 < N <= 4 (`CivvisClock.fastWant`), the
#: scales the ladder has played (`civ6_play.TREE_MOD_ARMS`).
FAST_ANIMATIONS = 3.0
FAST_ANIMATIONS_MAX = 4.0
#: `--watch [SECONDS]`: the CIVVIS seats' turns played one action at a time,
#: the camera on each and every action named (CivvisWatch.lua, `CivvisPace` in
#: CivvisControlAgent.lua). SECONDS is one action's pace; a seat with many
#: units is sped up so its turn stays near `WATCH_BUDGET` seconds, never under
#: `WATCH_MIN_PACE` an action.
WATCH_PACE = 1.5
WATCH_PACE_RANGE = (0.5, 6.0)
WATCH_BUDGET = 75.0
WATCH_MIN_PACE = 0.35
#: The seat watch ends a CIVVIS turn that stands this long (`SeatLongTurnSeconds`,
#: 180 everywhere else); a watched turn is long on purpose, up to the budget
#: plus what the frame shows first.
WATCH_LONG_TURN = 600

#: `--agents strongest`: the highest-rated playable roster agent.
STRONGEST = "strongest"
#: `--genome`: the live ladder's arms (the default), or none.
GENOMES = ("live", "stock")

#: Civ VI's standard map sizes (`Base/Assets/Configuration/Data/MapSizes.xml`)
#: and each size's `DefaultPlayers`.
MAP_SIZE_PLAYERS = {
    "MAPSIZE_DUEL": 2,
    "MAPSIZE_TINY": 4,
    "MAPSIZE_SMALL": 6,
    "MAPSIZE_STANDARD": 8,
    "MAPSIZE_LARGE": 10,
    "MAPSIZE_HUGE": 12,
}
#: Maximum total major players in Civ VI multiplayer/Hot Seat staging room
#: (`Base/Assets/UI/FrontEnd/Multiplayer/StagingRoom.lua:127`, `MAX_EVER_PLAYERS`).
MAX_QUICK_PLAYERS = 12
#: The table as the player reads it (the CIVVIS window's `QUICK_NOTE` too).
QUICK_TABLE_WORDS = ("6 players on a Small Continents map at Online speed, Deity "
                     "difficulty, no game modes")


def read_agent_cheat_levels(text: str) -> list[int]:
    """One bonus level for every CIVVIS seat, or one per CIVVIS seat in order
    (`--firaxis-cheat-level` reads its Firaxis rows the same way)."""
    parts = [part.strip() for part in text.split(",")]
    if not all(part in [str(level) for level in range(len(CHEAT_PRESETS))] for part in parts):
        raise argparse.ArgumentTypeError(f"use levels 0–{TOP_CHEAT_LEVEL}, e.g. 4 or 4,0")
    return [int(part) for part in parts]


def watch_pace(text: str) -> float:
    """`--watch SECONDS`: one action's pace, within `WATCH_PACE_RANGE`."""
    value = float(text)
    low, high = WATCH_PACE_RANGE
    if not low <= value <= high:
        raise argparse.ArgumentTypeError(f"--watch takes {low:g}-{high:g} seconds an action")
    return value


def _game_options(ap: argparse.ArgumentParser) -> None:
    """The table: leader, difficulty, speed, map, seats and the run itself."""
    ap.add_argument("--leader", default=play.ROMAN_LEADER,
                    help="YOUR leader (seat 0), e.g. LEADER_SALADIN; 'random' for any "
                         "(default %(default)s). The jack seats get random leaders.")
    ap.add_argument("--difficulty", default="DIFFICULTY_PRINCE", choices=play.LADDER,
                    help="every seat's difficulty (default %(default)s)")
    ap.add_argument("--rival-difficulty", default=None, choices=play.LADDER,
                    help="the Difficulty of the rows Civ VI's own AI plays, when it is not "
                         "--difficulty: Prince CIVVIS seats against Emperor rivals. Each row is "
                         "read back in the staging room and again from the running game. "
                         "New scripted games only.")
    ap.add_argument("--agent-cheat-level", type=read_agent_cheat_levels, metavar="0–6[,0–6…]",
                    help="AI bonuses independent of --difficulty (0 Prince/no bonus, "
                         "1 King, 2 Emperor, 3 Immortal, 4 Deity, 5 Lv 9, 6 Lv 10: the two "
                         "steps past Deity). One for every CIVVIS "
                         "seat or comma-separated in CIVVIS seat order. New scripted games only.")
    ap.add_argument("--firaxis-cheat-level", type=read_agent_cheat_levels, metavar="0–6[,0–6…]",
                    help="raise the rows Civ VI's own AI plays past the bonuses --difficulty "
                         "already gives it: with DIFFICULTY_DEITY (level 4), 5 is a Lv 9 AI "
                         "and 6 a Lv 10 AI. One for every Firaxis row or comma-separated in "
                         "row order; 0 leaves a row as it is. New scripted games only.")
    ap.add_argument("--speed", default="GAMESPEED_ONLINE",
                    choices=sorted(SPEED_TURNS), help="default %(default)s")
    ap.add_argument("--map", default="Pangaea.lua", help="default %(default)s")
    ap.add_argument("--map-size", default="MAPSIZE_TINY",
                    choices=list(MAP_SIZE_PLAYERS),
                    help="default %(default)s")
    ap.add_argument("--players", type=int, default=4, choices=range(2, MAX_QUICK_PLAYERS + 1),
                    metavar=f"2-{MAX_QUICK_PLAYERS}", help="seats including yours (default %(default)s)")
    ap.add_argument("--max-turns", type=int, default=None,
                    help="turn limit (default: the speed's own, 250 at Online)")
    ap.add_argument("--victory", default="civvis", choices=play.VICTORY_LANES,
                    help="what jack plays for; `civvis` lets it take whichever victory "
                         "is open (default)")
    ap.add_argument("--save-every", type=int, default=10,
                    help="save the game every N turns (0: Civ VI's autosaves only)")
    ap.add_argument("--orders-bin", default=None,
                    help="civvis_orders to play with (default: the verification lane's "
                         "current build of main)")
    ap.add_argument("--tag", default=None, help="run name (default hotseat-<utc>)")
    ap.add_argument("--series", type=int, default=None, metavar="N",
                    help="this table is a game of series N (docs/SERIES.md): with --game M, the "
                         "top bar of Civ VI reads SN GM where RHAI writes its own name. Kept by "
                         "--resume")
    ap.add_argument("--game", type=int, default=None, metavar="M",
                    help="the game's number in its --series")
    ap.add_argument("--stall-seconds", type=float, default=180.0,
                    help="a jack seat silent this long gets the popup rescue")
    ap.add_argument("--no-notify", action="store_true", help="no macOS notifications")


def _cover_options(ap: argparse.ArgumentParser) -> None:
    """What covers the CIVVIS seats' turns, and how fast they pass."""
    ap.add_argument("--no-cover", action="store_true",
                    help="show the jack seats' turns as they play (default: a cover hides "
                         "the screen from the end of your turn to the start of your next)")
    ap.add_argument("--keep-handover", action="store_true",
                    help="leave Civ VI's hand-over screen for you to press Start Turn on "
                         "(default: it is pressed for you and your turn simply begins)")
    ap.add_argument("--cover-sound", choices=COVER_SOUNDS, default=COVER_SOUND,
                    help="what you hear while the cover is up: `music` (default) only the "
                         "soundtrack, the jack seats' units, fights, chimes and voices "
                         "silenced; `silent` nothing at all; `all` everything, as before. "
                         "Your own volumes are back the moment your turn begins")
    ap.add_argument("--no-cover-timer", action="store_true",
                    help="no wait bar on the cover (default: a bar and about how long is "
                         "left, from how long your recent waits took)")
    ap.add_argument("--fast-turns", action="store_true",
                    help="off by default: under the cover every hand-over (the CIVVIS seats' "
                         "and yours) is pressed on its first frame instead of 0.3 s in. It "
                         "also has the CIVVIS seats look for their orders every 20 ms, which "
                         "the default `--genome live` already does (its mod arms' poll-20ms), "
                         "so that part adds something only with `--genome stock`. And each "
                         "board reaches its seat's worker sooner: the game's log is relayed, "
                         "and read by every worker, every 10 ms instead of 20 and 25, and "
                         "the HUD offers the orders peek every 20 ms on average rather than "
                         "every other frame. Played in live games since 2026-11-28")
    ap.add_argument("--fast-animations", nargs="?", type=float, const=FAST_ANIMATIONS,
                    default=None, metavar="N",
                    help="off by default: while the cover is up over the CIVVIS seats' turns "
                         f"the game runs N times faster (default {FAST_ANIMATIONS:g}, the "
                         "ladder's own debug timescale; above 1, at most "
                         f"{FAST_ANIMATIONS_MAX:g}): their fights, walks and the waits on "
                         "them. Your own turn always runs at normal speed: the scale is put "
                         "back to 1 before it is shown, and if that ever fails the feature "
                         "switches itself off for the rest of the game. Needs the cover; "
                         "give it again with --resume. Tests only so far")
    ap.add_argument("--fast-animations-rollover", action="store_true",
                    help="with --fast-animations: also through the game's own turn "
                         "processing after the last CIVVIS seat (barbarians, city-states, "
                         "the autosave), until your turn begins")


def _manual_lobby_options(ap: argparse.ArgumentParser) -> None:
    """The game a person sets up, or has set up for them (`--manual-lobby`)."""
    ap.add_argument("--front-lobby", action="store_true",
                    help="off by default, with --manual-lobby: Civ VI opens on its Hot Seat "
                         "setup page by itself, and when you confirm the settings the rows the "
                         "game filled with its own AI (up to five) are already Human and named "
                         "CIVVIS. You still choose every setting and press Start Game. It rides "
                         "on a copy of this install's own main menu script and acts only on a "
                         f"launch within {modinstall.FRONT_LOBBY_WINDOW_S // 60} minutes of the "
                         "install")
    ap.add_argument("--quick-game", action="store_true",
                    help="with --front-lobby: Civ VI also sets CIVVIS's single-player game "
                         f"({QUICK_TABLE_WORDS}; CIVVIS rows play fairly with no AI cheats or "
                         "difficulty bonuses), presses Confirm Settings and "
                         "Start Game by itself, so nothing is set up by hand. Each is pressed "
                         "once and only when the button is enabled; what could not be pressed "
                         "is left to you. It rides on copies of this install's own setup page "
                         "and staging room scripts")
    ap.add_argument("--quick-leader", default=None, metavar="LEADER",
                    help="with --quick-game: your leader (row 1), e.g. LEADER_TRAJAN, or 'random'")
    ap.add_argument("--quick-difficulty", default=None, choices=play.LADDER,
                    help="with --quick-game: every row's Difficulty (default DIFFICULTY_DEITY)")
    ap.add_argument("--quick-speed", default=None, choices=sorted(SPEED_TURNS),
                    help="with --quick-game: Game Speed (default GAMESPEED_ONLINE)")
    ap.add_argument("--quick-map", default=None, metavar="SCRIPT",
                    help="with --quick-game: Map script, e.g. Continents.lua or Pangaea.lua")
    ap.add_argument("--quick-map-size", default=None, choices=list(MAP_SIZE_PLAYERS),
                    help="with --quick-game: Map Size (default MAPSIZE_SMALL)")
    ap.add_argument("--quick-players", type=int, default=None, metavar="N",
                    help=f"with --quick-game: total major players (2-{MAX_QUICK_PLAYERS}), "
                         "overriding the map size's default (e.g. 7 on MAPSIZE_TINY for "
                         "Crowded 7/4P Pangaea)")
    ap.add_argument("--quick-seat-difficulties", default=None, metavar="SEAT=DIFF,...",
                    help="with --quick-game: per-seat Difficulty overrides (0-indexed seats), "
                         "e.g. 4=DIFFICULTY_DEITY,5=DIFFICULTY_DEITY,6=DIFFICULTY_PRINCE; "
                         "unlisted seats use --quick-difficulty")
    ap.add_argument("--standard-mods", action="store_true",
                    help="with --manual-lobby: ensure the 7 standard Civ VI UI mods are active "
                         "(Quick Deals, Detailed Map Tacks, Extended Policy Cards, Better Report "
                         "Screen, Better Trade Screen, Better Builder Charges Tracking, "
                         "Sukritact's Simple UI Adjustments)")
    ap.add_argument("--bbs", action="store_true",
                    help="with --manual-lobby: enable Better Balanced Starts (BBS) for fairer "
                         "starting locations and balanced maps")
    ap.add_argument("--player-mods", default=None, metavar="NAME[,NAME...]",
                    help="with --manual-lobby: comma-separated companion mods from "
                         f"player_mods.py ({', '.join(player_mods.REGISTRY)})")
    ap.add_argument("--front-seats", default=None, metavar="ROWS",
                    help="with --front-lobby: the rows CIVVIS takes, as seat numbers 1-5 "
                         "(the second row is 1), comma separated; the rows left out stay Civ "
                         "VI's own AI. `--front-seats 1,2,4 --agents holy,siege,jack,tourist` "
                         "seats LeapOfFaith, SiegeTheDay and CultureShock and leaves row 4 to "
                         "Civ VI (--agents names all five rows in order)")


def _watching_options(ap: argparse.ArgumentParser) -> None:
    """What is seen while the other seats play."""
    ap.add_argument("--see-through", action="store_true", default=None,
                    help="on by default in a person's game: instead of a dark screen you keep "
                         "looking at your own map, with your own fog, while the other seats "
                         "play; the wheel zooms it, a drag or the arrow keys move it, and "
                         "nothing of theirs can be clicked. Their screens, banners and the "
                         "game's panels are hidden until your turn, and a bar along the top "
                         "says whose turn it is. Needs the cover. Its parts were seen in "
                         "gated live games 2026-11-28; a person's hands on it, not yet")
    ap.add_argument("--no-see-through", dest="see_through", action="store_false",
                    help="the cover's dark screen during the other seats' turns instead of "
                         "your own map (the see-through wait is on by default)")
    ap.add_argument("--watch", nargs="?", type=watch_pace, const=WATCH_PACE, default=None,
                    metavar="SECONDS",
                    help="off by default: watch the CIVVIS seats play. Each seat's turn is "
                         "played one action at a time, about SECONDS each (default "
                         f"{WATCH_PACE:g}; a seat with many units is sped up so its turn "
                         f"stays near {WATCH_BUDGET:g} s), from that seat's own view: the "
                         "camera goes to each unit before it acts, and one CIVVIS window "
                         "lists whose turn it is and every action, after the research, civics, "
                         "production and policies chosen. "
                         "No cover: with a person at the table you watch their turns too. "
                         "Works unattended (`--self-play --watch`). Give it again with --resume")
    ap.add_argument("--watch-all-panels", action="store_true",
                    help="with --watch: also a banner for whose turn it is, a caption for each "
                         "action, a card for a policy change and, at the end of each round, every "
                         "seat's turn side by side")
    ap.add_argument("--no-watch-round", action="store_true",
                    help="with --watch: no side-by-side panel at the end of each round")
    ap.add_argument("--person-board", action="store_true",
                    help="off by default: in a game you play, your own seat's board is written "
                         "beside the CIVVIS seats' (the run's `<tag>-own0` folder), so a mirror "
                         "can show the game as your seat sees it: the map you have revealed, "
                         "your cities and units, and of everyone else only what is in your "
                         "sight (`tools/hotseat_mirror.py`). It plays nothing. Kept by --resume")
    ap.add_argument("--no-cover-queue", action="store_true",
                    help="DIAGNOSTIC: under the cover, the jack seats' announcements keep "
                         "their shipped queueing (they wait until the cover stands aside)")


def _running_game_options(ap: argparse.ArgumentParser) -> None:
    """A game that already exists: load it, drive it, stop it."""
    ap.add_argument("--resume", nargs="?", const="latest", default=None, metavar="SAVE",
                    help="start Civ VI and load a hotseat save instead of a new game: "
                         "a .Civ6Save path, or the newest hotseat save/autosave/quicksave; "
                         "the game is played as its first run set it up (name, agents, "
                         "cover...), any of those given again wins")
    ap.add_argument("--attach", action="store_true",
                    help="drive a hotseat game that is already running (a resumed save, "
                         "or after --stop or a closed terminal)")
    ap.add_argument("--stop", action="store_true", help="stop the running harness")
    ap.add_argument("--quit-game", action="store_true",
                    help="with --stop: also close Civ VI if the harness started it")
    ap.add_argument("--resign", action="store_true",
                    help="with --stop: you give the game up. A game under a --name that the "
                         "game itself has not ended goes on the people's record as CIVVIS's")
    ap.add_argument("--status", action="store_true")


def _seat_options(ap: argparse.ArgumentParser) -> None:
    """Who sits where, and what they play with."""
    ap.add_argument("--civvis-seats", type=int, default=None, metavar="N",
                    help="unattended: CIVVIS plays seats 0..N-1 (or --civvis-slots) and the "
                         "other seats up to --players are Firaxis AI (no person at the Mac); "
                         "the run stops at the game's ending with the result in summary.json "
                         "and closes Civ VI")
    ap.add_argument("--civvis-slots", default=None, metavar="SEAT[,...]",
                    help="unattended: 0-indexed player numbers CIVVIS plays, in --agents order "
                         "(e.g. `4,0,3` for 3 seats among 6 players, including Row 0 = Computer "
                         "when 0 is omitted); count must match --civvis-seats")
    ap.add_argument("--randomize-seats", action="store_true",
                    help="unattended: draw --civvis-seats distinct player numbers from "
                         "0..--players-1 at random before launch (recorded as civvis_slots); "
                         "with --league seat 0, the host, is always one of them")
    ap.add_argument("--firaxis-seats", type=int, default=0, metavar="N",
                    help="a person's table: the last N seats are Civ VI's own AI at "
                         "--difficulty, CIVVIS plays the seats between yours and theirs "
                         "(`--players 4 --firaxis-seats 1 --agents siege,siege`: you, two "
                         "CIVVIS seats, one Firaxis AI)")
    ap.add_argument("--self-play", action="store_true",
                    help="unattended, CIVVIS on every seat (`--civvis-seats` = --players): "
                         "`--duel --self-play --agents jack,holy` is the duel with nobody "
                         "at the Mac, seat 0 first in --agents")
    ap.add_argument("--victories-off", default="", metavar="VICTORY_TYPE[,...]",
                    help="victory types switched off at setup, e.g. VICTORY_DIPLOMATIC "
                         "(the host policy's CIVVIS_VICTORIES_OFF is not read here); each "
                         "is read back from the started game, and an unattended table "
                         "whose game still has one on stops without a result")
    ap.add_argument("--free-for-all", action="store_true",
                    help="let CIVVIS seats compete as independent rivals, including wars, "
                         "espionage, religious pressure and peace decisions. A save keeps its format.")
    ap.add_argument("--rival-mods", default="", metavar="NAME[,...]",
                    help="unattended tables only: the AI mods the Firaxis AI seats play with "
                         f"({', '.join(sorted(rival_mods.REGISTRY))}; tools/civ6_control/"
                         "rival_mods.py fetches them). A mod is on for the whole game, so "
                         "every Firaxis AI seat plays it; the game's own answer is read back "
                         "and a table playing another opponent stops without a result. "
                         "Default: Firaxis' own AI")
    ap.add_argument("--league", choices=["ffa"], default=None,
                    help="unattended tables only: play by the CPL free-for-all's rules. Better "
                         "Balanced Game and Multiplayer Helper are on "
                         "(`python3 -m tools.civ6_control.cpl fetch`), and the lobby is Multiplayer "
                         "Helper's own preset: no Barbarians, abundant resources, no trade in Gold, "
                         "strategics, Favor or cities, no Military Alliance")
    ap.add_argument("--play-flags", default="", metavar="FLAGS",
                    help="civ6_play switches every jack seat plays with, as one string "
                         "(--play-flags='--dv-join-winner --luxury-quote-proposals')")
    ap.add_argument("--genome", choices=GENOMES, default="live",
                    help="what the CIVVIS seats play: `live` (default) the live ladder's "
                         "genes (deploy/live-force-on.txt, or this host's override), the "
                         "hotseat-only genes on top (deploy/hotseat-force-on.txt) and the "
                         "ladder's mod arms (deploy/live-mod-arms.txt), as far as the decider "
                         "takes them; `stock` the bare deployment genome, for comparison")
    ap.add_argument("--agents", default=None, metavar="AGENT[,...]",
                    help="roster agents for the CIVVIS seats in seat order (seat 1 first), "
                         f"from {', '.join(AGENT_LANES)}, or `{STRONGEST}` for the one the "
                         "ELO Rankings rate highest for a measured setup (general Elo otherwise); "
                         "default jack on every seat")
    ap.add_argument("--name", default=None, metavar="NAME",
                    help="YOUR name: seat 0 carries it in the game, and a finished game "
                         "is recorded under it for the people's Elo (tools/people_elo.py)")
    ap.add_argument("--duel", action="store_true",
                    help="one against one: 2 players on a Duel map against the strongest "
                         "agent (`--agents` names another)")
    ap.add_argument("--hold-start", action="store_true",
                    help="set up the staging room but leave START GAME to the person "
                         "(e.g. to pick Teams, which have no text to read)")


def _test_options(ap: argparse.ArgumentParser) -> None:
    """Test tables: a stand-in plays the person's seat."""
    ap.add_argument("--auto-human", nargs="?", const="stub", choices=["stub", "gated"],
                    default=None,
                    help="TEST: a stub plays seat 0 instead of you; `gated` keeps seat 0 "
                         "the operator's for the cover and the hand-over (covered on the jack "
                         "seats' turns, its Start Turn pressed only as yours would be), while "
                         "the stub's own announcements are closed and its quiet turns ended")
    ap.add_argument("--turns", type=int, default=None,
                    help="stop after this game turn (with --auto-human: then report)")
    ap.add_argument("--stand-in-deal", default="", metavar="'TURN:SEAT:VERB ...'",
                    help="TEST (with --auto-human): on its first turn from TURN the stand-in "
                         "puts this deal to seat SEAT (`*`: any CIVVIS seat it has met) through the "
                         "game's own deal screen calls, e.g. '8:3:PROPOSE;give=GOLD=40;get=' (the "
                         "`deal` order's verb); several deals separated by spaces, in one argument")
    ap.add_argument("--stand-in-deal-answer", choices=["ACCEPT", "REJECT"], default=None,
                    help="TEST (with --auto-human): a deal another seat puts to the stand-in is "
                         "answered so on its next turn after the one it was first seen on")
    ap.add_argument("--stand-in-deal-activate", action="store_true",
                    help="TEST (with --auto-human): the first deal another seat puts to the "
                         "stand-in is opened as a person opens it, through the turn's diplomacy "
                         "notification (photographed with --stand-in-deal-hold)")
    ap.add_argument("--stand-in-deal-hold", type=float, default=None, metavar="SECONDS",
                    help="TEST (with --auto-human): while another seat's deal waits for the "
                         "stand-in, its end of turn is held this long (to photograph that turn)")


def build_parser(guide: str, screen_free_flag: str) -> argparse.ArgumentParser:
    """Every option of the harness. `guide` is its help text: one line, then the rest."""
    summary, *rest = guide.splitlines()
    ap = argparse.ArgumentParser(description=summary, epilog="\n".join(rest),
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    for add in (_game_options, _cover_options, _manual_lobby_options, _watching_options,
                _running_game_options, _seat_options, _test_options):
        add(ap)
    ap.add_argument(screen_free_flag, dest="manual_lobby", action="store_true",
                    help="you set up and start the Hot Seat game in Civ VI; this only installs "
                         "the mod, reads the log and writes orders: nothing is launched, "
                         "clicked, typed, captured or moved (no Screen Recording or "
                         "Accessibility permission, Pillow, swiftc or cliclick needed). The "
                         "game's settings are yours: --players/--map/--speed/--difficulty/"
                         "--leader are not used")
    return ap


#: An option's value while `typed_options` reads which ones the command gave.
_UNTYPED = object()


def typed_options(parser: argparse.ArgumentParser, argv: list[str] | None) -> set[str]:
    """The options the command line gave, by destination. argparse fills a
    default in only where the namespace has no value yet, so a namespace
    holding a marker for every option keeps the marker wherever none was given."""
    blank = argparse.Namespace(**{action.dest: _UNTYPED for action in parser._actions
                                  if action.dest != argparse.SUPPRESS})
    parsed = parser.parse_args(argv, namespace=blank)
    return {dest for dest, value in vars(parsed).items() if value is not _UNTYPED}
