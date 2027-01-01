#!/usr/bin/env python3
"""The people's record: a person's finished Civilization VI games against the
Civ AI Agents, one line each on the `ledger` branch, which the ELO Rankings
page rates them from.

    people_elo.py record <run_dir>                   # a finished hotseat game
    people_elo.py record <run_dir> --winner person   # one that ended by concession
    people_elo.py record <run_dir> --name dev --handover-turn 54
                                                     # a single player run CIVVIS closed out for dev
    people_elo.py record <run_dir> --name dev --standing
                                                     # a game dev left unfinished, by its standing
    people_elo.py record <run_dir> --name dev        # a hot seat table an agent took dev's game over at
    people_elo.py add --name dev --difficulty deity --kind no-diplo --won
                                                     # a game dev played in Civilization VI itself
    people_elo.py list                               # the record, as the branch holds it
    people_elo.py ratings                            # each person's Elo, as the page fits it

Operator 2026-11-27: "Set me up in a 1v1 duel with the strongest civvis AI.
we should productionize this workflow ... also start posting elo on the
website. use the name dev for me". The game is `tools/civ6_hotseat.py --duel
--name dev`; this is what happens when it ends.

**The record** is `people.jsonl` at the root of the `ledger` branch, beside
the benchmark's `results.jsonl`. It is read and written through GitHub's
contents API (`gh api`), one small file at a time, and not with the plumbing
`civ6_ladder.publish_run` uses: the Mac a person plays on is rarely a seat,
and a clone that has never fetched the ledger branch would download every
run on it (gigabytes; measured on the first try, 2026-11-27) to add one
line. The API makes the commit on the branch's tip itself, so nothing is
fetched and nothing is forced; a write that lost a race (the file changed
since it was read) is read again and redone. A line is one game, under the
run's tag:

    {"tag": ..., "at": when it began, "ended": ..., "person": "dev",
     "leader": "LEADER_GILGAMESH", "agents": ["holy"], "winner": "person" or
     the agent that won, "victory": "VICTORY_RELIGIOUS", "turn": 143,
     "players": 2, "map": ..., "map_size": ..., "speed": ..., "difficulty": ...,
     "diplomatic": true, "revision": the decider's,
     "genome": what the CIVVIS seats were armed with (`genome_line`)}

`genome` is on the lines of games whose run said (`civ6_hotseat.py
--genome`, from 2026-11-28); a line without it reads as it always has.

`record` reads the run's `summary.json` (`civ6_hotseat.py` writes the ending
for a person's table as it does for an unattended one). The harness calls it
when a named person's game ends with a victory or an elimination on record:
a victory is the winner's; every CIVVIS seat eliminated is the person's win;
the person eliminated while CIVVIS seats play on is their loss (`victory`
`elimination`), to the seat that took their last city where the game said
which. The turn limit with the Score victory off ends a game nobody won, and
is not recorded; a game that ended any other way (the person conceded, or closed the game) has
no ending the game itself declared, and is recorded only when someone says who
won: `--winner person` or `--winner civvis` (`civ6_hotseat.py --stop --resign`
does the second for the person who is giving the game up). Recording the same
game twice changes nothing; recording it again with a different answer
corrects the line. A game is one line whatever its runs: a game resumed from
a save (`civ6_hotseat.py --resume`) is played under a new tag but keeps the
time it began (`at`), and a second ending of a game already on record under
another tag (a save from before its ending, played to another) is not added:
the first ending stands.

**The rating** is fitted where the page is built (`beta/elo_page.py`,
`people`): each game is a table of the person and the agents they met, each
agent at its published Elo when the game began, on the model the agents
themselves are fitted on. `ratings` prints that fit from this checkout.

**The official games** (operator 2026-12-08: "only can count official games
played against firaxis ai (single player or hotseat setups). should have dev
elo in the ranking as well. dev is from my play. should have dev+<ai
strategy> as an option too for the overall gameplay of me starting games and
having ai close out the game. something like Dev+HolyRoller"). Home's
scoreboard rates a person from their games against Civilization VI's own AI
alone (`beta/elo_page.py`, `official_games`), so a line of such a game says
what that fit reads beyond the fields above:

    "firaxis": the Firaxis AI seats at the table (1 or more),
    "victories_off": the victory types switched off (its category),
    "agent_cheat_level": the AI bonuses each of `agents` was given, in order,
    "rival_mods": the AI mods the Firaxis seats played, when any,
    "closer": the agent that played the person's game out: a centaur game,
    "taken_over": where the closer took over: `turn`, the game's own turn at
        its own speed (and `tag`, the person's run, where a harness saw it),
    "winner": `person`, an agent at the table, or `firaxis`,
    "firaxis_levels": each Firaxis AI seat's level, where the table said,
    "winner_difficulty": the level of the Firaxis seat that won (or led),
        where they played at more than one,
    "standing": a game left unfinished, its players by score (`seat`, `who`,
        `difficulty` or `cheat`, `score`, the `turn` it was seen)

**Centaur games** (operator 2026-12-09: "we shall use the term centaur to
describe games started by a human and finished out by centaur. we should
also denote the turn the switchover happened, adjusted to online speed. so
dev-54-holyroller could be a game started by dev and played to turn 54 and
handed over then to holyroller"). A line with a `closer` is a centaur game,
and it says the turn the closer took over at (`taken_over` `turn`): the
three ways in that record one (below) take it from the person's run or from
`--handover-turn`, and refuse a centaur game without it. The line keeps the
game's own turn; the page counts it at Online speed for the centaur's name
(`beta/elo_page.py`, `online_turn`, `centaur_name`).

Five ways in:

- a hot seat table with Firaxis AI seats (`civ6_hotseat.py --name dev
  --firaxis-seats N`) is recorded as any hot seat game is, with those fields;
- `record <run_dir> --name dev` on a single player run (`civ6_play.py`, which
  has no person of its own: `--load-save` or `--attach-running` on the game
  the person began) is the game CIVVIS closed out for them, a centaur game:
  the run's lane is the `closer`, its five rivals the Firaxis seats, and
  `--handover-turn` the turn the run took the game over at;
- `record <run_dir> --standing` is a game the person left unfinished
  (operator 2026-12-08: "dev elo should be based on the partial games we
  have that are fully commanded by the human dev"): nobody won it, so it is
  read by its standing, the players in order of their score at the last
  turn the CIVVIS seats saw before the person stopped (`standing`, `victory`
  `standing`, `winner` the one who led). The scores are the seats' own
  record of every player they had met (`state` events, over the run and the
  runs it resumed); a player none had met is left out of the order
  (`unseen`). A standing gives way to the game's ending, and to a standing
  of a later turn, when either is recorded;
- `record <run_dir> --name dev` on an unattended hot seat table resumed from
  the person's game, an agent now in their seat, is that agent closing the
  game out for them (operator: "dev+civvis is that total game effort of the
  dev starting out and having an ai play out the rest of the game for me"):
  a centaur game, the `closer` taking over at the turn the person's run
  ended, the centaur winning when the game is won from the person's seat.
  It is a line of its own beside the person's standing for the part they
  played;
- `add` is a game the person played in Civilization VI by themselves, which
  no harness saw: its level, its kind (one of the four the benchmark plays:
  `all`, `no-diplo`, `no-diplo-religion`, 6P Continents Small Online; `duel`,
  the 2P Pangaea duel for Domination and Score) and who won, with `--closer`
  and `--handover-turn` for a centaur game, one an agent finished. The line
  says it was entered by hand (`source`).

What is not recorded: a `--auto-human` test stub's game, an unattended table
(no person at it: refused here even under a `--name`), and a game whose person
was not named (`--name`).
"""

