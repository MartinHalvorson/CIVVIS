#!/usr/bin/env python3
"""Run a short local Hot Seat experiment in a disposable macOS lab home.

    python3 tools/workshop_hotseat.py STAGE/content --compare-native PATH --turns 12

The first slot is a stand-in. Only the second slot receives the embedded
planner. Both are explicitly scripted local slots. Do not use an existing
game, touch a live profile or count this as a Workshop release check.
"""

from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import re
import signal
import sys

import workshop_live_replay as replay
import workshop_trial as trial

lab = trial.lab
PREFIX = "CIVVISLAB hotseat "
SLOT = "CivvisHotLab"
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


# In the two-script table the stand-in has no interface. On turn 27 of
# seed 20261228, the game received MAKE_DEAL, CLOSE and PlayerTurnComplete
# but kept the hidden DiplomacyActionView's reference. Its own Close()
# finishes the handoff after the session ends. Never clear another lock.
BETWEEN = r"""
    if pid == 1 and idle.seconds >= 3 and not idle.labChecked and s.locks == 1
            and s.active == false and s.sent == true and s.paused == false and s.game_paused == false
            and s.busy == false and s.processing == false and s.dialog_hidden == true then
        idle.labChecked = true;
        pcall(function() LuaEvents.CivvisTableCheck(pid, s.turn); end);
    end
"""

DEAL = r"""
    if NAME == "DiplomacyActionView" and cfg.Hotseat == true then
        local function check(pid, turn)
            if pid ~= 1 or GameConfiguration.IsHotseat() ~= true or Game.GetLocalPlayer() ~= pid
                    or Game.GetCurrentGameTurn() ~= turn or Players[pid]:IsTurnActive() ~= false
                    or UI.HasSentTurnComplete() ~= true or operatorHolds() or CivvisHotseatScreen.personTurn()
                    or not CivvisHotseatScreen.listed(cfg.HotseatSeats, 1)
                    or not CivvisHotseatScreen.listed(cfg.HotseatStubSeats, 0)
                    or next(cfg.HotseatHumanSeats or {}) ~= nil then return; end
            local locks = ExposedMembers.CivvisEventLocks;
            if not locks or locks.count ~= 1 or locks.overflow ~= 0 then return; end
            local id, entry = next(locks.held);
            if not entry or entry.ctx ~= NAME or entry.turn ~= turn then return; end
            if ms_ActiveSessionID ~= nil and DiplomacyManager.IsSessionIDOpen(ms_ActiveSessionID) ~= false then return; end
            if ContextPtr:IsHidden() ~= true or type(Close) ~= "function" then return; end
            if m_PopupDialog and m_PopupDialog:IsOpen() then return; end
            if Controls.BlackFadeAnim and not Controls.BlackFadeAnim:IsStopped() then return; end
            if #PlayerManager.GetAliveMajorIDs() ~= 2 or DiplomacyManager.HasQueuedSession(pid) ~= false
                    or DiplomacyManager.FindOpenSessionID(pid, 0) ~= nil then return; end
            Close();
            if locks.held[id] == nil then
                Automation.Log("CIVVISLAB hotseat handoff "..turn.."\n");
            end
        end
        LuaEvents.CivvisTableCheck.Add(function(pid, turn) pcall(check, pid, turn); end);
    end
"""


def once(body: str, token: str, replacement: str) -> str:
    if body.count(token) != 1:
        raise ValueError(f"expected one Hot Seat trial hook for {token}")
    return body.replace(token, replacement)


# Lobby.lua:1163 sets the game mode before a load. As in
# LoadSaveMenu_Shared.lua:327, ask the engine for the save type in that
# mode. LoadGameMenu.lua:108 passes the lobby server type to LoadGame.
RESTORE = r"""
        assert(GameModeTypes.HOTSEAT ~= nil and ServerType.SERVER_TYPE_HOTSEAT ~= nil);
        GameConfiguration.SetToDefaults(GameModeTypes.HOTSEAT);
        assert(GameConfiguration.IsHotseat() == true);
        local saveType = Network.GetGameConfigurationSaveType();
        assert(saveType and saveType ~= SaveTypes.SINGLE_PLAYER);
"""


