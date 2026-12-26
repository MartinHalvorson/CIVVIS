#!/usr/bin/env python3
"""Test a staged AI fix build with the actual macOS game and no companion.

    python3 tools/workshop_trial.py STAGE/content --turns 6 --ruleset RULESET_STANDARD

Only seat zero is simulated by a separate test controller. Computer seats
must run the unmodified staged scripts under their actual mod ID. Steam may
give an older subscription with that ID precedence, even in a scratch home.
Hide that one folder from the child only, leaving the subscription untouched.
The lab supplies its usual game lock, CPU guard, process and home isolation.
"""
from __future__ import annotations

import argparse
import contextlib
import json
from pathlib import Path
import re
import shutil
import signal
import sys
import tempfile

import civ6_lab as lab
import workshop_game
from civ6_control import gamelock, install, operator_presence, rivals
from civ6_control.rivals.verify import _resolved_setup, verify

RULESETS = ("RULESET_EXPANSION_2", "RULESET_EXPANSION_1", "RULESET_STANDARD")
SIZES = {"MAPSIZE_DUEL": 2, "MAPSIZE_TINY": 4, "MAPSIZE_SMALL": 6, "MAPSIZE_STANDARD": 8,
         "MAPSIZE_LARGE": 10, "MAPSIZE_HUGE": 12}


def seats(size: str, lineup: str) -> list[int]:
    return list(range(1, SIZES[size], 2 if lineup == "split" else 1))


def gate_human(control: Path, turns: int) -> None:
    """Dismiss the load screen as usual. Never drive a borrowed rival turn.

    The statistics file advances on the next human turn. Stop there to
    leave a complete game log, not an open seat from the following round.
    """
    guard = 'rivals = type(cfg.SoloSeats) == "table" and #cfg.SoloSeats > 0'
    gate = "if CivvisSeat.seat == nil then return not CivvisSeat.rivals or Game.GetLocalPlayer() == 0; end"
    files = [(f, f.read_text(encoding="utf-8")) for f in control.glob("*.lua")]
    matches = [(f, text) for f, text in files if guard in text]
    if len(matches) != 1 or matches[0][1].count(guard) != 1 or matches[0][1].count(gate) != 1:
        raise RuntimeError("cannot isolate the lab controller to the human seat")
    file, text = matches[0]
    view = ("if CivvisSeat.seat == nil then return Game.GetLocalPlayer()==0 "
            f"and (Game.GetCurrentGameTurn() or 0)<={turns}; end")
    # Only this lab's simulated player can see these private receipts. The
    # report, CI and public mod never include opponents' assigned strategies.
    observe = r"""
Events.LocalPlayerTurnBegin.Add(function()
    if Game.GetLocalPlayer() ~= 0 then return end
    local read = ExposedMembers.CivvisRivalsSite
    if read then
        Automation.Log("CIVVISLAB draw "..tostring(Game.GetCurrentGameTurn()).." "..tostring(read())
            .." "..tostring(Game:GetProperty("CivvisRivalsSite1")).."\n")
    end
end)
"""
    file.write_text(text.replace(guard, "rivals = true").replace(gate, view) + observe, encoding="utf-8")


def draw(log: Path, first: int, last: int, expected: list[int]) -> str:
    """Check the active draw against the game's own save property from turn two."""
    observed, turns = set(), set()
    for line in log.read_text(encoding="utf-8-sig", errors="replace").splitlines():
        match = re.fullmatch(r"CIVVISLAB draw (\d+) (\S+) (\S+)", line)
        if not match or not max(2, first) <= int(match[1]) <= last:
            continue
        picked = match[2]
        if (picked != match[3] or not re.fullmatch(r"\d+=[a-z]+(?:,\d+=[a-z]+)*", picked)
                or [int(x) for x in re.findall(r"(\d+)=", picked)] != expected):
            raise ValueError("active lineup disagrees with the saved seats")
        observed.add(picked)
        turns.add(int(match[1]))
    if len(observed) != 1 or turns != set(range(max(2, first), last + 1)):
        raise ValueError("missing or changed saved lineup")
    return observed.pop()


def available() -> None:
    if reason := gamelock.operator_halt_description() or lab.seat_taken():
        raise RuntimeError(reason)
    if (operator_presence.hid_idle_seconds() or 0) < operator_presence.DEFAULT_THRESHOLD_SECONDS:
        raise RuntimeError("the desktop is in use")