from __future__ import annotations

import argparse
import base64
import hashlib
import json
import subprocess
import sys
from pathlib import Path

HERE = Path(__file__).resolve().parent
REPO = HERE.parent
#: The branch the record is on (`civ6_ladder.LEDGER_BRANCH`).
LEDGER_BRANCH = "ledger"
#: The people's record on the ledger branch.
PEOPLE_PATH = "people.jsonl"
#: `winner` when the person won; any other value is the agent that did, or
#: `civvis` for a game given up at a table of several agents.
PERSON = "person"
CIVVIS = "civvis"
#: The flagship plays a CIVVIS seat no `--agents` names (`civ6_hotseat.STRATEGY`).
FLAGSHIP = "jack"
#: `winner` when a Firaxis AI seat at the table won.
FIRAXIS = "firaxis"
#: The four kinds of game the benchmark plays (`beta/research_page.py`,
#: `rate_table`), as `add` names them: the table and the victories off.
SIX = {"players": 6, "map": "Continents.lua", "map_size": "MAPSIZE_SMALL", "speed": "GAMESPEED_ONLINE"}
KINDS = {
    "all": {**SIX, "victories_off": []},
    "no-diplo": {**SIX, "victories_off": ["VICTORY_DIPLOMATIC"]},
    "no-diplo-religion": {**SIX, "victories_off": ["VICTORY_DIPLOMATIC", "VICTORY_RELIGIOUS"]},
    "duel": {"players": 2, "map": "Pangaea.lua", "map_size": "MAPSIZE_DUEL", "speed": "GAMESPEED_ONLINE",
             "victories_off": ["VICTORY_TECHNOLOGY", "VICTORY_CULTURE", "VICTORY_RELIGIOUS", "VICTORY_DIPLOMATIC"]},
}
#: A single player run's lane to the roster agent that plays it
#: (`beta/elo_page.py` TWINS, `civ6_hotseat.AGENT_LANES`); any other lane is
#: the flagship's.
LANE_AGENTS = {"science": "moonshot", "culture": "tourist", "religious": "holy", "religion": "holy",
               "diplomatic": "swing", "diplomacy": "swing", "domination": "siege", "score": "tally"}
#: The roster agents a seat in Civilization VI can play (`civ6_hotseat.AGENT_LANES`).
CLOSERS = ("jack", "holy", "tourist", "moonshot", "siege", "swing", "tally")
#: `--difficulty` as `add` takes it, to the game's own name.
DIFFICULTIES = {"prince": "DIFFICULTY_PRINCE", "king": "DIFFICULTY_KING", "emperor": "DIFFICULTY_EMPEROR",
                "immortal": "DIFFICULTY_IMMORTAL", "deity": "DIFFICULTY_DEITY"}
#: `victory` for a game nobody won by the game's own rules.
CONCESSION = "concession"
#: `victory` for the person eliminated while CIVVIS seats played on: no
#: victory of the game's, the person's game over.
ELIMINATION = "elimination"
#: `victory` for a game the person left unfinished, read by its standing
#: (`standing_row`): nobody won it, and the line's `standing` orders the
#: players by their score when the person stopped.
STANDING = "standing"


class NotRecorded(ValueError):
    """The run is not a person's finished game; the message says why."""


def table_agents(summary: dict) -> list[str]:
    """The agents at the table, in seat order: `--agents`' own, the flagship
    on a seat it did not name."""
    seats = [int(seat) for seat in summary.get("civvis_seats") or []]
    named = {int(seat): agent for seat, agent in (summary.get("seat_agents") or {}).items()}
    return [named.get(seat, FLAGSHIP) for seat in seats]


def genome_line(genome) -> dict | None:
    """What the CIVVIS seats were armed with, as a line keeps it: the run
    summary's `genome` (`civ6_hotseat.live_genome`: `live` or `stock`, where
    its list came from, how many genes it listed) with the genes it played
    beyond the decider's deployment genome and those it could not play
    counted, not named (210 names at the 2026-11-28 live list; they stay in
    the run's `genome.json`). `forced_digest` names that set exactly: the
    first 12 hex digits of the SHA-256 of its sorted names, one a line, so
    two games are seen to be against the same genes. None for a run that
    did not say."""
    if not isinstance(genome, dict) or not genome.get("genome"):
        return None
    line = {"genome": genome.get("genome"), "source": genome.get("source"),
            "listed": genome.get("listed")}
    forced = genome.get("forced")
    if isinstance(forced, list):
        line["forced"] = len(forced)
        line["forced_digest"] = hashlib.sha256(
            "\n".join(sorted(str(tag) for tag in forced)).encode()).hexdigest()[:12]
    if isinstance(genome.get("dropped"), list):
        line["dropped"] = len(genome["dropped"])
    if genome.get("note"):
        line["note"] = genome["note"]
    return line


