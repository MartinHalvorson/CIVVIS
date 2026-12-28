#!/usr/bin/env python3
"""Run a short local Hot Seat experiment in a disposable macOS lab home.

    python3 tools/workshop_hotseat.py STAGE/content --compare-native PATH --turns 12

The first slot is a stand-in. Only the second slot receives the embedded
planner. Both are explicitly scripted local slots. Do not use an existing
game, touch a live profile or count this as a Workshop release check.
"""

from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import signal
import sys

import workshop_live_replay as replay
import workshop_trial as trial

lab = trial.lab
PREFIX = "CIVVISLAB hotseat "
CONFIG = dict(RuleSet="RULESET_EXPANSION_2", MapSize="MAPSIZE_DUEL", MapScript="Pangaea.lua",
              GameSpeed="GAMESPEED_ONLINE", StartEra="ERA_ANCIENT", Difficulty="DIFFICULTY_PRINCE",
              MaxTurns=250, GameValues={"CITY_STATE_COUNT": 3})

# Only the lab's fresh local table can reach this path. Follow the
# Hot Seat entry in LobbyTypes.lua, then use the staging room's own
# ready button, including the check that it is enabled.
HOST = r"""
        assert(players == 2 and ServerType.SERVER_TYPE_HOTSEAT ~= nil);
        for id = 0, 1 do
            local c = PlayerConfigurations[id];
            c:SetSlotStatus(SlotStatus.SS_TAKEN);
            c:SetHotseatName("Practice "..tostring(id+1));
            c:SetValue("HANDICAP", "DIFFICULTY_PRINCE");
            assert(c:GetSlotStatus() == SlotStatus.SS_TAKEN);
        end
        assert(GameConfiguration.IsHotseat() == true);
        return Network.HostGame(ServerType.SERVER_TYPE_HOTSEAT);
"""

READY = r"""
do
    local elapsed = 0;
    ContextPtr:SetUpdate(function(delta)
        if ContextPtr:IsHidden() or GameConfiguration.IsHotseat() ~= true then return; end
        elapsed = elapsed + delta;
        if elapsed < 1.5 or Network.IsGameHost() ~= true or Network.GetLocalPlayerID() ~= 0 then return; end
        for id = 0, 1 do
            if PlayerConfigurations[id]:GetSlotStatus() ~= SlotStatus.SS_TAKEN then return; end
        end
        if Controls.ReadyButton:IsDisabled() then return; end
        ContextPtr:ClearUpdate();
        Automation.Log("CIVVISLAB hotseat ready\n");
        OnReadyButton();
    end);
end
"""


def once(body: str, token: str, replacement: str) -> str:
    if body.count(token) != 1:
        raise ValueError(f"expected one Hot Seat trial hook for {token}")
    return body.replace(token, replacement)


def menu() -> str:
    text = once(lab.MENU, "GameConfiguration.SetToDefaults();",
                "assert(GameModeTypes.HOTSEAT ~= nil); GameConfiguration.SetToDefaults(GameModeTypes.HOTSEAT);")
    text = once(text, "return Network.LoadGame(file, ServerType.SERVER_TYPE_NONE);", 'error("fresh games only");')
    return once(text, "return Network.HostGame(ServerType.SERVER_TYPE_NONE);", HOST)


def controller(root: Path, settings: dict) -> dict:
    args = lab.civ6_play.build_parser().parse_args(["--tag", "embedded", "--export-state"])
    config = lab.civ6_play.build_config(args)
    config.pop("AiFixSeats", None)
    if any(config.get(k) for k in ("Hotseat", "SoloSeat", "SoloSeats", "FiraxisSelfPlay", "RivalMods",
                                   "HotseatAgentCheatLevels", "HotseatFiraxisCheatLevels", "HandicapSinglePlayer")):
        raise ValueError("unexpected controller or difficulty grants")
    return dict(config, **settings, Hotseat=True, HotseatSeats=[1], HotseatHumanSeats=[], HotseatStubSeats=[0],
                HotseatNames={"0": "Practice 1", "1": "Practice 2"}, CivvisDecides=True, OrderQueue=True,
                TileExportEvery=4, RequireHarness=False, AutoStart=False, DebugTimeScale=1.0,
                AnnouncementSeconds=0.05, EraAnnouncementSeconds=0.05, OrdersDb=str(root / "orders.sqlite"))