class Trial(lab.Game):
    def __init__(self, content: Path, size: str, lineup: str, ruleset: str, turns: int, *, first: int = 1):
        super().__init__(1 if first == 1 else 2, lab.LAB / f"logs-{first}", None, turns)
        self.first = first
        self.content, self.size, self.lineup, self.ruleset = content, size, lineup, ruleset
        self.label = f"AI fix {lineup} {ruleset}"

    def say(self, text: str) -> None:
        print(f"{self.label} {text}", file=sys.stderr, flush=True)

    def prepare(self) -> None:
        available()
        if self.root.exists():
            raise RuntimeError("expected a fresh lab home")
        lab.make_home(self.number, save_every_turn=True)
        setup = lab.civ6_play.build_parser().parse_args([
            "--tag", lab.SEAT, "--difficulty", "DIFFICULTY_PRINCE", "--map-size", self.size,
        ])
        config = lab.civ6_play.build_config(setup)
        # Even an empty filter would exclude all AI fix players.
        config.pop("AiFixSeats", None)
        if any(config.get(key) for key in ("Hotseat", "SoloSeats", "FiraxisSelfPlay", "CivvisDecides", "RivalMods")):
            raise RuntimeError("another controller selected")
        config.update(RuleSet=self.ruleset, GameValues={"CIVVIS_LINEUP": self.lineup},
                      DebugTimeScale=3, AnnouncementSeconds=0.05, EraAnnouncementSeconds=0.05,
                      MaxTurns=500, OrdersDb=str(self.root / "orders.sqlite"))
        front = {k: config[k] for k in ("RuleSet", "MapScript", "MapSize", "Difficulty", "GameSpeed", "MapSeed",
                                        "GameSeed", "MaxTurns", "GameValues", "Leader", "CivvisDecides")
                 if config.get(k) is not None}
        if self.first > 1:
            saves = Path(lab.DOCUMENTS) / "Saves/Single"
            source = lab.LAB / "homes/1" / saves / "auto" / f"AutoSave_{self.first:04d}.Civ6Save"
            shutil.copy2(source, self.root / saves / f"{lab.SAVE}.Civ6Save")
            front = {"Save": lab.SAVE}
        mods = self.root / lab.DOCUMENTS / "Mods"
        if any(mods.iterdir()):
            raise RuntimeError("expected a clean lab profile")
        lab.install_mods(self.root, None, config, front)
        gate_human(mods / "CivvisControl", self.until)
        staged = shutil.copytree(self.content, mods / "CivvisRivals", symlinks=True)
        verify(staged)

    def launch_command(self) -> list[str]:
        available()
        sub = lab.env.macos_workshop_dir() / rivals.PUBLIC_ITEM
        start = super().launch_command()
        if not sub.exists():
            return start
        profile = '(version 1)(allow default)(deny file-read* (subpath (param "ITEM")))'
        return ["/usr/bin/sandbox-exec", "-D", f"ITEM={sub.resolve()}", "-p", profile, *start]

    def result(self, turn: int) -> str | None:
        return gamelock.operator_halt_description() or super().result(turn)

    def report(self) -> dict:
        log = (self.out / "Modding.log").read_text(encoding="utf-8-sig", errors="replace")
        script = self.root / lab.DOCUMENTS / "Mods/CivvisRivals/CivvisSolo.lua"
        if (f"GameplayScripts - Registering {script.resolve()}" not in log
                or "Applying Component - CivvisPlanner (ImportFiles)" not in log):
            raise ValueError("game did not register this profile's staged planner")
        lineup, _ = _resolved_setup(self.out)
        with (self.out / "events.jsonl").open(encoding="utf-8") as events:
            controllers = [(e.get("local_player"), e.get("ruleset")) for e in map(json.loads, events)
                           if e.get("kind") == "seat"]
        if controllers != [(0, self.ruleset)] or (self.first == 1 and lineup != self.lineup):
            raise ValueError("game did not use the requested controller, ruleset or lineup")
        expected = seats(self.size, self.lineup)
        records = self.out / "Automation.log"
        result = workshop_game.verify(self.content, records, expected, self.until - self.first + 1)
        if result["first"] != self.first or result["last"] != self.until or not result["reported_applied"]:
            raise ValueError("incomplete fresh game or no applied orders")
        if self.lineup == "site" and self.until >= 2:
            self.draw = draw(records, self.first, self.until, expected)
        return {**result, "ruleset": self.ruleset, "size": self.size, "lineup": self.lineup}

    def exercise(self) -> dict:
        try:
            end = self.play()
            if end != f"turn {self.until + 1}":
                raise RuntimeError(f"incomplete trial ({end})")
            return self.report()
        finally:
            self.stop()


@contextlib.contextmanager
def profile():
    old = lab.LAB, lab.SEAT
    with tempfile.TemporaryDirectory(prefix="civvis-trial-") as temp:
        lab.LAB = Path(temp).resolve()
        lab.SEAT = lab.LAB.name
        try:
            yield
        finally:
            lab.leave_seat()
            lab.LAB, lab.SEAT = old


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("content", type=Path)
    p.add_argument("--turns", type=int, default=6, help="complete rounds, including every expected AI seat")
    p.add_argument("--reload", action="store_true", help="also reload the penultimate round in another home")
    p.add_argument("--ruleset", choices=RULESETS, default=RULESETS[0])
    p.add_argument("--map-size", choices=SIZES, default="MAPSIZE_TINY")
    p.add_argument("--lineup", choices=(*install.AI_FIX_LINEUPS, "split"), default=install.AI_FIX_DEFAULT)
    args = p.parse_args()
    if sys.platform != "darwin" or not 1 <= args.turns < 500:
        p.error("requires macOS and a trial of 1 to 499 rounds")
    if args.reload and args.turns < 3:
        p.error("reloading requires at least three rounds")

    def halt(*_):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, halt)
    verify(args.content)
    with profile():
        trial = Trial(args.content, args.map_size, args.lineup, args.ruleset, args.turns)
        report = trial.exercise()
        if args.reload:
            resumed = Trial(args.content, args.map_size, args.lineup, args.ruleset, args.turns, first=args.turns - 1)
            report["resume"] = resumed.exercise()
            if args.lineup == "site" and trial.draw != resumed.draw:
                raise ValueError("the assignment changed across a reload")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