def game_row(summary: dict, *, winner: str | None = None, victory: str | None = None,
             name: str | None = None) -> dict:
    """One game's line from its run summary. `winner` (`person`, `civvis`, or
    an agent at the table) overrides the ending on record, for a game that
    ended by concession."""
    if summary.get("civvis_seats") and summary.get("person_seat") is None:
        # `--name` here names the person at a table; it does not put one there.
        raise NotRecorded("an unattended table: CIVVIS played every seat it lists and nobody "
                          "was at it (civ6_hotseat.py --self-play / --civvis-seats)")
    person = name or summary.get("person")
    if not person:
        raise NotRecorded("no person is named for this game (civ6_hotseat.py --name, or --name here)")
    agents = table_agents(summary)
    seats = [int(seat) for seat in summary.get("civvis_seats") or []]
    # Civ VI's own AI at the person's table (`civ6_hotseat.py
    # --firaxis-seats`): every seat that is neither theirs nor ours.
    firaxis = max(0, int(summary.get("players") or 0) - len(seats) - 1) if seats else 0
    if not agents:
        raise NotRecorded("the summary names no CIVVIS seat: not a person's hotseat table")
    result = summary.get("result") if isinstance(summary.get("result"), dict) else None
    if winner is not None:
        if winner == CIVVIS and len(set(agents)) == 1:
            winner = agents[0]
        # At a table of several agents `civvis` stays as it is: the person
        # lost, to no one agent in particular (a resignation).
        if winner not in (PERSON, CIVVIS) and winner not in agents and not (winner == FIRAXIS and firaxis):
            raise NotRecorded(f"--winner {winner}: not `person`, not `civvis` and not at the "
                              f"table ({', '.join(agents + [FIRAXIS] * bool(firaxis))})")
        victory = victory or CONCESSION
        turn = (result or {}).get("turn") or summary.get("turn")
    elif result is None:
        raise NotRecorded("the game declared no ending (conceded or closed?): say who won "
                          "with --winner person or --winner civvis")
    elif result.get("kind") == "victory":
        # Every other seat at a person's table is ours, so a victory that is
        # not one of our seats' is the person's, unless the table's own record
        # named the winning players and the person is not among them.
        if result.get("ours"):
            won_seat = result.get("winner_seat")
            if won_seat is None or int(won_seat) not in seats:
                raise NotRecorded("the summary does not say which CIVVIS seat won")
            winner = agents[seats.index(int(won_seat))]
        elif result.get("person") is False and firaxis:
            # Named, and neither the person nor one of ours: a Firaxis AI seat.
            winner = FIRAXIS
        elif result.get("person") is False:
            raise NotRecorded(f"team {result.get('team')} won (players {result.get('members')}): neither "
                              "the person nor a CIVVIS seat. Say who won with --winner")
        elif firaxis and result.get("person") is not True:
            raise NotRecorded("the table had Firaxis AI seats and its record does not say whether the person "
                              f"won: say who did with --winner person or --winner {FIRAXIS}")
        else:
            winner = PERSON
        victory = victory or result.get("victory_type") or result.get("victory")
        turn = result.get("turn")
    elif result.get("kind") == "defeat" and firaxis:
        raise NotRecorded("every CIVVIS seat is out and the game goes on between the person and the Firaxis "
                          f"AI: record it when it ends, or say who won with --winner person or --winner {FIRAXIS}")
    elif result.get("kind") == "defeat":
        # Every CIVVIS seat eliminated with the game still on: the person's.
        winner, victory, turn = PERSON, victory or "VICTORY_CONQUEST", result.get("turn")
    elif result.get("kind") == "eliminated" and firaxis and not result.get("ours"):
        raise NotRecorded("the person is out and the game goes on with Firaxis AI seats in it: say who won "
                          f"it with --winner {FIRAXIS} or --winner <agent>")
    elif result.get("kind") == "eliminated":
        # The person eliminated while CIVVIS seats played on: theirs lost, to
        # the seat that took their last city where the game said which, else
        # to the table (its one agent at a duel).
        taker = result.get("winner_seat") if result.get("ours") else None
        if taker is not None and int(taker) in seats:
            winner = agents[seats.index(int(taker))]
        else:
            winner = agents[0] if len(set(agents)) == 1 else CIVVIS
        victory, turn = victory or ELIMINATION, result.get("turn")
    elif result.get("kind") == "time":
        raise NotRecorded("the game reached its turn limit with the Score victory off, so nobody "
                          "won it; the people's record rates games somebody won")
    else:
        raise NotRecorded(f"the summary's ending is not one this reads: {result!r}")
    off = summary.get("victories_off")
    row = {
        "tag": summary.get("tag"),
        "at": summary.get("started") or summary.get("utc"),
        # The game's own word for when, where it gave one: the same line
        # however often, and whenever, the summary is written.
        "ended": (result or {}).get("at") or summary.get("utc"),
        "person": person,
        "leader": summary.get("leader"),
        "agents": agents,
        "winner": winner,
        "victory": victory,
        "turn": turn,
        "players": summary.get("players"),
        "map": summary.get("map"),
        "map_size": summary.get("map_size"),
        "speed": summary.get("speed"),
        "difficulty": summary.get("difficulty"),
        "diplomatic": "VICTORY_DIPLOMATIC" not in off if isinstance(off, list) else None,
        "revision": summary.get("revision"),
    }
    genome = genome_line(summary.get("genome"))
    if genome is not None:
        # Only where the run said: a game recorded before runs did is the same
        # line recorded again.
        row["genome"] = genome
    if firaxis:
        # An official game (the module's own words): what Home's scoreboard
        # reads of it. A table of agents alone is the line it always was.
        given = summary.get("seat_cheat_levels") if isinstance(summary.get("seat_cheat_levels"), dict) else {}
        row.update({"firaxis": firaxis, "victories_off": list(off) if isinstance(off, list) else None,
                    "agent_cheat_level": [int(given.get(str(seat)) or 0) for seat in seats]})
        if summary.get("rival_mods"):
            row["rival_mods"] = list(summary["rival_mods"])
    return row


def lane_agent(target) -> str:
    """The roster agent that plays a single player run's lane."""
    return LANE_AGENTS.get(str(target or "").lower(), FLAGSHIP)


def handover_turn(turn) -> int:
    """A centaur game's handover turn as a line keeps it: a whole turn, the
    game's own, at its own speed."""
    if turn is None:
        raise NotRecorded("a centaur game says the turn the agent took over at: --handover-turn N, the game's "
                          "own turn (the page counts it at Online speed)")
    if isinstance(turn, bool) or not isinstance(turn, int) or turn < 0:
        raise NotRecorded(f"--handover-turn {turn!r}: a turn of the game, 0 or more")
    return turn