def menu(reload: bool = False) -> str:
    text = once(lab.MENU, "GameConfiguration.SetToDefaults();",
                "assert(GameModeTypes.HOTSEAT ~= nil); GameConfiguration.SetToDefaults(GameModeTypes.HOTSEAT);")
    if reload:
        text = once(text, "local function load()", "local function load()" + RESTORE)
        text = once(text, "Type = SaveTypes.SINGLE_PLAYER,", "Type = saveType,")
        text = once(text, "return Network.LoadGame(file, ServerType.SERVER_TYPE_NONE);",
                    "return Network.LoadGame(file, ServerType.SERVER_TYPE_HOTSEAT);")
        return once(text, "return Network.HostGame(ServerType.SERVER_TYPE_NONE);", 'error("reload only");')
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


def instrument(body: str, module: str, first: int) -> str:
    """Use the normal decoder, observation restrictions and exact dispatcher receipts."""
    source = (lab.install.MOD_SOURCE / "CivvisSoloEmbedded.lua").read_text(encoding="utf-8")
    ignore = source[source.index("local unread = "):source.index("local function late(")]
    decode = source[source.index("local function number("):source.index("local function setup(")]
    port = Path(__file__).with_name("workshop_hotseat_port.lua").read_text(encoding="utf-8")
    port = once(port, "-- Standard planner event list and TSV decoder", ignore + decode)
    port = once(port, "-- Check the seat's actual view", replay.sight.TRACE + replay.cities.TRACE)
    port = once(port, "-- Record the exact request and response", replay.TRACE)
    port = once(port, "MODULE_SHA", module)
    port = once(port, "FIRST_TURN", str(first))
    body = replay.cities.instrument(replay.memory.instrument(body))
    calls = re.findall(r"CivvisSolo\.channel\.(\w+)", body)
    if sorted(calls) != ["closing", "costly", "discards", "emit", "learns", "ready", "rows", "whole"]:
        raise ValueError("unexpected seat adapter")
    body = body.replace("CivvisSolo.channel.", "CivvisPracticePort.")
    start = "local cfg=CivvisControlConfig or{};"
    body = once(body, start, port + "\n" + start)
    return once(body, replay.dispatch.ANCHOR, replay.dispatch.ANCHOR + replay.dispatch.TRACE)


def stage(control: Path, settings: dict, content: Path, first: int = 1, *, turns: int) -> str:
    """Modify only the freshly created lab files. The planner itself stays byte-identical."""
    slot_ok = "Save" not in settings if first == 1 else settings.get("Save") == SLOT
    if (type(first) is not int or type(turns) is not int or not 1 <= first < turns <= 40
            or not slot_ok):
        raise ValueError("unexpected Hot Seat start")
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
    target.write_text(instrument(target.read_text(encoding="utf-8"), module, first), encoding="utf-8")
    for name, hook, before, after in (
        ("CivvisControlHeartbeat.lua", "idle.seconds = idle.seconds + dt;", "", BETWEEN),
        ("CivvisControlAutoClose.lua", "ContextPtr:SetUpdate(tick);", DEAL, ""),
        # The next handoff can beat the host's stats poll on a fast reload.
        # Leave PlayerChange up before either script can act or export sight.
        ("CivvisControlAutoClose.lua", "function CivvisHotseatScreen.press(pid, turn, via)", "",
         f"\n\tif turn > {turns} then return false; end;"),
    ):
        target = control / name
        source = target.read_text(encoding="utf-8")
        target.write_text(once(source, hook, before + hook + after), encoding="utf-8")
    target = control / "MainMenu.lua"
    old = lab.MENU % lab.install.lua_value(settings)
    if not (text := target.read_text(encoding="utf-8")).endswith(old):
        raise ValueError("unexpected main menu")
    target.write_text(text.removesuffix(old) + menu(first > 1) % lab.install.lua_value(settings),
                      encoding="utf-8")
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


