#!/usr/bin/env python3
"""T13, Top Non-Cheating AI Mods: the host's conductor for its hot seat tables.

Operator 2026-12-06: "Setup ouer next tournament T13 or close to that to be a
tournament testing the top noncheating mods. 6 player continents games. ...
No strategy should be utlizing cheating. Everyone playing on Prince. play a
mix of games - maybe 1/4 6p continents online, 1/2 no diplo, and 1/4 no diplo
and no religion. lets track the total wins by player", then "6 player games.
2 firaxis prince, 2 civvis, 2 of whatever mod we are testing. rotate each
test", "rotate who is #2", "After T12 finishes", "Open-ended", and, once told
that an AI mod is on for every Firaxis AI in a game, "4 AI seats on the
test's AI".

An AI mod cannot be given to two seats of a game: it rewrites the AI
database every AI player reads (Real Strategy v2.3.1 alone edits the base AI
lists 80 times and changes the war operations, behaviour trees, unit roles,
28 yield weights and 9 global parameters). So each table is:

- seats 0 and 1: CIVVIS, LeapOfFaith and the #2 of the deal (CultureShock,
  SiegeTheDay, JackOfAllTrades, RunUpTheScore in turn), playing as hot seat humans
  (`civ6_hotseat.py --civvis-seats 2`), each by its own decider, with no AI
  bonuses (`--agent-cheat-level` is not given);
- seats 2-5: Civ VI's own AI, all four playing the deal's test: Firaxis'
  own AI (`stock`), or Real Strategy v2.3.1, RHAI v3.2.8, AI+ of 2019-03-15,
  RHAI v5.222 Beta, or either RHAI with its bonuses taken out
  (`--rival-mods`; the versions are the pins in `rival_mods`). The difficulty
  mods, Dootoon's AI 2024 and AI Booster (bonuses by their Workshop pages) are
  left out. Both RHAI releases hand their AI bonuses at Prince too
  (`docs/CHEAT_SCALE.md`, counted 2026-12-24; v3 was thought to give none), so
  the two builds without them joined the same day (operator: "yes non
  cheating RHAI should be on the table"). V5 as published is marked. Operator
  2026-12-10: "please make sure the most recent versions of each mod are the
  ones being tested. rhai i know has one from the last few weeks". Told that
  V5 buys Settlers by script at 65% of the game's gold price (50% for the
  first two), the operator chose to run it beside V3 ("Run both"). Its label
  says "Settler discount" wherever a table names it;
- every seat at Prince, where the game hands nobody anything; 6P Continents,
  Small, Online speed, the speed's 250 turns, random leaders.

The deal goes round a cycle of 112: the test changes every game (Firaxis AI,
Real Strategy, RHAI v3, AI+, RHAI v5, then v3 and v5 without their bonuses),
the victory switches every seven (every victory,
Diplomatic off, Diplomatic and Religious off, Diplomatic off: 1/4, 1/2,
1/4), and the #2 every game. Every (test, switches, #2) is in it once, and
the next deal is the first in the cycle with the fewest finished tables, so
a table that did not finish is dealt again. In every second round of the
cycle the #2 takes seat 0 and LeapOfFaith seat 1, so neither agent always
moves first.

Each table's record goes on the ledger like any run (`civ6_ladder.publish_run`)
under its tag, `civvis-t13-<utc>`, as a summary written from the table's own
(`ledger_summary`): the result line reads the two CIVVIS civs joined by `+`
(the ELO Rankings leave such a table out, `elo_page.benchmark_games`), won
when either CIVVIS seat won, and the summary carries `by_player`, who sat at
the table and who won, which the Tournaments page adds up into its wins by
player (`beta/tournaments_page.py`). When both CIVVIS seats are eliminated the
table stops; the four seats left all play the test's AI, so the game is the
test's.

    python3 tools/civ6_t13.py next            the next table's deal and its command
    python3 tools/civ6_t13.py play [--games N] play tables one after another
    python3 tools/civ6_t13.py publish TAG     put one finished table on the ledger again
    python3 tools/civ6_t13.py status          wins by player, from this host's records

Run it on the live host once T12 is done ("After T12 finishes"), with the
single-player lanes idle: a table needs the game (`gamelock`) and waits for it
(the hot seat harness answers 6 while another run holds Civ VI), and the
mods must be fetched on the host (`tools/civ6_control/rival_mods.py status`
says which are; `fetch NAME` gets one). `play` fetches a deal's missing mod
itself before its table, so a test added here reaches the host without a
hand-run fetch. A file `~/civvis-civ6-runs/t13/STOP`
ends `play` after the table being played.
"""