def closed_row(summary: dict, *, name: str | None, winner: str | None = None, closer: str | None = None,
               handover: int | None = None) -> dict:
    """The line of a game a person began and CIVVIS closed out for them, a
    centaur game (`dev-54-leapoffaith`), from the single player run that
    played it out (`civ6_play.py`'s summary: `--load-save` or
    `--attach-running` on the person's game). The run has no person of its
    own, so `name` says whose game it was, and `handover` the turn the run
    took it over at (the game's own); `closer` is the run's lane's agent
    unless given. The game is the person's side's when the run won it, and a
    Firaxis AI's when a rival did or our seat was eliminated; `winner`
    (`person` or `firaxis`) says for a run that ended any other way."""
    if not name:
        raise NotRecorded("a single player run names no person: say whose game CIVVIS closed out with --name")
    handover = handover_turn(handover)
    seat = summary.get("seat") if isinstance(summary.get("seat"), dict) else {}
    outcome = summary.get("outcome") if isinstance(summary.get("outcome"), dict) else {}
    players = seat.get("players")
    if not isinstance(players, int) or players < 2:
        raise NotRecorded("the run's summary has no seat record: nothing says what table it played at")
    if winner is None:
        if outcome.get("kind") == "victory":
            winner = PERSON if outcome.get("won") else FIRAXIS
        elif outcome.get("kind") == "defeat":
            winner = FIRAXIS
        else:
            raise NotRecorded("the run declared no ending: say who won with --winner person or "
                              f"--winner {FIRAXIS}")
    elif winner not in (PERSON, FIRAXIS):
        raise NotRecorded(f"--winner {winner}: a single player game is `person`'s or `{FIRAXIS}`'s")
    closer = closer or lane_agent(summary.get("victory_target"))
    if closer not in CLOSERS:
        raise NotRecorded(f"--closer {closer}: not an agent a seat can play ({', '.join(CLOSERS)})")
    off = summary.get("victories_off")
    if not isinstance(off, list):
        said = seat.get("victories") if isinstance(seat.get("victories"), dict) else None
        off = (sorted(f"VICTORY_{switch.upper()}" for switch, on in said.items() if on is False)
               if said is not None else None)
    row = {
        "tag": summary.get("tag"), "at": summary.get("started_utc"), "ended": summary.get("finished_utc"),
        "person": name, "closer": closer, "leader": seat.get("leader"), "agents": [], "winner": winner,
        "victory": outcome.get("victory_type") or (ELIMINATION if outcome.get("kind") == "defeat" else CONCESSION),
        "turn": outcome.get("turn") or summary.get("last_turn"),
        "players": players, "firaxis": players - 1, "map": seat.get("map"), "map_size": seat.get("size"),
        "speed": seat.get("speed") or summary.get("speed"), "difficulty": summary.get("difficulty"),
        "victories_off": off, "diplomatic": "VICTORY_DIPLOMATIC" not in off if isinstance(off, list) else None,
        "agent_cheat_level": [], "taken_over": {"turn": handover},
    }
    if summary.get("rival_mods"):
        row["rival_mods"] = list(summary["rival_mods"])
    return row


def run_chain(run_dir: Path, limit: int = 16) -> list[Path]:
    """The run and the runs it resumed, nearest first: a run resumed from a
    save (`civ6_hotseat.py --resume`) names the run that made the save
    (`table.json` `resumed_from`), beside it in the same runs folder. A game
    crashed and resumed twice is still one game."""
    out: list[Path] = []
    current: Path | None = Path(run_dir)
    while current is not None and len(out) < limit and current not in out:
        out.append(current)
        try:
            table = json.loads((current / "table.json").read_text(encoding="utf-8"))
        except (OSError, ValueError):
            break
        earlier = table.get("resumed_from") if isinstance(table, dict) else None
        current = Path(run_dir).parent / str(earlier) if earlier else None
    return out


def seen_scores(runs: list[Path], last_turn: int) -> dict[int, dict]:
    """Each player's score as the CIVVIS seats last saw it on or before
    `last_turn`: `player -> {"score", "turn"}`, from the seats' `state`
    events (a seat's own score, and its `rivals`' for every player it has
    met), over `runs` (a game and the runs it resumed). A player no seat had
    met by then has none."""
    seen: dict[int, dict] = {}
    for run in runs:
        for folder in sorted(Path(run).glob(f"{Path(run).name}-p*")):
            try:
                seat = int(folder.name.rsplit("-p", 1)[1])
                handle = (folder / "events.jsonl").open(encoding="utf-8", errors="replace")
            except (ValueError, OSError):
                continue
            with handle:
                for line in handle:
                    if '"rivals"' not in line:
                        continue
                    try:
                        event = json.loads(line)
                    except ValueError:
                        continue
                    if not isinstance(event, dict) or event.get("kind") != "state" \
                            or not isinstance(event.get("rivals"), list):
                        continue
                    turn = event.get("turn")
                    if not isinstance(turn, int) or turn > last_turn:
                        continue
                    for player in [{"player": seat, "score": event.get("score")}, *event["rivals"]]:
                        if not isinstance(player, dict):
                            continue
                        pid, score = player.get("player"), player.get("score")
                        if isinstance(pid, int) and isinstance(score, (int, float)) and not isinstance(score, bool) \
                                and (pid not in seen or turn >= seen[pid]["turn"]):
                            seen[pid] = {"score": score, "turn": turn}
    return seen


def firaxis_levels(summary: dict, count: int) -> list[str]:
    """Each Firaxis AI seat's level, in seat order: the table's own word per
    seat where it gives one (`firaxis_difficulty`), else the game's."""
    said = summary.get("firaxis_difficulty")
    if isinstance(said, str):
        said = [level for level in said.split(",") if level]
    levels = [str(level) for level in said] if isinstance(said, list) else []
    return [levels[i] if i < len(levels) and levels[i] else str(summary.get("difficulty")) for i in range(count)]


def placed(who: str, level: str | None, levels: list[str]) -> dict:
    """`winner` and, where Firaxis AI seats played at more than one level,
    which level's seat it was (`winner_difficulty`)."""
    if who == FIRAXIS and len(set(levels)) > 1:
        return {"winner": who, "winner_difficulty": level}
    return {"winner": who}