def inspect(log: Path, module: str, seed: int, turns: int, first: int = 1) -> dict:
    """Check both handoffs, the original slots and every order receipt."""
    starts, boards, deliveries, orders, markers = [], [], [], [], []
    handoffs = []
    with log.open(encoding="utf-8-sig") as f:
        for line in f:
            if line.startswith("CIVVISJSON "):
                event = json.loads(line.removeprefix("CIVVISJSON "))
                kind = event.get("kind")
                if kind == "seat":
                    boards.append(event)
                if kind == "hotseat_start_turn" and event["pressed"]:
                    if event["turn"] > turns:
                        raise ValueError("Hot Seat handoff after the last round")
                    if not event.get("again"):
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
            elif tag == "handoff":
                turn = int(value)
                if (not starts or starts[-1] != (turn, 1) or not deliveries or deliveries[-1][0] != turn
                        or len(orders) != len(deliveries) or turn in handoffs):
                    raise ValueError("unexpected diplomacy handoff")
                handoffs.append(turn)
            elif tag in ("ready", "installed", "loaded"):
                markers.append((tag, value))
            else:
                raise ValueError("unexpected trial receipt or planner failure")

    if markers != [("ready", ""), ("installed", ""), ("loaded", module)]:
        raise ValueError("wrong planner image or repeated launch")
    wanted = [(i, p) for i in range(first, turns + 1) for p in (0, 1)]
    if starts != wanted:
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
    if rounds != list(range(first, turns + 1)):
        raise ValueError("missing player round")
    counts = {turn: 0 for turn in rounds}
    for turn, frame in deliveries:
        if frame != counts[turn]:
            raise ValueError("missing or repeated decision")
        counts[turn] += 1
    applied = sum(row["applied"] for row in orders)
    if not applied:
        raise ValueError("no orders applied")
    return dict(first=first, last=turns, rounds=len(rounds), decisions=len(orders), diplomacy=handoffs,
                replans=len(orders) - len(rounds), applied=applied,
                refused=sum(row["refused"] for row in orders), seed=seed, difficulty=CONFIG["Difficulty"])