def instrument(body: str, module: str) -> str:
    """Use the normal decoder, observation restrictions and exact dispatcher receipts."""
    source = (lab.install.MOD_SOURCE / "CivvisSoloEmbedded.lua").read_text(encoding="utf-8")
    ignore = source[source.index("local unread = "):source.index("local function late(")]
    decode = source[source.index("local function number("):source.index("local function setup(")]
    port = Path(__file__).with_name("workshop_hotseat_port.lua").read_text(encoding="utf-8")
    port = once(port, "-- Standard planner event list and TSV decoder", ignore + decode)
    port = once(port, "-- Check the seat's actual view", replay.sight.TRACE + replay.cities.TRACE)
    port = once(port, "-- Record the exact request and response", replay.TRACE)
    port = once(port, "MODULE_SHA", module)
    body = replay.cities.instrument(replay.memory.instrument(body))
    if body.count("CivvisSolo.channel.") != 6:
        raise ValueError("unexpected seat adapter")
    body = body.replace("CivvisSolo.channel.", "CivvisPracticePort.")
    start = "local cfg=CivvisControlConfig or{};"
    body = once(body, start, port + "\n" + start)
    return once(body, replay.dispatch.ANCHOR, replay.dispatch.ANCHOR + replay.dispatch.TRACE)


def stage(control: Path, settings: dict, content: Path) -> str:
    """Modify only the freshly created lab files. The planner itself stays byte-identical."""
    home = lab.LAB
    expected = home / "homes/1" / lab.DOCUMENTS / "Mods/CivvisControl"
    if (not home.name.startswith("civvis-trial-") or control != expected
            or not control.resolve().is_relative_to(home.resolve())
            or any(f.is_symlink() or f.stat().st_nlink != 1 for f in control.iterdir())):
        raise ValueError("expected private lab files")
    pages = sorted(content.glob("CivvisPlanner*.lua"))
    if not pages or any(p.is_symlink() or not re.fullmatch(r"CivvisPlanner(?:[0-9]{4})?\.lua", p.name) for p in pages):
        raise ValueError("expected local planner pages")
    module, = trial.workshop_game.IMAGE.findall((content / "CivvisPlanner.lua").read_text(encoding="utf-8"))
    files = "\n".join(f"<File>{p.name}</File>" for p in pages)
    for p in pages:
        with (control / p.name).open("xb") as out:
            out.write(p.read_bytes())
    target = control / "CivvisControlAgentSeat1.lua"
    target.write_text(instrument(target.read_text(encoding="utf-8"), module), encoding="utf-8")
    target = control / "MainMenu.lua"
    old = lab.MENU % lab.install.lua_value(settings)
    if not (text := target.read_text(encoding="utf-8")).endswith(old):
        raise ValueError("unexpected main menu")
    target.write_text(text.removesuffix(old) + menu() % lab.install.lua_value(settings), encoding="utf-8")
    source = lab.assets() / "Base/Assets/UI/FrontEnd/Multiplayer/StagingRoom.lua"
    room = source.read_text(encoding="utf-8-sig")
    if "function OnReadyButton()" not in room or "ContextPtr:SetUpdate(" in room:
        raise ValueError("unsupported staging room")
    with (control / source.name).open("x", encoding="utf-8") as out:
        out.write(room + "\n" + READY)
    target = control / "CivvisControl.modinfo"
    text = target.read_text(encoding="utf-8")
    front = "<File>MainMenu.lua</File><File>My2K.lua</File>"
    room = "<File>StagingRoom.lua</File>"
    text = once(text, front, front + room)
    text = once(text, "</Files>", room + files + "\n</Files>")
    text = once(text, "</InGameActions>", f'<ImportFiles id="CivvisLabImage">{files}</ImportFiles>\n</InGameActions>')
    target.write_text(text, encoding="utf-8")
    return module