def standing_row(summary: dict, run_dir: Path, *, name: str | None = None) -> dict:
    """The line of a game the person left unfinished, read by its standing
    (operator 2026-12-08: "dev elo should be based on the partial games we
    have that are fully commanded by the human dev"): the players in order of
    their score at the last turn the CIVVIS seats saw before the person
    stopped (`seen_scores`, over the run and the runs it resumed), each named
    as the scoreboard names a seat: `person`, the agent at it, or `firaxis`
    with its level. Nobody won such a game (`victory` `standing`); `winner`
    is who led it. A player no seat had met is left out of the order
    (`unseen`): the order of the others stands without them. Only an
    official game is read so: Firaxis AI at the table, and one of them in
    the order, so that the standing measures the person against
    Civilization VI's own AI."""
    if summary.get("person_seat") is None:
        raise NotRecorded("nobody sat at this table: a standing is a person's game (civ6_hotseat.py with a person)")
    person = name or summary.get("person")
    if not person:
        raise NotRecorded("no person is named for this game (civ6_hotseat.py --name, or --name here)")
    if summary.get("result") is not None:
        raise NotRecorded("the game declared an ending: record it as a finished game, without --standing")
    you = int(summary["person_seat"])
    seats = [int(seat) for seat in summary.get("civvis_seats") or []]
    agents = table_agents(summary)
    players = int(summary.get("players") or 0)
    theirs = [seat for seat in range(players) if seat != you and seat not in seats]
    if not theirs:
        raise NotRecorded("no Firaxis AI sat at this table: the scoreboard rates a person from official games "
                          "against Civilization VI's own AI")
    levels = firaxis_levels(summary, len(theirs))
    given = summary.get("seat_cheat_levels") if isinstance(summary.get("seat_cheat_levels"), dict) else {}
    who: dict[int, dict] = {you: {"who": PERSON}}
    for i, seat in enumerate(seats):
        who[seat] = {"who": agents[i] if i < len(agents) else FLAGSHIP, "cheat": int(given.get(str(seat)) or 0)}
    for seat, level in zip(theirs, levels):
        who[seat] = {"who": FIRAXIS, "difficulty": level}
    last = summary.get("turn")
    if not isinstance(last, int):
        raise NotRecorded("the summary does not say which turn the game reached")
    scores = seen_scores(run_chain(run_dir), last)
    if you not in scores:
        raise NotRecorded(f"no CIVVIS seat saw the person's score by turn {last}")
    order = sorted((seat for seat in who if seat in scores), key=lambda seat: (-scores[seat]["score"], seat))
    if not any(who[seat]["who"] == FIRAXIS for seat in order):
        raise NotRecorded(f"no CIVVIS seat had met a Firaxis AI by turn {last}: the standing would not measure "
                          "the person against Civilization VI's own AI")
    standing = [{"seat": seat, **who[seat], "score": scores[seat]["score"], "turn": scores[seat]["turn"]}
                for seat in order]
    off = summary.get("victories_off")
    row = {
        "tag": summary.get("tag"),
        "at": summary.get("started") or summary.get("utc"),
        "ended": summary.get("utc"),
        "person": person,
        "leader": summary.get("leader"),
        "agents": agents,
        **placed(standing[0]["who"], standing[0].get("difficulty"), levels),
        "victory": STANDING,
        "turn": last,
        "players": summary.get("players"),
        "map": summary.get("map"),
        "map_size": summary.get("map_size"),
        "speed": summary.get("speed"),
        "difficulty": summary.get("difficulty"),
        "diplomatic": "VICTORY_DIPLOMATIC" not in off if isinstance(off, list) else None,
        "revision": summary.get("revision"),
        "firaxis": len(theirs),
        "firaxis_levels": levels,
        "victories_off": list(off) if isinstance(off, list) else None,
        "agent_cheat_level": [int(given.get(str(seat)) or 0) for seat in seats],
        "standing": standing,
        "unseen": [seat for seat in sorted(who) if seat not in scores],
    }
    if summary.get("rival_mods"):
        row["rival_mods"] = list(summary["rival_mods"])
    return row


def taken_row(summary: dict, earlier: list[dict], *, name: str | None = None, winner: str | None = None,
              victory: str | None = None, handover: int | None = None) -> dict:
    """The line of a game a person began and an agent took over and played
    out at the same table (operator 2026-12-08: "dev+civvis is that total
    game effort of the dev starting out and having an ai play out the rest
    of the game for me"), a centaur game: an unattended hot seat table
    (`--civvis-seats`) resumed from the person's game, whose seat an agent
    now plays: the `closer` (`dev-48-jackofalltrades`). `earlier` is the
    summaries of the runs it resumed, nearest first; the nearest with a
    person at it is the game the person began, and the turn it ended at is
    the handover (`handover` where given). The centaur won when the game was
    won from the person's seat; another seat of ours, or a Firaxis AI,
    otherwise. The Firaxis AI's levels are the person's table's, which a
    resumed save keeps."""
    began = next((s for s in earlier if s.get("person_seat") is not None), None)
    if began is None:
        raise NotRecorded("nobody sat at this table and it resumed no person's game: an unattended table "
                          "(civ6_hotseat.py --self-play / --civvis-seats)")
    person = name or began.get("person") or summary.get("person")
    if not person:
        raise NotRecorded("no person is named for this game: say whose it was with --name")
    you = int(began["person_seat"])
    seats = [int(seat) for seat in summary.get("civvis_seats") or []]
    agents = table_agents(summary)
    if you not in seats:
        raise NotRecorded(f"seat {you}, the person's, is not one CIVVIS played here: nobody took the game over")
    closer = agents[seats.index(you)]
    if closer not in CLOSERS:
        raise NotRecorded(f"the person's seat was played by {closer}: not an agent a seat can play")
    handover = handover_turn(began.get("turn") if handover is None else handover)
    others = [seat for seat in seats if seat != you]
    players = int(summary.get("players") or began.get("players") or 0)
    theirs = [seat for seat in range(players) if seat not in seats]
    if not theirs:
        raise NotRecorded("no Firaxis AI sat at this table: the scoreboard rates official games against "
                          "Civilization VI's own AI")
    levels = firaxis_levels(began if began.get("firaxis_difficulty") else summary, len(theirs))
    result = summary.get("result") if isinstance(summary.get("result"), dict) else None
    level = None
    if winner is not None:
        if winner not in (PERSON, FIRAXIS) and winner not in [agents[seats.index(seat)] for seat in others]:
            raise NotRecorded(f"--winner {winner}: `person` (the centaur), `{FIRAXIS}`, or an agent at the table")
        victory, turn = victory or CONCESSION, (result or {}).get("turn") or summary.get("turn")
        if winner == FIRAXIS and len(set(levels)) > 1:
            raise NotRecorded("Firaxis AI seats played at more than one level here: the game's own ending "
                              "says which won")
        level = levels[0] if winner == FIRAXIS else None
    elif result is None:
        raise NotRecorded("the game declared no ending: say who won with --winner person or --winner firaxis")
    elif result.get("kind") == "victory" and result.get("ours"):
        won = result.get("winner_seat")
        if won is None or int(won) not in seats:
            raise NotRecorded("the summary does not say which CIVVIS seat won")
        winner = PERSON if int(won) == you else agents[seats.index(int(won))]
        victory, turn = victory or result.get("victory_type") or result.get("victory"), result.get("turn")
    elif result.get("kind") in ("victory", "defeat"):
        # A rival's victory, or every seat of ours out: the Firaxis AI's
        # game, the one whose team won where the game said which.
        members = [int(m) for m in result.get("members") or [] if isinstance(m, int) and m in theirs]
        if len(set(levels)) > 1 and not members:
            raise NotRecorded("a Firaxis AI won and the record does not say which: say so with --winner")
        winner, level = FIRAXIS, levels[theirs.index(members[0])] if members else levels[0]
        victory = victory or result.get("victory_type") or (ELIMINATION if result.get("kind") == "defeat" else None)
        turn = result.get("turn")
    else:
        raise NotRecorded(f"the game ended in a way that names no winner: {result!r}")
    off = summary.get("victories_off")
    given = summary.get("seat_cheat_levels") if isinstance(summary.get("seat_cheat_levels"), dict) else {}
    row = {
        "tag": summary.get("tag"),
        "at": summary.get("started") or began.get("started"),
        "ended": (result or {}).get("at") or summary.get("utc"),
        "person": person,
        "closer": closer,
        "leader": began.get("leader"),
        "agents": [agents[seats.index(seat)] for seat in others],
        **placed(winner, level, levels),
        "victory": victory,
        "turn": turn,
        "players": players,
        "map": summary.get("map"),
        "map_size": summary.get("map_size"),
        "speed": summary.get("speed"),
        "difficulty": summary.get("difficulty"),
        "diplomatic": "VICTORY_DIPLOMATIC" not in off if isinstance(off, list) else None,
        "revision": summary.get("revision"),
        "firaxis": len(theirs),
        "firaxis_levels": levels,
        "victories_off": list(off) if isinstance(off, list) else None,
        "agent_cheat_level": [int(given.get(str(seat)) or 0) for seat in others],
        "taken_over": {"tag": began.get("tag"), "turn": handover},
    }
    if summary.get("rival_mods"):
        row["rival_mods"] = list(summary["rival_mods"])
    return row