from __future__ import annotations

import argparse
import json
import os
import subprocess
import sys
import time
from dataclasses import dataclass
from datetime import datetime, timedelta, timezone
from pathlib import Path

HERE = Path(__file__).resolve().parent
if str(HERE) not in sys.path:
    sys.path.insert(0, str(HERE))

from civ6_control import rival_mods  # noqa: E402

#: The tournament's tag prefix (`data/tournaments.json`).
PREFIX = "civvis-t13-"
#: This conductor's records, one directory per table as the ledger keeps runs.
RUNS = Path(os.environ.get("CIVVIS_T13_RUNS", "") or Path.home() / "civvis-civ6-runs" / "t13")
#: Where the hot seat harness keeps its runs (`civ6_hotseat.RUN_ROOT`).
HOTSEAT_RUNS = Path(os.environ.get("CIVVIS_HOTSEAT_RUNS", "")
                    or Path.home() / "civvis-civ6-runs" / "hotseat")
STOP_FILE = "STOP"


@dataclass(frozen=True)
class Test:
    """An opponent: the AI the four Firaxis AI seats play."""
    name: str
    label: str
    mods: tuple[str, ...]


TESTS = (
    Test("stock", "Firaxis AI", ()),
    # Each mod's name carries the version the table plays (`RivalMod.label`),
    # so the wins by player say which RHAI they beat.
    *(Test(name, rival_mods.REGISTRY[name].label, (name,)) for name in ("real-strategy", "rhai", "ai-plus")),
    # RHAI V5 hands its AI a Settler discount (see the docstring), so its name
    # says so.
    Test("rhai-5", rival_mods.REGISTRY["rhai-5"].label + " (Settler discount)", ("rhai-5",)),
    # Both RHAI releases without what they hand only their AI players.
    *(Test(name, rival_mods.REGISTRY[name].label, (name,)) for name in ("rhai-fair", "rhai-5-fair")),
)
#: The test whose name marks its AI's discount. The operator chose it knowing that.
DISCOUNTED = ("rhai-5",)
#: The victories switched off, a quarter each: every victory, Diplomatic off
#: twice, Diplomatic and Religious off.
VICTORY_MIX = ((), ("VICTORY_DIPLOMATIC",), ("VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"),
               ("VICTORY_DIPLOMATIC",))
#: The CIVVIS agents (`civ6_hotseat.AGENT_HANDLES`): LeapOfFaith at every
#: table, the #2 in turn.
FIRST = "holy"
SECONDS = ("tourist", "siege", "jack", "tally")
HANDLES = {"jack": "JackOfAllTrades", "holy": "LeapOfFaith", "tourist": "CultureShock",
           "moonshot": "MoonshotFactory", "siege": "SiegeTheDay", "swing": "SwingVote",
           "tally": "RunUpTheScore"}
FORMER_HANDLES = {"HolyRoller": "holy", "TouristTrap": "tourist", "MoonshotMaven": "moonshot"}
#: The table every game is played at.
PLAYERS = 6
CIVVIS_SEATS = 2
TABLE = ("--players", str(PLAYERS), "--civvis-seats", str(CIVVIS_SEATS),
         "--map", "Continents.lua", "--map-size", "MAPSIZE_SMALL",
         "--speed", "GAMESPEED_ONLINE", "--difficulty", "DIFFICULTY_PRINCE",
         "--leader", "random", "--no-notify")
#: `civ6_hotseat.main`'s answer when another run holds Civ VI or a hot seat
#: harness is already running; a refused command is 2.
BUSY = 6
REFUSED = 2
#: How long to wait for the game before asking again.
RETRY_S = 60.0
#: How many fetches of a deal's missing mod fail in a row before `play` stops.
FETCH_TRIES = 3