class Table(lab.Game):
    def __init__(self, content: Path, native: Path, turns: int, seed: int, *, opening: bytes | None = None,
                 keep_opening: bool = False):
        super().__init__(1, lab.LAB / "result", None, turns, start="hotseat",
                         setup=dict(CONFIG, MapSeed=seed, GameSeed=seed))
        self.label = "Hot Seat practice"
        self.first = 1 if opening is None else turns - 1
        self.opening = opening
        self.keep_opening = keep_opening
        if opening is not None:
            if not opening or self.first <= 1 or keep_opening:
                raise ValueError("expected one Hot Seat reload")
            self.setup["Save"] = SLOT
        self.content, self.native = content, native
        self.limit_s = 165 + 30 * (turns - self.first + 1)

    def say(self, text: str) -> None:
        print(f"{self.label} {text}", file=sys.stderr, flush=True)

    def prepare(self):
        trial.available()
        if not lab.LAB.name.startswith("civvis-trial-") or self.root.exists() or self.root.is_symlink():
            raise ValueError("expected a new trial home")
        lab.make_home(self.number, save_every_turn=self.keep_opening)
        if self.opening is not None:
            slot = self.root / lab.DOCUMENTS / f"Saves/Hotseat/{SLOT}.Civ6Save"
            if not slot.resolve().is_relative_to(self.root.resolve()):
                raise ValueError("unexpected Hot Seat slot")
            slot.parent.mkdir(parents=True, exist_ok=True)
            with slot.open("xb") as out:
                out.write(self.opening)
        lab.install_mods(self.root, None, controller(self.root, self.setup), self.setup)
        mods = self.root / lab.DOCUMENTS / "Mods"
        if [p.name for p in mods.iterdir()] != ["CivvisControl"]:
            raise ValueError("expected the local controller alone")
        self.module = stage(mods / "CivvisControl", self.setup, self.content, self.first, turns=self.until)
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
        whole = more.rfind(b"\n") + 1
        self.read_to += whole
        if (PREFIX + "failed").encode() in more:
            return "planner failure"
        # Player_Stats advances only after Start Turn. The staged controller
        # leaves that button untouched on the first unplayed handoff.
        # The current last event can have its closing brace but no newline.
        if b'"hotseat_turn"' in more:
            for line in more.splitlines():
                if not line.startswith(b"CIVVISJSON ") or b'"hotseat_turn"' not in line:
                    continue
                if not line.endswith(b"}"):
                    continue
                event = json.loads(line.removeprefix(b"CIVVISJSON "))
                if (event.get("kind") == "hotseat_turn" and event.get("run") == "embedded"
                        and event.get("screen") == "PlayerChange" and event.get("phase") == "begin"
                        and event.get("player") == 0 and event.get("turn") == self.until + 1):
                    return f"turn {self.until + 1}"
        return None

    def exercise(self) -> dict:
        tested = trial.tested_files(self.content, self.native)
        try:
            end = self.play()
            if end != f"turn {self.until + 1}":
                raise RuntimeError(f"incomplete Hot Seat run ({end})")
            log = self.out / "Automation.log"
            report = inspect(log, self.module, self.setup["MapSeed"], self.until, self.first)
            settings = dict(report, seats=[1], lineup="jack", live_rules=False, no_bonuses=True,
                            tested=dict(tested, last_seen=True, independent_seats=True))
            result = replay.verify(log, self.content, self.native, None, settings)
            if trial.tested_files(self.content, self.native) != tested:
                raise ValueError("planner or worker changed during the game")
            if self.keep_opening:
                slot = self.root / lab.DOCUMENTS / "Saves/Hotseat/auto" / f"AutoSave_{self.until - 1:04d}.Civ6Save"
                if not slot.resolve().is_relative_to(self.root.resolve()) or slot.is_symlink() or not slot.is_file():
                    raise ValueError("missing private Hot Seat save")
                self.opening = slot.read_bytes()
            if self.opening is not None:
                report["save_sha256"] = hashlib.sha256(self.opening).hexdigest()
            return dict(report, mode="hotseat_lab", tested=settings["tested"], replay=result)
        finally:
            self.stop()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("content", type=Path)
    parser.add_argument("--compare-native", type=Path, required=True)
    parser.add_argument("--turns", type=int, default=5)
    parser.add_argument("--seed", type=int, default=836642258)
    parser.add_argument("--reload", action="store_true", help="also replay the last two rounds in a second home")
    args = parser.parse_args()
    if args.reload and args.turns < 3:
        parser.error("Hot Seat reload needs at least three rounds")
    if sys.platform != "darwin" or not 2 <= args.turns <= 40 or not 1 <= args.seed <= 2147483647:
        parser.error("use macOS, 2 to 40 rounds and a positive 31-bit seed")
    if not args.compare_native.is_file():
        parser.error("expected a local decision worker")
    lab.require_notice(Path.home() / lab.OPTIONS)

    def halt(*_):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, halt)
    with trial.profile():
        game = Table(args.content, args.compare_native, args.turns, args.seed, keep_opening=args.reload)
        result = game.exercise()
    if args.reload:
        if not game.opening:
            raise ValueError("missing Hot Seat save")
        with trial.profile():
            resume = Table(args.content, args.compare_native, args.turns, args.seed, opening=game.opening).exercise()
        if resume["tested"] != result["tested"] or resume["save_sha256"] != result["save_sha256"]:
            raise ValueError("Hot Seat save or planner changed")
        result["resume"] = resume
    print(json.dumps(result, indent=2))


if __name__ == "__main__":
    main()