def added_row(*, name: str, difficulty: str, kind: str, won: bool, closer: str | None = None,
              mods: list[str] | None = None, at: str | None = None, turn: int | None = None,
              victory: str | None = None, leader: str | None = None, tag: str | None = None,
              handover: int | None = None) -> dict:
    """The line of a game a person played in Civilization VI by themselves
    (`add`): single player against the Firaxis AI at one of the four tables
    the benchmark plays, with nothing of ours watching. `closer` is the agent
    that played it out for them, where one did (a centaur game), from turn
    `handover`."""
    if kind not in KINDS:
        raise NotRecorded(f"--kind {kind}: one of {', '.join(KINDS)}")
    if difficulty not in DIFFICULTIES:
        raise NotRecorded(f"--difficulty {difficulty}: one of {', '.join(DIFFICULTIES)} (below Prince the game "
                          "hands the person bonuses, and no scale here rates that)")
    if closer is not None and closer not in CLOSERS:
        raise NotRecorded(f"--closer {closer}: not an agent a seat can play ({', '.join(CLOSERS)})")
    if closer is None and handover is not None:
        raise NotRecorded("--handover-turn is a centaur game's: name the agent that took over with --closer")
    if closer is not None:
        handover = handover_turn(handover)
    if not at:
        raise NotRecorded("the game needs the moment it began (--at 2026-12-08T01:00:00Z)")
    table = KINDS[kind]
    off = list(table["victories_off"])
    row = {
        "tag": tag or f"person-{name}-{''.join(ch for ch in at if ch.isalnum())}", "at": at, "ended": None,
        "person": name, "leader": leader, "agents": [], "winner": PERSON if won else FIRAXIS,
        "victory": victory, "turn": turn, "players": table["players"], "firaxis": table["players"] - 1,
        "map": table["map"], "map_size": table["map_size"], "speed": table["speed"],
        "difficulty": DIFFICULTIES[difficulty], "victories_off": off,
        "diplomatic": "VICTORY_DIPLOMATIC" not in off, "agent_cheat_level": [], "source": "by hand",
    }
    if closer:
        row["closer"] = closer
        row["taken_over"] = {"turn": handover}
    if mods:
        row["rival_mods"] = list(mods)
    return row


def parse_rows(text: str) -> dict[str, dict]:
    rows: dict[str, dict] = {}
    for line in text.splitlines():
        try:
            row = json.loads(line)
        except ValueError:
            continue
        if isinstance(row, dict) and row.get("tag"):
            rows[row["tag"]] = row
    return rows


def rows_text(rows: dict[str, dict]) -> str:
    """The record for these rows: oldest first, one compact line each, so the
    same rows are always the same bytes."""
    ordered = sorted(rows.values(), key=lambda row: (row.get("at") or "", row.get("tag") or ""))
    return "".join(json.dumps(row, sort_keys=True, separators=(",", ":")) + "\n" for row in ordered)


def gh_api(repo: Path, *args: str, body: bytes | None = None) -> tuple[int, bytes, str]:
    """One `gh api` call from the repository (it fills `{owner}/{repo}` in):
    its exit code, what it printed, and what it complained of."""
    try:
        done = subprocess.run(["gh", "api", *args], cwd=str(repo), input=body,
                              capture_output=True, check=False, timeout=120)
    except (OSError, subprocess.SubprocessError) as error:
        return 1, b"", str(error)
    return done.returncode, done.stdout, done.stderr.decode("utf-8", "replace")