@dataclass(frozen=True)
class Deal:
    test: Test
    victories_off: tuple[str, ...]
    second: str
    #: The round of the cycle this deal is played in (its fewest-tables count).
    round: int = 0

    @property
    def key(self) -> tuple:
        return (self.test.name, self.victories_off, self.second)

    @property
    def agents(self) -> tuple[str, str]:
        """Seat 0's agent, then seat 1's: LeapOfFaith first in an even round."""
        return (FIRST, self.second) if self.round % 2 == 0 else (self.second, FIRST)


def cycle() -> list[Deal]:
    """Every (test, switches, #2) once, in the order they are dealt: the test
    every game, the switches every `len(TESTS)` games, the #2 every game, so a
    short run of tables is already a spread of all three."""
    tests, mixes, seconds = len(TESTS), len(VICTORY_MIX), len(SECONDS)
    deals = []
    for i in range(tests * mixes * seconds):
        j, block = i % (tests * mixes), i // (tests * mixes)
        deals.append(Deal(TESTS[j % tests], VICTORY_MIX[(j // tests) % mixes],
                          SECONDS[(j + block) % seconds]))
    return deals


def finished_keys(records: list[dict]) -> dict[tuple, int]:
    """How many finished tables each deal has (`counted` records)."""
    counts: dict[tuple, int] = {}
    for record in records:
        t13 = record.get("t13") if isinstance(record.get("t13"), dict) else {}
        if not t13.get("counted"):
            continue
        key = (t13.get("test"), tuple(t13.get("victories_off") or ()), t13.get("second"))
        counts[key] = counts.get(key, 0) + 1
    return counts


def next_deal(records: list[dict]) -> Deal:
    """The first deal in the cycle with the fewest finished tables."""
    counts = finished_keys(records)
    deals = cycle()
    fewest = min(counts.get(deal.key, 0) for deal in deals)
    first = next(deal for deal in deals if counts.get(deal.key, 0) == fewest)
    return Deal(first.test, first.victories_off, first.second, fewest)


def records(root: Path | None = None) -> list[dict]:
    """This host's table records, oldest first."""
    root = RUNS if root is None else root
    out = []
    for path in sorted(root.glob(f"{PREFIX}*/summary.json")):
        try:
            record = json.loads(path.read_text(encoding="utf-8"))
        except (OSError, ValueError):
            continue
        if isinstance(record, dict):
            out.append(record)
    return out


def new_tag(now: datetime | None = None, taken=lambda tag: False) -> str:
    """`civvis-t13-<utc>`, a second later while the tag is already a run's."""
    when = (now or datetime.now(timezone.utc)).replace(microsecond=0)
    while taken(tag := PREFIX + when.strftime("%Y%m%dT%H%M%SZ")):
        when += timedelta(seconds=1)
    return tag


def command(deal: Deal, tag: str, python: str = sys.executable) -> list[str]:
    """The hot seat harness's command for one table."""
    cmd = [python, str(HERE / "civ6_hotseat.py"), *TABLE, "--agents", ",".join(deal.agents),
           "--tag", tag]
    if deal.victories_off:
        cmd += ["--victories-off", ",".join(deal.victories_off)]
    if deal.test.mods:
        cmd += ["--rival-mods", ",".join(deal.test.mods)]
    return cmd


def seat_agents(table: dict) -> dict[int, str]:
    agents = table.get("seat_agents") if isinstance(table.get("seat_agents"), dict) else {}
    out = {}
    for seat, agent in agents.items():
        try:
            out[int(seat)] = str(agent)
        except (TypeError, ValueError):
            continue
    return out


def joined(seats: dict, key: str, order: list[int]) -> str | None:
    """The CIVVIS seats' civs (or leaders) joined by `+`, in seat order, as the
    ledger has written a table of two CIVVIS agents since Tournament 6."""
    values = [str((seats.get(str(seat)) or {}).get(key) or "") for seat in order]
    return "+".join(values) if all(values) else None


def winner(table: dict, deal: Deal) -> tuple[str | None, str | None, str | None]:
    """Who won the table, as `(name, kind, how)`: the CIVVIS agent of the
    winning seat, the test's AI when a Firaxis AI seat won or both CIVVIS
    seats were eliminated (the four seats left all play it), or nobody."""
    result = table.get("result") if isinstance(table.get("result"), dict) else None
    if not result or table.get("setup_fault"):
        return None, None, None
    kind = result.get("kind")
    if kind == "victory":
        how = result.get("victory_type") or None
        if result.get("ours"):
            agent = seat_agents(table).get(result.get("winner_seat"))
            return (HANDLES.get(agent or "", agent), "civvis", how) if agent else (None, None, how)
        return deal.test.label, "ai", how
    if kind == "defeat":
        return deal.test.label, "ai", "CIVVIS eliminated"
    return None, None, None


def ledger_summary(table: dict, deal: Deal) -> dict:
    """The table's record as the ledger keeps a run (`civ6_ladder.result_entry`
    reads `seat`, `outcome`, `finished_utc`, `last_turn`...), with the table's
    own record under it, the deal (`t13`) and who sat and who won (`by_player`)."""
    seats = table.get("seats") if isinstance(table.get("seats"), dict) else {}
    agents = seat_agents(table)
    order = sorted(agents) or list(range(CIVVIS_SEATS))
    result = table.get("result") if isinstance(table.get("result"), dict) else {}
    fault = table.get("setup_fault")
    name, kind, how = winner(table, deal)
    first = seats.get(str(order[0])) if order else None
    first = first if isinstance(first, dict) else {}
    seat = {
        "civ": joined(seats, "civ", order),
        "leader": joined(seats, "leader", order),
        "players": table.get("players"),
        "map": table.get("map"),
        "size": table.get("map_size"),
        "speed": table.get("speed"),
        "difficulty": table.get("difficulty"),
    }
    if isinstance(table.get("victories"), dict):
        seat["victories"] = table["victories"]
    if isinstance(first.get("victory_types"), list):
        seat["victory_types"] = first["victory_types"]
    elif result.get("victory") is not None and result.get("victory_type"):
        seat["victory_types"] = [{"index": result["victory"], "type": result["victory_type"]}]
    outcome: dict = {}
    if result and not fault:
        if result.get("kind") == "victory":
            outcome = {"kind": "victory", "won": bool(result.get("ours")),
                       "victory": result.get("victory"), "turn": result.get("turn")}
        elif result.get("kind") == "defeat":
            outcome = {"kind": "defeat", "ours": True, "turn": result.get("turn")}
    counted = bool(name) or (bool(outcome) and not fault)
    players = [{"seat": s, "name": HANDLES.get(agents[s], agents[s]), "kind": "civvis", "seats": 1}
               for s in order if s in agents]
    players.append({"seat": None, "name": deal.test.label, "kind": "ai",
                    "seats": int(table.get("players") or PLAYERS) - len(players)})
    return {
        "table": table,
        "tag": table.get("tag"),
        "started_utc": table.get("started"),
        "finished_utc": table.get("utc"),
        "difficulty": table.get("difficulty"),
        "victory_target": "+".join(agents[s] for s in order if s in agents) or None,
        "reason": table.get("reason"),
        "last_turn": result.get("turn") if result.get("turn") is not None else table.get("turn"),
        "outcome": outcome,
        "seat": seat,
        "victories_off": list(table.get("victories_off") or []),
        **({"rival_mods": list(deal.test.mods)} if deal.test.mods else {}),
        "rival_mods_active": table.get("rival_mods_active"),
        "t13": {"test": deal.test.name, "victories_off": list(deal.victories_off),
                "second": deal.second, "round": deal.round, "agents": list(deal.agents),
                "counted": counted},
        "by_player": {"players": players, "winner": name, "winner_kind": kind, "how": how}
                     if counted else None,
    }


def deal_of(record: dict) -> Deal | None:
    """The deal a record was played under, from its `t13` block."""
    t13 = record.get("t13") if isinstance(record.get("t13"), dict) else None
    if not t13:
        return None
    test = next((test for test in TESTS if test.name == t13.get("test")), None)
    if test is None:
        return None
    return Deal(test, tuple(t13.get("victories_off") or ()), str(t13.get("second")),
                int(t13.get("round") or 0))


def write_record(summary: dict, root: Path | None = None) -> Path:
    root = RUNS if root is None else root
    run_dir = root / str(summary["tag"])
    run_dir.mkdir(parents=True, exist_ok=True)
    path = run_dir / "summary.json"
    path.write_text(json.dumps(summary, indent=2, sort_keys=True) + "\n", encoding="utf-8")
    return path


def publish(tag: str, root: Path | None = None) -> str:
    """Put one table's record on the ledger (`civ6_ladder.publish_run`).

    Notes the attempt in `LEDGER_PUBLISH_LOG` beside the record so a failed
    publish (network glitch, fetch lock) is picked up by the fleet's periodic
    `civ6_ladder.py publish-pending` catch-up instead of sitting on disk.
    """
    import civ6_ladder
    runs_dir = RUNS if root is None else root
    run_dir = runs_dir / tag
    civ6_ladder._note_publish(run_dir, "starting t13 ledger publish")
    try:
        outcome = civ6_ladder.publish_run(tag, runs_dir)
    except Exception as exc:
        civ6_ladder._note_publish(run_dir, f"publish failed: {exc!r}")
        raise
    civ6_ladder._note_publish(run_dir, outcome)
    return outcome


def tally(summaries: list[dict]) -> list[dict]:
    """Wins by player over finished tables (`by_player`): the tables each sat
    at, its seats, its wins, most wins first. A CIVVIS agent has one seat at a
    table; a test's AI four, so a player as good as any other wins one seat's
    share, a sixth of its seats."""
    rows: dict[str, dict] = {}
    for summary in summaries:
        block = summary.get("by_player") if isinstance(summary.get("by_player"), dict) else None
        if not block:
            continue
        for player in block.get("players") or []:
            # Historical tables used the original handle in both players and winner.
            name = player["name"]
            if player.get("kind") == "civvis" and name in FORMER_HANDLES:
                name = HANDLES[FORMER_HANDLES[name]]
            row = rows.setdefault(name, {"name": name, "kind": player.get("kind"),
                                         "games": 0, "seats": 0, "wins": 0})
            row["games"] += 1
            row["seats"] += int(player.get("seats") or 1)
            if player["name"] == block.get("winner"):
                row["wins"] += 1
    return sorted(rows.values(), key=lambda row: (-row["wins"], row["name"]))


def say(message: str) -> None:
    print(f"{datetime.now(timezone.utc).strftime('%H:%M:%SZ')} t13: {message}", flush=True)


def play_one(deal: Deal, root: Path, runner=subprocess.call, hotseat_runs: Path | None = None
             ) -> tuple[int, dict | None]:
    """One table: the harness's answer, and its record when it wrote one."""
    hotseat_runs = HOTSEAT_RUNS if hotseat_runs is None else hotseat_runs
    tag = new_tag(taken=lambda tag: (root / tag).exists() or (hotseat_runs / tag).exists())
    cmd = command(deal, tag)
    switches = (", ".join(v.removeprefix("VICTORY_").title() for v in deal.victories_off) + " off"
                if deal.victories_off else "every victory")
    say(f"{tag}: {deal.test.label} against {' and '.join(HANDLES[a] for a in deal.agents)}, {switches}")
    code = runner(cmd)
    if code != 0:
        return code, None
    table_path = hotseat_runs / tag / "summary.json"
    try:
        table = json.loads(table_path.read_text(encoding="utf-8"))
    except (OSError, ValueError) as error:
        say(f"{tag}: no table record ({error}); dealt again")
        return code, None
    summary = ledger_summary(table, deal)
    write_record(summary, root)
    return code, summary


def fetch_missing(deal: Deal, problem=None, fetcher=None) -> str | None:
    """Fetch any of the deal's mods this host does not hold at its pin
    (`rival_mods.problem`, then `rival_mods.fetch`). The hot seat harness
    refuses a table whose mod is not fetched, and a refusal stops `play`, so a
    test added to TESTS would otherwise stop T13 at its first deal. Returns why
    a mod is still missing, or None when the table can start."""
    problem = problem or rival_mods.problem
    fetcher = fetcher or rival_mods.fetch
    for name in deal.test.mods:
        if problem(name) is None:
            continue
        say(f"{rival_mods.REGISTRY[name].label} is not fetched on this host: fetching it")
        try:
            fetcher(name)
        except Exception as error:  # noqa: BLE001 - Steam's answer, said and retried
            return f"{name}: {error}"
        still = problem(name)
        if still:
            return still
    return None


def play(games: int | None, root: Path | None = None, runner=subprocess.call,
         sleep=time.sleep, publisher=publish, hotseat_runs: Path | None = None,
         ready=fetch_missing) -> int:
    root = RUNS if root is None else root
    root.mkdir(parents=True, exist_ok=True)
    played = 0
    failed_fetches = 0
    while games is None or played < games:
        if (root / STOP_FILE).exists():
            say(f"{root / STOP_FILE} is there: stopping")
            return 0
        deal = next_deal(records(root))
        why = ready(deal)
        if why:
            failed_fetches += 1
            if failed_fetches >= FETCH_TRIES:
                say(f"cannot fetch the mod for {deal.test.label} ({why}); stopping. Fetch it with "
                    f"`python3 tools/civ6_control/rival_mods.py fetch NAME`, then play again")
                return REFUSED
            say(f"cannot fetch the mod for {deal.test.label} yet ({why}); "
                f"asking again in {RETRY_S:.0f} s")
            sleep(RETRY_S)
            continue
        failed_fetches = 0
        code, summary = play_one(deal, root, runner, hotseat_runs)
        if code == BUSY:
            say(f"Civ VI is held by another run; asking again in {RETRY_S:.0f} s")
            sleep(RETRY_S)
            continue
        if code == REFUSED:
            say("the hot seat harness refused the table (see its message); stopping")
            return REFUSED
        if summary is None:
            sleep(RETRY_S)
            continue
        block = summary.get("by_player") or {}
        say(f"{summary['tag']}: " + (f"{block.get('winner')} won ({block.get('how')})"
                                     if block.get("winner") else
                                     f"no result ({summary.get('reason')}); dealt again"))
        if summary["seat"].get("civ"):
            try:
                say(f"{summary['tag']}: ledger {publisher(summary['tag'], root)}")
            except Exception as error:  # noqa: BLE001 - `publish TAG` tries again
                say(f"{summary['tag']}: not on the ledger yet ({error!r}); "
                    f"`tools/civ6_t13.py publish {summary['tag']}` tries again")
        if summary["t13"]["counted"]:
            played += 1
    return 0


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    sub = ap.add_subparsers(dest="verb", required=True)
    sub.add_parser("next", help="the next table's deal and its command")
    run = sub.add_parser("play", help="play tables one after another")
    run.add_argument("--games", type=int, default=None, help="stop after this many finished tables")
    again = sub.add_parser("publish", help="put one table's record on the ledger")
    again.add_argument("tag")
    sub.add_parser("status", help="wins by player, from this host's records")
    args = ap.parse_args(argv)
    if args.verb == "next":
        deal = next_deal(records())
        print(json.dumps({"test": deal.test.name, "victories_off": list(deal.victories_off),
                          "agents": list(deal.agents), "round": deal.round,
                          "command": command(deal, new_tag())}, indent=2))
        return 0
    if args.verb == "play":
        return play(args.games)
    if args.verb == "publish":
        print(publish(args.tag))
        return 0
    summaries = records()
    counted = [s for s in summaries if (s.get("t13") or {}).get("counted")]
    print(f"{len(counted)} finished tables of {len(summaries)} played")
    for row in tally(counted):
        share = row["wins"] / row["seats"] if row["seats"] else 0.0
        print(f"  {row['name']:<16} {row['kind']:<7} {row['wins']:>4} wins  "
              f"{row['games']:>4} tables  {row['seats']:>4} seats  {100 * share:5.1f}% a seat")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