def inspect(log: Path, module: str, seed: int, turns: int) -> dict:
    """Check both handoffs, the original slots and every order receipt."""
    starts, boards, deliveries, orders, markers = [], [], [], [], []
    with log.open(encoding="utf-8-sig") as f:
        for line in f:
            if line.startswith("CIVVISJSON "):
                event = json.loads(line.removeprefix("CIVVISJSON "))
                kind = event.get("kind")
                if kind == "seat":
                    boards.append(event)
                if kind == "hotseat_start_turn" and event["pressed"] and not event.get("again"):
                    if len(orders) != len(deliveries):
                        raise ValueError("unconfirmed orders at the Hot Seat handoff")
                    starts.append((event["turn"], event["player"]))
                if kind == "agent_error" or event.get("source") == "civvis":
                    raise ValueError("unexpected action or failure outside the test seat")
            if not line.startswith(PREFIX):
                continue
            tag, _, value = line.removeprefix(PREFIX).strip().partition(" ")
            if tag == "seat":
                boards.append(json.loads(value))
            elif tag == "read":
                turn, frame = map(int, value.split())
                if (not starts or starts[-1] != (turn, 1) or len(orders) != len(deliveries)
                        or not markers or markers[-1] != ("loaded", module)):
                    raise ValueError("decision outside the active Hot Seat turn")
                deliveries.append((turn, frame))
            elif tag == "orders":
                row = json.loads(value)
                if len(deliveries) != len(orders) + 1 or deliveries[-1] != (row["turn"], row.get("frame", 0)):
                    raise ValueError("order receipt without a current decision")
                if any(type(row[k]) is not int or row[k] < 0 for k in ("applied", "refused")):
                    raise ValueError("invalid order counts")
                orders.append(row)
            elif tag in ("ready", "installed", "loaded"):
                markers.append((tag, value))
            else:
                raise ValueError("unexpected trial receipt or planner failure")

    if markers != [("ready", ""), ("installed", ""), ("loaded", module)]:
        raise ValueError("wrong planner image or repeated launch")
    wanted = [(i, p) for i in range(1, turns + 1) for p in (0, 1)]
    if starts not in (wanted, [*wanted, (turns + 1, 0)]):
        raise ValueError("missing or out-of-order Hot Seat handoff")
    if len(boards) != 2:
        raise ValueError("expected two seats")
    for seat, board in enumerate(boards):
        expected = dict(map=CONFIG["MapScript"], size=CONFIG["MapSize"], ruleset=CONFIG["RuleSet"],
                        difficulty=CONFIG["Difficulty"], speed=CONFIG["GameSpeed"], start_era=CONFIG["StartEra"],
                        map_seed=seed, game_seed=seed, players=2, city_states=3, rival_mods=[],
                        local_player=seat, run=f"embedded-p{seat}", max_turns=CONFIG["MaxTurns"])
        if any(board.get(k) != v for k, v in expected.items()) or board["is_human"] is not True:
            raise ValueError(f"wrong game settings for seat {seat}")
    if boards[1].get("order_queue") is not True:
        raise ValueError("missing order queue")
    if (len(orders) != len(deliveries)
            or any(row.get("source") != "civvis" or row.get("run") != "embedded-p1" for row in orders)):
        raise ValueError("missing dispatch or non-planner action")
    rounds = sorted({t for t, _ in deliveries})
    if rounds != list(range(1, turns + 1)):
        raise ValueError("missing player round")
    counts = [0] * turns
    for turn, frame in deliveries:
        if frame != counts[turn - 1]:
            raise ValueError("missing or repeated decision")
        counts[turn - 1] += 1
    applied = sum(row["applied"] for row in orders)
    if not applied:
        raise ValueError("no orders applied")
    return dict(rounds=turns, decisions=len(orders), replans=len(orders) - turns, applied=applied,
                refused=sum(row["refused"] for row in orders), seed=seed, difficulty=CONFIG["Difficulty"])