def branch_record(repo: Path, branch: str = LEDGER_BRANCH, api=gh_api) -> tuple[str, str | None]:
    """The record as the branch holds it, and the file's id there (what a
    write must name to replace it): `("", None)` before its first line."""
    where = f"repos/{{owner}}/{{repo}}/contents/{PEOPLE_PATH}?ref={branch}"
    code, out, err = api(repo, where)
    if code != 0:
        if "HTTP 404" in err:
            return "", None
        raise RuntimeError(f"the people's record could not be read: {err.strip()}")
    listed = json.loads(out)
    text = base64.b64decode(listed.get("content") or "").decode("utf-8", "replace")
    if not text and listed.get("size"):
        # Past 1 MB the listing leaves the content out; the raw reading has it.
        code, out, err = api(repo, "-H", "Accept: application/vnd.github.raw+json", where)
        if code != 0:
            raise RuntimeError(f"the people's record could not be read: {err.strip()}")
        text = out.decode("utf-8", "replace")
    return text, listed.get("sha")


def same_game(rows: dict[str, dict], row: dict) -> str | None:
    """The tag another line of the record holds this game under: the same
    person, the same moment it began, and the same side: the person alone,
    or the person with the same agent closing it out. A resumed game
    (`civ6_hotseat.py --resume`) is a new run with a new tag and keeps its
    first run's start. A game the person began and an agent took over is a
    line of each: the person's own part (`standing`) and the centaur's whole
    game (`dev-48-jackofalltrades`)."""
    if not row.get("at") or not row.get("person"):
        return None
    for tag, held in rows.items():
        if tag != row.get("tag") and held.get("person") == row["person"] and held.get("at") == row["at"] \
                and (held.get("closer") or "") == (row.get("closer") or ""):
            return tag
    return None


def went_further(row: dict, held: dict) -> bool:
    """Whether `row` says more of a game than `held`, its line on record:
    a standing gives way to the game's ending, and to a standing of a later
    turn (the person played on from a save). An ending never gives way."""
    if held.get("victory") != STANDING:
        return False
    return row.get("victory") != STANDING or int(row.get("turn") or 0) > int(held.get("turn") or 0)


def publish(row: dict, *, branch: str = LEDGER_BRANCH, repo: Path | None = None,
            api=gh_api, attempts: int = 3) -> str:
    """Put one game's line on the ledger branch. Returns "published",
    "already" when the branch's line for the game says the same, or
    "already, as TAG" when the game is on record under another run's tag
    (the first ending stands; nothing is written).

    The write names the file it read; one that lost a race with another
    writer is refused by GitHub, read again and redone, never forced."""
    if not row.get("tag"):
        raise NotRecorded("the game has no tag to be recorded under")
    repo = Path(repo or REPO)
    last_error = ""
    for _ in range(max(1, attempts)):
        text, sha = branch_record(repo, branch, api)
        rows = parse_rows(text)
        if rows.get(row["tag"]) == row:
            return "already"
        held = same_game(rows, row)
        if held is not None:
            if not went_further(row, rows[held]):
                return f"already, as {held}"
            # The person's standing at an earlier turn: this line says more.
            del rows[held]
        rows[row["tag"]] = row
        body = {"message": f"ledger: people ({row['person']}, {row['tag']})",
                "content": base64.b64encode(rows_text(rows).encode()).decode(),
                "branch": branch, **({"sha": sha} if sha else {})}
        code, _, last_error = api(repo, "-X", "PUT", f"repos/{{owner}}/{{repo}}/contents/{PEOPLE_PATH}",
                                  "--input", "-", body=json.dumps(body).encode())
        if code == 0:
            return "published"
    raise RuntimeError(f"the people's record was not written after {attempts} attempts: "
                       f"{last_error.strip()}")


def centaur(row: dict) -> str:
    """A centaur game's player as the page names it, `dev-48-jack`: the
    person, the handover turn counted at Online speed, the closer."""
    sys.path.insert(0, str(HERE.parent / "beta"))
    import elo_page  # noqa: PLC0415 - the page's own naming, read where it lives

    taken = row.get("taken_over") if isinstance(row.get("taken_over"), dict) else {}
    return elo_page.centaur_name(str(row.get("person")), elo_page.online_turn(taken.get("turn"), row.get("speed")),
                                 str(row.get("closer")))


def said(row: dict) -> str:
    """One game as a sentence."""
    if row.get("firaxis"):
        who = centaur(row) if row.get("closer") else str(row.get("person"))
        shown = lambda level: str(level or "").removeprefix("DIFFICULTY_").title()  # noqa: E731
        levels = row.get("firaxis_levels") if isinstance(row.get("firaxis_levels"), list) else []
        level = ", ".join(shown(each) for each in levels) if len(set(levels)) > 1 else shown(row.get("difficulty"))
        mods = f" on {', '.join(row['rival_mods'])}" if row.get("rival_mods") else ""
        table = [*(row.get("agents") or []), f"{row['firaxis']} Firaxis AI{mods} at {level}"]
        off = ", ".join(str(v).removeprefix("VICTORY_").title() for v in row.get("victories_off") or []) or "none"
        ending = ("won" if row.get("winner") == PERSON else "lost to the Firaxis AI" if row.get("winner") == FIRAXIS
                  else f"lost to {row.get('winner')}")
        if row.get("victory") == STANDING:
            order = row.get("standing") if isinstance(row.get("standing"), list) else []
            place = next((i for i, entry in enumerate(order) if entry.get("who") == PERSON), None)
            ending = (f"stood {place + 1} of {len(order)} on turn {row.get('turn')}" if place is not None
                      else f"left it on turn {row.get('turn')}")
        return (f"{row.get('at') or '?'}  {who} {ending} against {', '.join(table)}  ({row.get('players')} players, "
                f"{str(row.get('map') or '').removesuffix('.lua')}, victories off: {off})  [{row.get('tag')}]")
    against = ", ".join(row.get("agents") or [])
    won = row.get("winner") == PERSON
    if row.get("winner") == CIVVIS:
        row = {**row, "winner": against}
    how = str(row.get("victory") or "").removeprefix("VICTORY_").lower() or "?"
    return (f"{row.get('at') or '?'}  {row.get('person')} {'beat' if won else 'lost to'} "
            f"{against if won or len(row.get('agents') or []) == 1 else row.get('winner')}"
            f"  ({how}, turn {row.get('turn') or '?'}, {row.get('players')} players, "
            f"{str(row.get('map_size') or '').removeprefix('MAPSIZE_').title()} "
            f"{str(row.get('map') or '').removesuffix('.lua')})  [{row.get('tag')}]")


def ratings_text(repo: Path, text: str) -> str:
    """Each person's Elo as the ELO Rankings page fits it: the record's
    `text`, against the published fits in this checkout's `data/`."""
    sys.path.insert(0, str(HERE.parent / "beta"))
    import elo_page  # noqa: PLC0415 - the site's own fit, read where it lives

    lines = []
    met = elo_page.people_games(repo, text) or []
    for side, on, kept, published in (("Diplo on", True, elo_page.HISTORY, elo_page.PUBLISHED),
                                      ("Diplo off", False, elo_page.NO_DIPLO_HISTORY,
                                       elo_page.NO_DIPLO_PUBLISHED)):
        points = elo_page.history(repo, published, kept)
        for person in elo_page.people([g for g in met if g["diplo"] is on], points):
            bound = {"lower": "at least ", "upper": "at most "}.get(person["bound"], "")
            lines.append(f"{person['name']}: Elo {bound}{person['elo']:.0f} \u00b1{person['margin']} "
                         f"({person['wins']} of {person['games']} won, {side})")
    return "\n".join(lines) or ("nobody is rated against the agents alone yet (a game with Firaxis AI at the "
                                 "table is rated on Home's scoreboard, `elo_page.scoreboard`)")


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__.split("\n\n")[0],
                                 formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="command", required=True)
    rec = sub.add_parser("record", help="put a finished game on the people's record")
    rec.add_argument("run_dir", type=Path, help="the hotseat run (holds summary.json)")
    rec.add_argument("--winner", default=None, metavar="WHO",
                     help="`person`, `civvis` or an agent at the table: who won a game the "
                          "game itself did not end (a concession)")
    rec.add_argument("--victory", default=None, help=f"how (default {CONCESSION} with --winner)")
    rec.add_argument("--name", default=None, help="the person, for a game started without --name, and "
                                                  "for a single player run CIVVIS closed out for them")
    rec.add_argument("--closer", default=None, choices=CLOSERS,
                     help="the agent that closed a single player run out (default: its lane's)")
    rec.add_argument("--handover-turn", type=int, default=None, metavar="N",
                     help="the turn the agent took the person's game over at, the game's own (a single player "
                          "run CIVVIS closed out needs it; a hot seat table takes the person's run's last turn)")
    rec.add_argument("--standing", action="store_true",
                     help="a game the person left unfinished: read it by the players' scores when they stopped")
    rec.add_argument("--dry-run", action="store_true", help="print the line; push nothing")
    add = sub.add_parser("add", help="put a game the person played in Civilization VI itself on the record")
    add.add_argument("--name", required=True, help="the person (dev)")
    add.add_argument("--difficulty", required=True, choices=sorted(DIFFICULTIES), help="the Firaxis AI's level")
    add.add_argument("--kind", required=True, choices=sorted(KINDS), help="the table: one the benchmark plays")
    ending = add.add_mutually_exclusive_group(required=True)
    ending.add_argument("--won", action="store_true", help="the person (or the agent closing out for them) won")
    ending.add_argument("--lost", action="store_true", help="a Firaxis AI won, or the person was eliminated")
    add.add_argument("--closer", default=None, choices=CLOSERS,
                     help="the agent that played the game out for the person, a centaur game "
                          "(dev-54-leapoffaith: holy)")
    add.add_argument("--handover-turn", type=int, default=None, metavar="N",
                     help="the turn the --closer took over at (dev-54-leapoffaith: 54)")
    add.add_argument("--mods", default="", metavar="NAME[,...]", help="the AI mods the Firaxis seats played")
    add.add_argument("--at", default=None, metavar="UTC", help="when it began (default now), 2026-12-08T01:00:00Z")
    add.add_argument("--turn", type=int, default=None)
    add.add_argument("--victory", default=None, help="how it was won (VICTORY_TECHNOLOGY, ...)")
    add.add_argument("--leader", default=None)
    add.add_argument("--tag", default=None, help="the line's name (default person-<name>-<when>)")
    add.add_argument("--dry-run", action="store_true", help="print the line; push nothing")
    for name in ("record", "add", "list", "ratings"):
        parser = rec if name == "record" else add if name == "add" else sub.add_parser(
            name, help="the record on the branch" if name == "list" else "each person's Elo")
        parser.add_argument("--branch", default=LEDGER_BRANCH)
        parser.add_argument("--repo", type=Path, default=REPO)
    args = ap.parse_args(argv)
    if args.command in ("record", "add"):
        try:
            if args.command == "add":
                import datetime  # noqa: PLC0415 - only a line entered by hand needs the clock
                now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
                row = added_row(name=args.name, difficulty=args.difficulty, kind=args.kind, won=args.won,
                                closer=args.closer, mods=[m for m in args.mods.split(",") if m.strip()],
                                at=args.at or now, turn=args.turn, victory=args.victory, leader=args.leader,
                                tag=args.tag, handover=args.handover_turn)
            else:
                summary = json.loads((args.run_dir / "summary.json").read_text(encoding="utf-8"))
                if "civvis_seats" not in summary and isinstance(summary.get("seat"), dict):
                    # A single player run: the game CIVVIS closed out for the person.
                    row = closed_row(summary, name=args.name, winner=args.winner, closer=args.closer,
                                     handover=args.handover_turn)
                elif args.standing:
                    row = standing_row(summary, args.run_dir, name=args.name)
                elif summary.get("civvis_seats") and summary.get("person_seat") is None:
                    # Nobody at the table: a person's game an agent took over, where it resumed one.
                    earlier = []
                    for run in run_chain(args.run_dir)[1:]:
                        try:
                            earlier.append(json.loads((run / "summary.json").read_text(encoding="utf-8")))
                        except (OSError, ValueError):
                            continue
                    row = taken_row(summary, earlier, name=args.name, winner=args.winner, victory=args.victory,
                                    handover=args.handover_turn)
                else:
                    row = game_row(summary, winner=args.winner, victory=args.victory, name=args.name)
        except (OSError, ValueError) as error:
            print(f"people_elo: not recorded: {error}", file=sys.stderr)
            return 2
        if args.dry_run:
            print(json.dumps(row, sort_keys=True, indent=2))
            return 0
        state = publish(row, branch=args.branch, repo=args.repo)
        kept = " (the game's first ending stands)" if state.startswith("already, as") else ""
        print(f"people_elo: {state}{kept}: {said(row)}")
    text, _ = branch_record(args.repo, args.branch)
    if args.command == "list":
        print("\n".join(said(row) for row in parse_rows(rows_text(parse_rows(text))).values())
              or "no games on record")
    else:
        print(ratings_text(args.repo, text))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