class Table(lab.Game):
    def __init__(self, content: Path, native: Path, turns: int, seed: int):
        super().__init__(1, lab.LAB / "result", None, turns, start="hotseat",
                         setup=dict(CONFIG, MapSeed=seed, GameSeed=seed))
        self.label = "Hot Seat practice"
        self.content, self.native = content, native
        self.limit_s = 165 + 30 * turns

    def say(self, text: str) -> None:
        print(f"{self.label} {text}", file=sys.stderr, flush=True)

    def prepare(self):
        trial.available()
        if not lab.LAB.name.startswith("civvis-trial-") or self.root.exists() or self.root.is_symlink():
            raise ValueError("expected a new trial home")
        lab.make_home(self.number, save_every_turn=False)
        lab.install_mods(self.root, None, controller(self.root, self.setup), self.setup)
        mods = self.root / lab.DOCUMENTS / "Mods"
        if [p.name for p in mods.iterdir()] != ["CivvisControl"]:
            raise ValueError("expected the local controller alone")
        self.module = stage(mods / "CivvisControl", self.setup, self.content)
        (self.root / lab.OPTIONS / "Mods.sqlite").unlink(missing_ok=True)

    def launch_command(self):
        trial.available()
        item = lab.env.macos_workshop_dir() / trial.rivals.PUBLIC_ITEM
        start = super().launch_command()
        if not item.exists():
            return start
        policy = '(version 1)(allow default)(deny file-read* (subpath (param "ITEM")))'
        return ["/usr/bin/sandbox-exec", "-D", f"ITEM={item.resolve()}", "-p", policy, *start]

    def result(self, turn: int) -> str | None:
        try:
            with (self.logs / "Automation.log").open("rb") as log:
                log.seek(self.read_to)
                more = log.read()
        except FileNotFoundError:
            return None
        self.read_to += more.rfind(b"\n") + 1
        if (PREFIX + "failed").encode() in more:
            return "planner failure"
        return None

    def exercise(self) -> dict:
        tested = trial.tested_files(self.content, self.native)
        try:
            end = self.play()
            if end != f"turn {self.until + 1}":
                raise RuntimeError(f"incomplete Hot Seat run ({end})")
            log = self.out / "Automation.log"
            report = inspect(log, self.module, self.setup["MapSeed"], self.until)
            settings = dict(report, seats=[1], lineup="jack", live_rules=False, no_bonuses=True,
                            tested=dict(tested, last_seen=True, independent_seats=True))
            result = replay.verify(log, self.content, self.native, None, settings)
            if trial.tested_files(self.content, self.native) != tested:
                raise ValueError("planner or worker changed during the game")
            return dict(report, mode="hotseat_lab", tested=settings["tested"], replay=result)
        finally:
            self.stop()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("content", type=Path)
    parser.add_argument("--compare-native", type=Path, required=True)
    parser.add_argument("--turns", type=int, default=5)
    parser.add_argument("--seed", type=int, default=836642258)
    args = parser.parse_args()
    if sys.platform != "darwin" or not 2 <= args.turns <= 40 or not 1 <= args.seed <= 2147483647:
        parser.error("use macOS, 2 to 40 rounds and a positive 31-bit seed")
    if not args.compare_native.is_file():
        parser.error("expected a local decision worker")
    lab.require_notice(Path.home() / lab.OPTIONS)

    def halt(*_):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, halt)
    with trial.profile():
        result = Table(args.content, args.compare_native, args.turns, args.seed).exercise()
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
