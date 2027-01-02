#!/usr/bin/env python3
"""Test a staged AI fix build with the actual macOS game and no companion.

    python3 tools/workshop_trial.py STAGE/content --turns 6 --ruleset RULESET_STANDARD
    python3 tools/workshop_trial.py STAGE/content --turns 5 --opening PRIVATE_DIRECTORY
    python3 tools/workshop_trial.py STAGE/content --turns 5 --compare-native target/release/civvis_orders
    python3 tools/workshop_trial.py STAGE/content --map InlandSea.lua --start-era ERA_INFORMATION --reload

Cover all nine ranked strategies with --map-size MAPSIZE_LARGE in Gathering
Storm. Repeat with --map-size MAPSIZE_DUEL --lineup forward to check a
fixed assignment. The verifier checks the requested strategy
on every decision, even when another name would give identical orders.
Play each optional game mode once with --game-mode, and all of them together
by repeating it. The game itself has to say that exactly these were on.
With --compare-native each seat must also see the same map, edges and
rules as the human. A later era counts rounds from its own opening.
The report gives the game's raw turn numbers and the start in board.origin.

For repeated measurements use the same private opening directory from
each release checkout. Its first use plays a short setup game and keeps
the round-two autosave. Every timing run, including the first, reloads
that save in another clean profile. Only reuse trusted local openings.
`pace` splits a rival's turn into thinking and waiting (workshop_game.py).
Civ VI's clock runs three times as fast here as in a person's game, and what
waits for that clock ends sooner: use --clock 1 to see what a person sees.
The lab also draws the interface alone, hides every march and battle with
Quick Movement and Quick Combat, and has neither VSync nor the frame pace of a
person's game. --animations draws the map as they have it, at --clock 1, and
plays the rivals' marches and battles normally, three times as fast, or
skipped, whatever the save says. To compare them, run it once with each on the
same --opening. Every order waits for the next drawn frame, so --vsync off
shows what the screen's own pace costs. Leave the game's window in view.
The reported wall times are sampled at the lab's half-second interval.
Game CPU time includes rendering, the host and all players. An identical
opening does not guarantee identical later boards.

Only seat zero is simulated by a separate test controller. By default all
computer seats run the unmodified stage under its actual mod ID. For a
separate diagnostic, --compare-native logs requests and replies in a
disposable copy of the UI adapter. After Civ VI exits, the unmodified Lua
pages and supplied worker must reproduce those decisions. The test also
compares each AI seat's game rules with the observed human seat and
requires an actual unit or production order from each opening player.
Use normal trials for performance measurements and unmodified package checks.

Steam may give an older subscription precedence even in a scratch home.
Hide that one folder from the child only, leaving the subscription untouched.
The lab supplies its usual game lock, CPU guard, process and home isolation.
"""
from __future__ import annotations

import argparse
from collections.abc import Iterable
import contextlib
import hashlib
import json
import math
import os
from pathlib import Path
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import time

import civ6_lab as lab
from workshop_trial_home import SharedHomes
import workshop_game
import workshop_fair
from workshop_live_replay import ASSIGNED_LINEUPS
from civ6_control import gamelock, install, operator_presence, rivals, solo
from civ6_control.rivals.verify import START_ERAS, _resolved_setup, verify

RULESETS = ("RULESET_EXPANSION_2", "RULESET_EXPANSION_1", "RULESET_STANDARD")
SIZES = {"MAPSIZE_DUEL": 2, "MAPSIZE_TINY": 4, "MAPSIZE_SMALL": 6, "MAPSIZE_STANDARD": 8,
         "MAPSIZE_LARGE": 10, "MAPSIZE_HUGE": 12}
#: The switches of the Create Game screen. The last one picks others by itself.
MODES = tuple(mode for mode in lab.civ6_play.GAME_MODES if mode != "GAMEMODE_RANDOM")
DEFAULT_MAP = "Continents.lua"
DEFAULT_ERA = "ERA_ANCIENT"


def seats(size: str, lineup: str) -> list[int]:
    return list(range(1, SIZES[size], 2 if lineup == "split" else 1))


def board_rules(event: dict, size: str) -> dict:
    """Rules that change decisions, independent of who controls the seat."""
    speed, victories = event.get("speed"), event.get("victories")
    if (type(event.get("players")) is not int or event["players"] != SIZES[size] or not isinstance(speed, str)
            or not speed.startswith("GAMESPEED_") or not isinstance(victories, dict)
            or "conquest" not in victories or not all(isinstance(v, bool) for v in victories.values())):
        raise ValueError("incomplete board rules")
    return dict(players=event["players"], speed=speed, victories=victories)


def check_board(seat: int, stream, report: dict) -> None:
    """All workers can agree on bad inputs. Compare each seat with the host."""
    from civ6_embedded_orders import order_counts, tsv_orders

    board = report["board"]
    first = report["first"] - board["origin"] + 1
    last = report["last"] - board["origin"] + 1
    seen = False
    # Reloads and mid-game seats can legitimately have nothing to do.
    needs_action = first == 1 and last > first
    previous, next_frame = first - 1, 0
    for request, reply in stream:
        header, _, events = request.partition(b"\n")
        stamp = json.loads(header)
        turn, frame = stamp["turn"], stamp.get("frame")
        if type(turn) is not int or not first <= turn <= last or turn not in (previous, previous + 1):
            raise ValueError(f"wrong planner round for seat {seat}")
        # Contact and production may open extra frames beyond the normal limit.
        if type(frame) is not int or frame != (next_frame if turn == previous else 0):
            raise ValueError(f"wrong planner frame for seat {seat}")
        previous, next_frame = turn, frame + 1
        for line in events.splitlines():
            if b'"seat"' not in line:
                continue
            event = json.loads(line)
            if event.get("kind") != "seat":
                continue
            if (event.get("local_player") != seat or event.get("map") != board["map"]
                    or event.get("walled", False) is not board["walled"]
                    or event.get("start_era") != board["start_era"]
                    or board_rules(event, report["size"]) != board_rules(board, report["size"])
                    or event.get("size") != report["size"] or event.get("ruleset") != report["ruleset"]
                    or sorted(event.get("modes") or []) != report["modes"]):
                raise ValueError(f"wrong board for seat {seat}")
            # The game temporarily borrows computer seats. is_human can be true.
            required = ("computer", "order_queue", "moves_at_turn_start", "settler_escort_sync",
                        "tile_delta", "replan_frames")
            if (any(event.get(k) is not True for k in required)
                    or type(event.get("replan_frame_limit")) is not int or event["replan_frame_limit"] != 2):
                raise ValueError(f"unexpected planning settings for seat {seat}")
            seen = True
        if not seen:
            raise ValueError(f"missing board for seat {seat}")
        if needs_action:
            rows = order_counts(tsv_orders(reply, stamp))
            needs_action = not (rows["unit"] or rows["produce"])
    if previous != last:
        raise ValueError(f"missing final round for seat {seat}")
    if needs_action:
        raise ValueError(f"no opening unit or production order for seat {seat}")


# CivvisSolo stores the assigned lane in the second field of the player's
# memory. Read both sides from the simulated human seat after each round,
# independently of the request going into the planner. Split seats have gaps.
ASSIGNMENTS = r"""
Events.LocalPlayerTurnBegin.Add(function()
    if Game.GetLocalPlayer() ~= 0 then return end
    local plans = ExposedMembers.CivvisSoloPlans or {}
    local seats, active, saved = {}, {}, {}
    for id in pairs(plans) do seats[#seats+1] = id end
    table.sort(seats)
    for _, id in ipairs(seats) do
        local memory = Players[id]:GetProperty("CivvisRivalsMemory1") or ""
        local lane = memory:match("^%a+|(%a+)|%d+|%d+$")
        active[#active+1] = id.."="..plans[id]
        saved[#saved+1] = id.."="..tostring(lane)
    end
    Automation.Log("CIVVISLAB assigned "..Game.GetCurrentGameTurn().." "..table.concat(active,",")
        .." "..table.concat(saved,",").."\n")
end)
"""


def packaged_memory(content: Path) -> bool:
    """An older package can only try the lab filter. Never apply both."""
    key = b"CIVVIS_LAST_SEEN"
    files = [content / "CivvisSetup.sql", content / "CivvisSoloBody.lua"]
    menu, controller = [path.is_file() and key in path.read_bytes() for path in files]
    if menu != controller:
        raise ValueError("last sightings must be available in both setup and controller")
    return menu


def check_memory_setting(records: Path) -> None:
    with records.open(encoding="utf-8", errors="replace") as stream:
        settings = {line.rstrip() for line in stream if line.startswith("CIVVISLAB memory ")}
    if settings != {"CIVVISLAB memory true"}:
        raise ValueError("game did not enable CIVVIS last sightings")


# During a hidden wait, control returns to the person between *every*
# pair of rivals. Only the person's next active turn should bring back
# the four screen groups and the original yield setting. Use the controls
# themselves, independently of the controller's private wait flag.
WAIT_OBSERVER = r"""
local labCovered = false
local function requireWait(ok, reason)
    if not ok then
        Automation.Log("CIVVISLAB wait failed "..reason.."\n")
        error(reason)
    end
end
local function checkWait(player, start, record)
    if not labCovered and not start then return end
    local option = GameConfiguration.GetValue("CIVVIS_HIDE_HUD")
    requireWait(option == true or option == 1, "option missing")
    local width, height = UIManager:GetScreenSizeVal()
    local covered = nil
    for _, name in ipairs({"HUD", "TopLevelHUD", "PartialScreens", "WorldViewControls"}) do
        local group = ContextPtr:LookUpControl("/InGame/"..name)
        requireWait(group and math.abs(group:GetOffsetX()) < width, name.." missing or off to the side")
        local away = math.abs(group:GetOffsetY()) >= height
        requireWait(covered == nil or covered == away, name.." moved separately from HUD")
        covered = away
        if not away and name == "HUD" then
            requireWait(group:IsHidden() == false and group:GetAlpha() == 1, "HUD did not return at full opacity")
        end
    end
    local icons = UILens.IsLayerOn(UILens.CreateLensLayerHash("Yield_Icons"))
    requireWait(UILens.IsLayerOn(UILens.CreateLensLayerHash("City_Yields")) == false, "city yields visible")
    if covered then
        requireWait(icons == false, "yield icons visible")
        if record and not labCovered then Automation.Log("CIVVISLAB wait covered\n") end
    else
        requireWait(labCovered and player == 0 and Players[0]:IsTurnActive() and not ExposedMembers.CivvisSoloOpen,
                    "HUD visible before human turn")
        requireWait(icons == UserConfiguration.ShowMapYield(), "map yields did not return to saved setting")
        requireWait(Game.GetLocalObserver() == 0, "observer did not return to player")
        if record then
            Automation.Log("CIVVISLAB wait restored\n")
            -- As in CivvisSolo.say, release the last record even if
            -- the scripted player stops giving orders on this turn.
            Automation.Log("CIVVISLAB .\n")
        end
    end
    labCovered = covered
end
"""


# Only the disposable human controller observes the game. The Workshop files
# stay byte-identical. Sample the switch itself and subsequent core publishes.
HANDOFF_OBSERVER = r"""
do
    local last, active = "", false
    local function sample()
        local player = Game.GetLocalPlayer()
        if not player or player < 0 then return end
        if checkWait then checkWait(player, player ~= 0, true) end
        local viewer = ExposedMembers.CivvisSoloViewer
        if player == 0 and (viewer ~= nil or not active) then return end
        local hud = ContextPtr:LookUpControl("/InGame/HUD")
        local function layer(name)
            return tostring(UILens.IsLayerOn(UILens.CreateLensLayerHash(name)))
        end
        local function volume(bus)
            return tostring(Options.GetAudioOption("Sound", bus.." Volume"))
        end
        local state = table.concat({tostring(player), tostring(UserConfiguration.ShowMapYield()), tostring(viewer),
            tostring(hud and hud:GetAlpha()), layer("Yield_Icons"), layer("City_Yields"),
            volume("SFX"), volume("Ambience"), volume("Speech")}, " ")
        if state ~= last then
            Automation.Log("CIVVISLAB handoff "..state.." "..tostring(UI.GetElapsedTime()).."\n")
            last = state
        end
        active = player ~= 0
    end
    local function observe()
        if not pcall(sample) and last ~= "error" then
            Automation.Log("CIVVISLAB handoff error\n")
            last = "error"
        end
    end
    Events.LocalPlayerChanged.Add(observe)
    Events.GameCoreEventPublishComplete.Add(observe)
    if checkWait then
        Events.LocalPlayerTurnBegin.Add(observe)
        -- Our turn listener can run before the Workshop's. Sample again
        -- from the lab heartbeat even if the human issues no orders.
        LuaEvents.CivvisControlPulse.Add(observe)
    end
end
"""


# Options.lua:115-137,227-236,1528 uses the fourth argument to distinguish
# preview from save. On macOS GetAudioOption still reports 73 immediately
# after a temporary SFX change to 17. Trace every attempted mixer change
# in a separate disposable copy. The original two games stay uninstrumented.
MIXER_TRACE = r"""
local originalOptions = Options
local Options = setmetatable({
    SetAudioOption = function(group, bus, ...)
        Automation.Log("CIVVISLAB mixer "..tostring(group).." "..tostring(bus).."\n")
        return originalOptions.SetAudioOption(group, bus, ...)
    end
}, {__index=originalOptions})
-- The simulated human never opens production. The stock Close()
-- plays a sound and signals this event even on a hidden panel.
LuaEvents.ProductionPanel_Close.Add(function()
    if ExposedMembers.CivvisSoloHandoff or ExposedMembers.CivvisSoloOpen then
        Automation.Log("CIVVISLAB production closed\n")
    end
end)
-- In the same disposable copy check every controller update. A complete
-- return in the event log alone cannot catch hiding the HUD in advance.
-- The default wait keeps these groups on screen (InGame.xml:17,34,47,76).
local groups = {"HUD", "TopLevelHUD", "PartialScreens", "WorldViewControls"}
local function checkPlacement()
    local width, height = UIManager:GetScreenSizeVal()
    for _, name in ipairs(groups) do
        local group = ContextPtr:LookUpControl("/InGame/"..name)
        assert(group and math.abs(group:GetOffsetX()) < width and math.abs(group:GetOffsetY()) < height)
        if name == "HUD" then assert(group:IsHidden() == false and group:GetAlpha() == 1) end
    end
end
local sawPlayback = false
local function checkFrame(after)
    local open = ExposedMembers.CivvisSoloOpen
    -- A new seat can open immediately before the update that hides the HUD.
    -- From that update on, check both edges even in gaps between seats.
    if checkWait then checkWait(Game.GetLocalPlayer(), after and open, false) end
    if not open then return end
    -- Both quick options changed on turn 214 of a Huge game that
    -- started with normal playback. Check each edge, log success once.
    if UserConfiguration.IsQuickMovement() ~= false or UserConfiguration.IsQuickCombat() ~= false
            or Options.GetGraphicsOption("Debug", "UIOnlyRendering") ~= 0 then
        return false
    end
    if not sawPlayback then
        Automation.Log("CIVVISLAB playback normal\n")
        sawPlayback = true
    end
    if not checkWait then checkPlacement() end
    local icons = UILens.IsLayerOn(UILens.CreateLensLayerHash("Yield_Icons"))
    local city = UILens.IsLayerOn(UILens.CreateLensLayerHash("City_Yields"))
    assert(Game.GetLocalPlayer() == 0 and Game.GetLocalObserver() == 0
           and icons == (not labCovered and UserConfiguration.ShowMapYield()) and not city)
    return open.seat
end
local function traceUpdate(update)
    ContextPtr:SetUpdate(function(dt)
        local before, seat = pcall(checkFrame)
        update(dt)
        local after, current = pcall(checkFrame, true)
        if not before or not after then
            Automation.Log("CIVVISLAB frame interrupted\n")
        elseif seat == false or current == false then
            Automation.Log("CIVVISLAB frame playback changed\n")
        elseif seat or current then
            local scale = tonumber(ExposedMembers.CivvisTimeScale) or 1
            Automation.Log(string.format("CIVVISLAB frame %d %.3f\n", seat or current, 1000 * dt / scale))
        end
    end)
end
"""
SOUND = {"SFX": 73, "Ambience": 42, "Speech": 61}


def trace_controller(script: Path, *, hide_hud: bool = False) -> None:
    data = script.read_bytes()
    update = b"ContextPtr:SetUpdate(function(dt)"
    if data.count(update) != 1:
        raise ValueError("cannot trace handoff frames")
    prefix = WAIT_OBSERVER if hide_hud else "local checkWait, labCovered\n"
    script.write_bytes((prefix + MIXER_TRACE).encode() + data.replace(update, b"traceUpdate(function(dt)"))


def set_animations(script: Path, mode: str) -> None:
    """Choose the setting in a disposable copy: a saved opening has its own."""
    data, choice = script.read_bytes(), b"hurry.choose(got and value);"
    # A build from before the setting plays them normally.
    if data.count(choice) == 1:
        script.write_bytes(data.replace(choice, f'hurry.choose("{mode}");'.encode()))
    elif mode != "normal":
        raise ValueError("this build has no setting for opponent animations")


def show_map(options: Path, vsync: bool) -> None:
    """Draw as a person's game does: Civ VI ships with VSync on and its own frame limiter off."""
    missing = [key for name, wanted in (
        ("UserOptions.txt", {"QuickMovement": 0, "QuickCombat": 0}),
        ("GraphicsOptions.txt", {"UIOnlyRendering": 0, "VSync": int(vsync)}),
        ("AppOptions.txt", {"TickIntervalInMS": 0})) for key in lab.set_options(options / name, wanted)]
    if missing:
        raise RuntimeError("missing trial options: " + ", ".join(missing))


ANIMATIONS = re.compile(r"CIVVIS_SOLO animations seconds=([\d.]+) shown=([\d.]+) works=(true|false)\s*")


def animation_report(records: Path, mode: str, vsync: bool = True) -> dict:
    """Whether Civ VI's clock ran faster, as the mod measured it against a real one."""
    with records.open(encoding="utf-8-sig", errors="replace") as lines:
        found = [match for match in map(ANIMATIONS.fullmatch, lines) if match]
    if len(found) > 1 or (found and mode != "fast"):
        raise ValueError("unexpected measurements of the animation speed")
    result = {"mode": mode, "vsync": vsync}
    if mode == "fast":
        # Under a second of marches and battles is too little to tell.
        result["works"] = found[0][3] == "true" if found else None
        if found:
            result.update(seconds=float(found[0][1]), shown=float(found[0][2]))
    return result


def handoff_options(options: Path, fresh: bool, *, animate: bool = False) -> None:
    # Disabled audio returns 100 for every bus. Enable the real mixer but
    # silence master output before launch. Only edit the disposable home.
    volumes = {f"{bus} Volume": value for bus, value in SOUND.items()}
    volumes.update({"Master Volume": 0, "Music Volume": 0, "Mute Focus": 1})
    user = {"ShowMapYields": int(fresh)}
    if animate:
        # Quick Movement hid a half-played move on the last seat of a
        # Huge round. Keep the two unmodified games fast for comparison.
        user.update(QuickMovement=0, QuickCombat=0)
        if lab.set_options(options / "GraphicsOptions.txt", {"UIOnlyRendering": 0}):
            raise RuntimeError("missing trial world rendering option")
    if (lab.set_options(options / "UserOptions.txt", user)
            or lab.set_options(options / "SoundOpts.txt", volumes)
            or lab.set_options(options / "AppOptions.txt", {"EnableAudio": 1})):
        raise RuntimeError("missing trial yield or sound options")


def handoff_report(records: Path, expected: list[int], yields: bool, *, rounds: int = 1,
                   trace: bool = False, hide_hud: bool = False) -> dict:
    """Each rival turn ends without a switch, or with one that returns in the same UI frame, unfaded and unmuted."""
    frames, returns = [], 0
    quiet = {}
    seen, sampled = {}, set()
    pending = None
    playback = False
    covered, waits = False, 0
    with records.open(encoding="utf-8-sig", errors="replace") as stream:
        for line in stream:
            if line.startswith("CIVVISLAB wait "):
                if line.startswith("CIVVISLAB wait failed "):
                    raise ValueError("hidden HUD check failed for " + line.removeprefix("CIVVISLAB wait failed ").strip())
                if not hide_hud or pending is not None:
                    raise ValueError("unexpected HUD transition")
                if line.rstrip() == "CIVVISLAB wait covered" and not covered:
                    covered = True
                elif line.rstrip() == "CIVVISLAB wait restored" and covered:
                    waits += 1
                    if any(seen.get(seat, 0) + quiet.get(seat, 0) != waits for seat in expected):
                        raise ValueError("HUD restored before all rivals finished")
                    covered = False
                else:
                    raise ValueError("unexpected HUD transition")
                continue
            if line.startswith("CIVVISLAB production "):
                raise ValueError("handoff closed the production panel")
            if line.startswith("CIVVISLAB mixer "):
                raise ValueError("handoff changed the mixer")
            if trace and line.rstrip() == "CIVVISLAB playback normal":
                playback = True
                continue
            if trace and line.startswith("CIVVISLAB frame "):
                if line.rstrip() == "CIVVISLAB frame playback changed":
                    raise ValueError("handoff playback requires world rendering with Quick Movement and Quick Combat off")
                match = re.fullmatch(r"CIVVISLAB frame (\d+) (\d+\.\d+)", line.rstrip())
                if not match or pending is not None:
                    raise ValueError("interrupted handoff frame")
                sampled.add(int(match[1]))
                frames.append(float(match[2]))
                continue
            if line.startswith("CIVVIS_SOLO close ") and line.rstrip().endswith(" quiet"):
                seat = int(re.search(r" seat=(\d+) ", line)[1])
                if hide_hud and not covered:
                    raise ValueError("quiet turn outside the hidden wait")
                quiet[seat] = quiet.get(seat, 0) + 1
                continue
            if not line.startswith("CIVVISLAB handoff "):
                continue
            values = line.split()[2:]
            if len(values) != 10:
                raise ValueError("incomplete handoff observation")
            player, setting, viewer, alpha, icons, city, sfx, ambience, speech, stamp = values
            if not math.isfinite(float(stamp)) or float(stamp) < 0:
                raise ValueError("invalid handoff timestamp")
            volumes = tuple(map(float, (sfx, ambience, speech)))
            if volumes != tuple(SOUND.values()):
                raise ValueError("handoff changed saved audio levels")
            if setting != str(yields).lower():
                raise ValueError("handoff changed the saved map setting")
            if hide_hud != covered:
                raise ValueError("handoff outside the hidden wait")
            if player == "0":
                if (stamp != pending or viewer != "nil" or float(alpha) != 1
                        or icons != str(yields and not covered).lower() or city != "false"):
                    raise ValueError("handoff did not restore the player's UI and sound")
                pending = None
                returns += 1
            else:
                if (pending is not None or viewer != "0" or float(alpha) != 0
                        or icons != "false" or city != "false"):
                    raise ValueError("rival information exposed during a handoff")
                seat = int(player)
                seen[seat] = seen.get(seat, 0) + 1
                pending = stamp
    # The game verifier requires each seat to finish every round. Do not
    # let a missing pair in a later round pass on first-round coverage.
    # A second, protected switch is still an extra map update. Name the
    # seat and count so a retry can be distinguished from a missing turn.
    for seat in expected:
        count = seen.get(seat, 0) + quiet.get(seat, 0)
        if count != rounds:
            raise ValueError(f"handoff coverage mismatch for seat {seat} (expected {rounds}, observed {count})")
    seats = seen.keys() | quiet.keys()
    if not seats or seats != set(expected) or pending is not None or (trace and sampled != seats):
        raise ValueError("missing handoff coverage")
    result = dict(seats=sorted(seats), restored=returns, without_switch=sum(quiet.values()), same_frame=True,
                  yields=yields)
    if hide_hud:
        if covered or waits != rounds:
            raise ValueError("missing HUD restoration on the player's turn")
        result["hidden_waits"] = waits
    if trace:
        if not playback:
            raise ValueError("missing normal movement and combat playback in the handoff trial")
        # Record long frames for comparisons on the same machine and save.
        # The privacy and continuity checks above apply at any render speed.
        frames.sort()
        result.update(checked_frames=len(frames), mixer_writes=0, production_closes=0, normal_playback=True,
                      frame_ms=dict(p95=frames[math.ceil(.95 * len(frames)) - 1],
                                    p99=frames[math.ceil(.99 * len(frames)) - 1],
                                    maximum=frames[-1], over_100=sum(ms > 100 for ms in frames)))
    return result


def gate_human(control: Path, turns: int, *, handoffs: bool = False, relative: bool = False,
               assigned: bool = False, fair_players: int = 0, hide_hud: bool = False) -> None:
    """Dismiss the load screen as usual. Never drive a borrowed rival turn.

    The statistics file advances on the next human turn. Stop there to
    leave a complete game log, not an open seat from the following round.
    """
    guard = 'rivals = type(cfg.SoloSeats) == "table" and #cfg.SoloSeats > 0'
    gate = "if CivvisSeat.seat == nil then return not CivvisSeat.rivals or Game.GetLocalPlayer() == 0; end"
    files = [(f, f.read_text(encoding="utf-8")) for f in control.glob("*.lua")]
    # A lab can have the source controller or the installer's compact one.
    # Do not select one if both are present, even in different files.
    forms = [(guard, gate), (install.installed_lua(guard, compact=True),
                             install.installed_lua(gate, compact=True))]
    matches = [(f, text, key, check) for f, text in files for key, check in forms if key in text]
    if len(matches) != 1:
        raise RuntimeError("cannot isolate the lab controller to the human seat")
    file, text, guard, gate = matches[0]
    if text.count(guard) != 1 or text.count(gate) != 1:
        raise RuntimeError("cannot isolate the lab controller to the human seat")
    turn = "(Game.GetCurrentGameTurn() or 0)"
    if relative:
        turn += "-math.max(1,GameConfiguration.GetStartTurn() or 1)+1"
    view = f"if CivvisSeat.seat == nil then return Game.GetLocalPlayer()==0 and {turn}<={turns}; end"
    # Only this lab's simulated player can see these private receipts. The
    # report, CI and public mod never include opponents' assigned strategies.
    observe = r"""
Events.LocalPlayerTurnBegin.Add(function()
    if Game.GetLocalPlayer() ~= 0 then return end
    local era = GameInfo.Eras[GameConfiguration.GetStartEra()]
    local quick = GameConfiguration.GetValue("CIVVIS_QUICK_TURNS")
    local memory = GameConfiguration.GetValue("CIVVIS_LAST_SEEN")
    if memory ~= nil then
        Automation.Log("CIVVISLAB memory "..tostring(memory == true or memory == 1).."\n")
    end
    Automation.Log("CIVVISLAB board "..tostring(GameConfiguration.GetStartTurn()).." "
        ..tostring(era and era.EraType).." "..tostring(Map.IsWrapX()).." "..tostring(quick == true or quick == 1).."\n")
    local read = ExposedMembers.CivvisRivalsSite
    if read then
        -- Before PlayerTurnStartComplete the property can return no values.
        -- Bind it first so tostring receives nil on that opening callback.
        local current, saved = read(), Game:GetProperty("CivvisRivalsSite1")
        Automation.Log("CIVVISLAB draw "..tostring(Game.GetCurrentGameTurn()).." "..tostring(current)
            .." "..tostring(saved).."\n")
    end
end)
"""
    # The simulated person uses the stock stub, so install._write_mod
    # leaves the leader screen at its ordinary priority. Load the lab's
    # handler after Quick Deals too. Otherwise a first meeting can leave
    # a rival waiting forever for a reply from the unattended seat.
    info = control / "CivvisControl.modinfo"
    ordered = install.leader_screen_load_order(info.read_text(encoding="utf-8"))
    info.write_text(ordered, encoding="utf-8")
    if assigned:
        observe += ASSIGNMENTS
    if fair_players:
        observe += workshop_fair.OBSERVER.replace("LAST_SEAT", str(fair_players - 1))
    if handoffs:
        wait = WAIT_OBSERVER if hide_hud else "local checkWait\n"
        observe += "do\n" + wait + HANDOFF_OBSERVER + "end\n"
    file.write_text(text.replace(guard, "rivals = true").replace(gate, view) + observe, encoding="utf-8")


def draw(log: Path, first: int, last: int, expected: list[int], *, origin: int = 1,
         assigned: bool = False) -> str:
    """The first round can begin before the game saves the assignment."""
    first = max(first, origin + 1)
    tag = "assigned" if assigned else "draw"
    observed, turns = set(), set()
    for line in log.read_text(encoding="utf-8-sig", errors="replace").splitlines():
        match = re.fullmatch(rf"CIVVISLAB {tag} (\d+) (\S+) (\S+)", line)
        if not match or not first <= int(match[1]) <= last:
            continue
        picked = match[2]
        if (picked != match[3] or not re.fullmatch(r"\d+=[a-z]+(?:,\d+=[a-z]+)*", picked)
                or [int(x) for x in re.findall(r"(\d+)=", picked)] != expected):
            raise ValueError("active lineup disagrees with the saved seats")
        observed.add(picked)
        turns.add(int(match[1]))
    if len(observed) != 1 or turns != set(range(first, last + 1)):
        raise ValueError("missing or changed saved lineup")
    return observed.pop()


def available() -> None:
    if reason := gamelock.operator_halt_description() or lab.seat_taken():
        raise RuntimeError(reason)
    if (operator_presence.hid_idle_seconds() or 0) < operator_presence.DEFAULT_THRESHOLD_SECONDS:
        raise RuntimeError("the desktop is in use")


def process_cpu(pid: int) -> float | None:
    """The game's accumulated CPU time in seconds, independent of the lab process."""
    try:
        value = subprocess.run(["ps", "-o", "cputime=", "-p", str(pid)], capture_output=True, text=True,
                               timeout=2, check=True).stdout.strip()
    except (OSError, subprocess.SubprocessError):
        return None
    if not re.fullmatch(r"(?:\d+:){1,2}\d+(?:\.\d+)?", value):
        return None
    return sum(float(part) * 60**i for i, part in enumerate(reversed(value.split(":"))))


def native_digest(native: Path) -> str:
    with native.open("rb") as binary:
        return hashlib.file_digest(binary, "sha256").hexdigest()


def tested_files(content: Path, native: Path | None) -> dict:
    """Identify the entire unmodified input, before any private lab instrumentation."""
    files = verify(content)["payload_sha256"]
    payload = json.dumps(files, sort_keys=True, separators=(",", ":")).encode()
    result = {"package_sha256": hashlib.sha256(payload).hexdigest()}
    if native:
        result["native_sha256"] = native_digest(native)
    return result


class Trial(lab.Game):
    check_handoffs = False
    trace_mixer = False

    def __init__(self, content: Path, size: str, lineup: str, ruleset: str, turns: int, *,
                 homes: SharedHomes | None = None,
                 first: int = 1, opening: bytes | None = None, native: Path | None = None,
                 clock: int = 3, live_rules: bool = False, modes: Iterable[str] = (),
                 map_script: str = DEFAULT_MAP, start_era: str = DEFAULT_ERA, no_bonuses: bool = False,
                 independent_seats: bool = False, last_seen: bool = False, hide_hud: bool = False,
                 animations: str | None = None, vsync: bool = True):
        self.fresh, self.homes = first == 1, homes
        self.slot = homes.new() if homes else None
        number = self.slot.number if self.slot else (1 if self.fresh else 2)
        super().__init__(number, (homes.logs if homes else lab.LAB) / f"logs-{first}", None, turns)
        self.first, self.opening, self.native, self.clock = first, opening, native, clock
        self.live_rules, self.modes = live_rules, sorted(set(modes))
        if no_bonuses and (lineup == "split" or turns <= first):
            raise ValueError("no-bonus trials require all CIVVIS rivals and at least two rounds")
        if independent_seats and (not no_bonuses or not native):
            raise ValueError("independent rivals require --compare-native and --no-bonuses")
        if last_seen and (not no_bonuses or not native):
            raise ValueError("tile memory requires --compare-native and --no-bonuses")
        if animations and clock != 1:
            raise ValueError("animations need the game's own clock")
        self.last_seen = last_seen
        self.hide_hud = hide_hud
        self.animations, self.vsync = animations, vsync
        self.use_saved_memory = last_seen and packaged_memory(content)
        self.no_bonuses, self.independent_seats = no_bonuses, independent_seats
        self.map_script, self.start_era = map_script, start_era
        self.later_start = first == 1 and start_era != DEFAULT_ERA
        self.draw = None
        self.launched = None
        self.marks = {}
        self.tested = None
        self.content, self.size, self.lineup, self.ruleset = content, size, lineup, ruleset
        self.label = f"AI fix {lineup} {ruleset}"

    def say(self, text: str) -> None:
        print(f"{self.label} {text}", file=sys.stderr, flush=True)

    def record_assignments(self) -> bool:
        return (self.native is not None and self.lineup in ASSIGNED_LINEUPS
                and len(seats(self.size, self.lineup)) > 1)

    def prepare(self) -> None:
        available()
        if self.slot:
            self.slot.check(self.root, fresh=True)
        elif self.root.exists():
            raise RuntimeError("expected a fresh lab home")
        lab.make_home(self.number, save_every_turn=True)
        if self.check_handoffs:
            handoff_options(self.root / lab.OPTIONS, self.fresh, animate=self.trace_mixer)
        if self.animations:
            show_map(self.root / lab.OPTIONS, self.vsync)
        setup = lab.civ6_play.build_parser().parse_args([
            "--tag", lab.SEAT, "--difficulty", "DIFFICULTY_PRINCE", "--map-size", self.size,
            "--map", self.map_script,
            *(word for mode in self.modes for word in ("--game-mode", mode)),
        ])
        config = lab.civ6_play.build_config(setup)
        # Even an empty filter would exclude all AI fix players.
        config.pop("AiFixSeats", None)
        if any(config.get(key) for key in ("Hotseat", "SoloSeats", "FiraxisSelfPlay", "CivvisDecides", "RivalMods")):
            raise RuntimeError("another controller selected")
        # The lab's menu script hosts with `GameValues` alone.
        # The trial drives the human locally. No app creates the orders tables.
        config.update(RuleSet=self.ruleset, GameValues={"CIVVIS_LINEUP": self.lineup, **dict.fromkeys(self.modes, True)},
                      DebugTimeScale=self.clock if self.clock > 1 else None, AnnouncementSeconds=0.05, EraAnnouncementSeconds=0.05,
                      MaxTurns=500, OrdersDb=None)
        # Exercise both profiles explicitly, even if the menu default changes.
        config["GameValues"]["CIVVIS_LIVE_RULES"] = self.live_rules
        if self.hide_hud and self.fresh:
            config["GameValues"]["CIVVIS_HIDE_HUD"] = True
        if self.use_saved_memory:
            config["GameValues"]["CIVVIS_LAST_SEEN"] = True
        if self.no_bonuses:
            config["GameValues"].update(CIVVIS_BONUSES="fair4", CIVVIS_OPEN_BOOK=False,
                                        CIVVIS_SHOW_STRATEGIES=False)
        front = {k: config[k] for k in ("RuleSet", "MapScript", "MapSize", "Difficulty", "GameSpeed", "MapSeed",
                                        "GameSeed", "MaxTurns", "GameValues", "Leader", "CivvisDecides")
                 if config.get(k) is not None}
        if self.later_start:
            front["StartEra"] = self.start_era
        if self.first > 1:
            saves = Path(lab.DOCUMENTS) / "Saves/Single"
            target = self.root / saves / f"{lab.SAVE}.Civ6Save"
            if self.opening is None:
                original = self.homes.opening() if self.homes else lab.LAB / "homes/1"
                shutil.copy2(original / saves / "auto" / f"AutoSave_{self.first:04d}.Civ6Save", target)
            else:
                target.write_bytes(self.opening)
            front = {"Save": lab.SAVE}
        mods = self.root / lab.DOCUMENTS / "Mods"
        if any(mods.iterdir()):
            raise RuntimeError("expected a clean lab profile")
        lab.install_mods(self.root, None, config, front)
        gate_human(mods / "CivvisControl", self.until, handoffs=self.check_handoffs, relative=self.later_start,
                   hide_hud=self.hide_hud,
                   assigned=self.record_assignments(), fair_players=SIZES[self.size] if self.no_bonuses else 0)
        # Trace only a fresh trial copy, even when the parent lab is shared.
        private, target = lab.LAB, mods / "CivvisRivals"
        if self.slot:
            private = self.root / "civvis-trial-stage"
            private.mkdir(mode=0o700)
            if self.content.is_symlink() or any(p.is_symlink() for p in self.content.rglob("*")):
                raise ValueError("expected a stage without links")
        staged = shutil.copytree(self.content, private / target.name if self.slot else target, symlinks=True)
        self.tested = tested_files(staged, self.native)
        if self.trace_mixer:
            script = staged / "CivvisSoloMark.lua"
            if script.is_symlink() or not script.resolve().is_relative_to(self.root.resolve()):
                raise ValueError("expected a private handoff controller")
            trace_controller(script, hide_hud=self.hide_hud)
            self.tested["mixer_trace"] = True
        if self.animations:
            set_animations(staged / "CivvisSoloMark.lua", self.animations)
            self.tested["animations"] = self.animations
        if self.native:
            import workshop_live_replay
            if self.independent_seats:
                # This changes a planner input. Release coverage requires an
                # exact match with tested_files and must reject this experiment.
                self.tested["independent_seats"] = True
            if self.last_seen:
                self.tested["last_seen"] = True
                if self.use_saved_memory:
                    self.tested["packaged_memory"] = True
            workshop_live_replay.instrument(private, staged, self.content, check_sight=self.no_bonuses,
                                             independent=self.independent_seats,
                                             last_seen=self.last_seen and not self.use_saved_memory)
        if self.slot:
            self.slot.check(self.root)
            if target.exists() or target.is_symlink():
                raise RuntimeError("expected a fresh mod folder")
            staged.rename(target)

    def launch_command(self) -> list[str]:
        available()
        if self.slot:
            self.slot.check(self.root)
        sub = lab.env.macos_workshop_dir() / rivals.PUBLIC_ITEM
        start = super().launch_command()
        self.launched = time.monotonic()
        if not sub.exists():
            return start
        profile = '(version 1)(allow default)(deny file-read* (subpath (param "ITEM")))'
        return ["/usr/bin/sandbox-exec", "-D", f"ITEM={sub.resolve()}", "-p", profile, *start]

    def turn(self) -> int:
        turn = super().turn()
        # The first Information era round can be 208. Keep the lab, its
        # measurements and autosaves on the game's clock, including reloads.
        if self.later_start and self.first == 1 and turn > 1:
            self.first, self.until = turn, turn + self.until - 1
        if self.process and self.first <= turn <= self.until + 1 and turn not in self.marks:
            # Only sample process CPU at the two boundaries. Missing ticks
            # must not make a two-round interval look like one slow round.
            now = time.monotonic()
            cpu = process_cpu(self.process.pid) if turn in (self.first, self.until + 1) else None
            self.marks[turn] = now, cpu
            if self.hide_hud and turn == self.until + 1:
                self.finish_hud_check()
        return turn

    def finish_hud_check(self) -> None:
        """Player_Stats can advance before the last UI event reaches Automation.log."""
        deadline = time.monotonic() + 3
        remaining, offset = self.until - self.first + 1, 0
        while self.running() and not lab.BROKEN_OFF.is_set() and time.monotonic() < deadline:
            lines, offset = self._records(offset)
            remaining -= lines.count(b"CIVVISLAB wait restored")
            if remaining <= 0 or b"CIVVISLAB wait failed" in lines:
                return
            self.wait(0.1)
        # handoff_report still requires every actual transition.

    def timing(self) -> dict | None:
        marks = self.marks
        if self.launched is None or self.first not in marks or self.until + 1 not in marks:
            return None
        begin, initial = marks[self.first]
        end, total = marks[self.until + 1]
        return {
            "load_wall_s": round(begin - self.launched, 3),
            "load_cpu_s": initial,
            "rounds_wall_s": round(end - begin, 3),
            "rounds_cpu_s": round(total - initial, 3) if None not in (initial, total) else None,
            "round_wall_s": [round(marks[n + 1][0] - marks[n][0], 3) if n in marks and n + 1 in marks else None
                             for n in range(self.first, self.until + 1)],
        }

    def result(self, turn: int) -> str | None:
        return gamelock.operator_halt_description() or super().result(turn, stop_on_defeat=True)

    def board(self, records: Path, human: dict) -> dict:
        """Check the human seat's map against Civ VI's own start and wrap queries."""
        with records.open(encoding="utf-8-sig", errors="replace") as lines:
            readings = {line.strip() for line in lines if line.startswith("CIVVISLAB board ")}
        if len(readings) != 1:
            raise ValueError("missing or inconsistent board readings")
        observed = re.fullmatch(r"CIVVISLAB board (\d+) (\w+) (true|false) (true|false)", readings.pop())
        if not observed:
            raise ValueError("invalid board reading")
        origin, era, wraps, quick = observed.groups()
        first, walled = max(1, int(origin)), wraps == "false"
        if (era != self.start_era or era != human.get("start_era") or (first == 1) != (era == DEFAULT_ERA)
                or (self.fresh and self.first != first) or self.first < first
                or human.get("map") != self.map_script or human.get("size") != self.size
                or human.get("walled", False) is not walled):
            raise ValueError("game did not use the requested board")
        return dict(origin=first, start_era=era, map=self.map_script, walled=walled,
                    quick_turns=quick == "true", **board_rules(human, self.size))

    def report(self) -> dict:
        log = (self.out / "Modding.log").read_text(encoding="utf-8-sig", errors="replace")
        script = self.root / lab.DOCUMENTS / "Mods/CivvisRivals/CivvisSolo.lua"
        if (f"GameplayScripts - Registering {script.resolve()}" not in log
                or "Applying Component - CivvisPlanner (ImportFiles)" not in log):
            raise ValueError("game did not register this profile's staged planner")
        lineup, bonuses = _resolved_setup(self.out)
        with (self.out / "events.jsonl").open(encoding="utf-8") as events:
            controllers = [e for e in map(json.loads, events) if e.get("kind") == "seat"]
        if (len(controllers) != 1 or controllers[0].get("local_player") != 0
                or controllers[0].get("ruleset") != self.ruleset
                or sorted(controllers[0].get("modes") or []) != self.modes
                or (self.fresh and lineup != self.lineup)):
            raise ValueError("game did not use the requested controller, ruleset, game modes or lineup")
        expected = seats(self.size, self.lineup)
        records = self.out / "Automation.log"
        board = self.board(records, controllers[0])
        if self.use_saved_memory:
            check_memory_setting(records)
        result = workshop_game.verify(self.content, records, expected, self.until - self.first + 1)
        if result["first"] != self.first or result["last"] != self.until or not result["reported_applied"]:
            raise ValueError("incomplete fresh game or no applied orders")
        if result.get("live_rules") is not self.live_rules:
            raise ValueError("game did not use the requested tactical profile")
        if (self.lineup == "site" or self.record_assignments()) and self.until > board["origin"]:
            self.draw = draw(records, self.first, self.until, expected, origin=board["origin"],
                             assigned=self.record_assignments())
        report = {**result, "board": board, "ruleset": self.ruleset, "size": self.size, "lineup": self.lineup,
                  "modes": self.modes, "live_rules": self.live_rules, "clock": self.clock, "timing": self.timing()}
        if self.animations:
            report["animations"] = animation_report(records, self.animations, self.vsync)
        if self.no_bonuses:
            if self.fresh and bonuses != "fair4":
                raise ValueError("game did not resolve the no-bonus setting")
            report["no_bonuses"] = workshop_fair.verify(records, SIZES[self.size], self.first, self.until,
                                                        reload=not self.fresh)
        if self.check_handoffs:
            report["handoffs"] = handoff_report(records, expected, self.fresh, rounds=self.until - self.first + 1,
                                                trace=self.trace_mixer, hide_hud=self.hide_hud)
        if self.native:
            # Check the recorded inputs here, independently of the later output comparison.
            from workshop_live_replay import capture
            for seat, stream in capture(records, expected).items():
                check_board(seat, stream, report)
        return report

    def exercise(self) -> dict:
        try:
            end = self.play()
            if end != f"turn {self.until + 1}":
                raise RuntimeError(f"incomplete trial ({end})")
            result = self.report()
        finally:
            self.stop()
        if self.slot:
            result["shared_lab"] = True
        result["tested"] = self.tested
        if self.draw:
            result["draw"] = self.draw
        if self.native:
            import workshop_live_replay
            result["replay"] = workshop_live_replay.verify(self.out / "Automation.log", self.content,
                                                            self.native, self.draw, result)
            if self.tested and native_digest(self.native) != self.tested["native_sha256"]:
                raise ValueError("native worker changed during trial")
        return result


@contextlib.contextmanager
def profile(shared_lab: bool = False):
    old = lab.LAB, lab.SEAT
    # The mixer check opens its own profile inside the trial's. The process has the
    # seat already, and asking for it under a second name would refuse itself.
    nested = (gamelock._holder() or {}).get("pid") == os.getpid()
    with tempfile.TemporaryDirectory(prefix="civvis-trial-") as temp:
        logs = Path(temp).resolve()
        if not shared_lab:
            lab.LAB, lab.SEAT = logs, lab.SEAT if nested else logs.name
        try:
            with contextlib.ExitStack() as stack:
                yield SharedHomes(logs, stack) if shared_lab else None
        finally:
            if not nested:
                lab.leave_seat()
            lab.LAB, lab.SEAT = old


def matched(folder: Path, content: Path, size: str, lineup: str, ruleset: str, rounds: int,
            clock: int = 3, *, shared_lab: bool = False, live_rules: bool = False, modes: Iterable[str] = (),
            map_script: str = DEFAULT_MAP, start_era: str = DEFAULT_ERA, no_bonuses: bool = False,
            animations: str | None = None, vsync: bool = True) -> dict:
    """Start each measurement on the same human turn of the same unmodified game."""
    requested = {"map_size": size, "lineup": lineup, "ruleset": ruleset}
    modes = sorted(set(modes))
    info = folder / "opening.json"
    settings = dict(live_rules=live_rules, modes=modes, map_script=map_script, start_era=start_era,
                    no_bonuses=no_bonuses)
    if not folder.exists():
        with profile(shared_lab) as homes:
            start = Trial(content, size, lineup, ruleset, 3, homes=homes, **settings)
            start.exercise()
            first = start.first + 1
            save = folder / f"AutoSave_{first:04d}.Civ6Save"
            body = (start.root / lab.DOCUMENTS / "Saves/Single/auto" / save.name).read_bytes()
            details = dict(requested, sha256=hashlib.sha256(body).hexdigest(), first=first, **settings)
            if lineup == "site":
                details["draw_sha256"] = hashlib.sha256(start.draw.encode()).hexdigest()
        # Do not merge into an existing folder or replace a player's save.
        folder.mkdir(mode=0o700)
        save.write_bytes(body)
        info.write_text(json.dumps(details, indent=2), encoding="utf-8")
    if folder.is_symlink() or not info.is_file() or info.is_symlink():
        raise ValueError("expected a local trial opening")
    details = json.loads(info.read_text(encoding="utf-8"))
    first = details.get("first", 2) if isinstance(details, dict) else None
    if type(first) is not int or first < 2 or (first == 2) != (start_era == DEFAULT_ERA):
        raise ValueError("different opening or trial settings")
    save = folder / f"AutoSave_{first:04d}.Civ6Save"
    if not save.is_file() or save.is_symlink():
        raise ValueError("expected a local trial opening")
    body = save.read_bytes()
    digest = hashlib.sha256(body).hexdigest()
    if (not body or digest != details.get("sha256")
            or details.get("no_bonuses", False) is not no_bonuses
            or details.get("map_script", DEFAULT_MAP) != map_script
            or details.get("start_era", DEFAULT_ERA) != start_era
            or details.get("live_rules", False) is not live_rules or details.get("modes", []) != modes
            or any(details.get(k) != v for k, v in requested.items())):
        raise ValueError("different opening or trial settings")
    with profile(shared_lab) as homes:
        test = Trial(content, size, lineup, ruleset, first + rounds - 1, first=first, opening=body,
                     clock=clock, homes=homes, animations=animations, vsync=vsync, **settings)
        result = test.exercise()
        if lineup == "site" and hashlib.sha256(test.draw.encode()).hexdigest() != details.get("draw_sha256"):
            raise ValueError("the assignment changed from the saved opening")
        if result["timing"] is None:
            raise ValueError("missing timing boundaries for the saved opening")
        return dict(result, opening_sha256=digest)


def main() -> None:
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("content", type=Path)
    p.add_argument("--turns", type=int, default=6, help="complete rounds, including every expected AI seat")
    mode = p.add_mutually_exclusive_group()
    mode.add_argument("--reload", action="store_true", help="also reload the penultimate round in another home")
    mode.add_argument("--opening", type=Path, help="create or reuse a private second-round save directory")
    p.add_argument("--save-benchmark", type=Path, metavar="NEW_PRIVATE_DIRECTORY",
                   help="save verified planner inputs and replies for local timing with workshop_benchmark.py")
    p.add_argument("--compare-native", type=Path, metavar="CIVVIS_ORDERS",
                   help="compare the packaged Lua and native worker on every CIVVIS seat in a fresh game")
    p.add_argument("--shared-lab", action="store_true",
                   help="allow concurrent lab games in separate locked homes; timings can reflect contention")
    p.add_argument("--clock", type=int, choices=range(1, 5),
                   help="speed of the game's own clock (3); 1 waits as long as a person's game does")
    p.add_argument("--animations", choices=("normal", "fast", "skip"),
                   help="draw the map at --clock 1 as a person's game does, the rivals' marches and battles like this")
    p.add_argument("--vsync", choices=("on", "off"), default="on", help="with --animations: wait for the screen, or not")
    p.add_argument("--ruleset", choices=RULESETS, default=RULESETS[0])
    p.add_argument("--map-size", choices=SIZES, default="MAPSIZE_TINY")
    p.add_argument("--map", choices=lab.civ6_play.OPTIONS["map_type"], default=DEFAULT_MAP,
                   help="map script, e.g. InlandSea.lua for a map with eastern and western edges")
    p.add_argument("--start-era", choices=START_ERAS, default=DEFAULT_ERA,
                   help="e.g. ERA_INFORMATION. Count --turns from the start of that era")
    p.add_argument("--lineup", choices=(*install.AI_FIX_LINEUPS, "split"), default=install.AI_FIX_DEFAULT)
    p.add_argument("--live-rules", action="store_true", help="use competition tactics instead of the site settings")
    p.add_argument("--no-bonuses", action="store_true",
                   help="verify Prince with no bonuses on every CIVVIS rival, including after a reload")
    p.add_argument("--independent-seats", action="store_true",
                   help="private experiment where no rival hears the others' strategy assignments")
    p.add_argument("--last-seen", action="store_true",
                   help="private experiment that keeps plot and rival city details at their last sighting")
    p.add_argument("--game-mode", action="append", default=[], choices=MODES,
                   help="play with this optional game mode (repeat it for several)")
    p.add_argument("--check-handoffs", action="store_true",
                   help="verify HUD, yields and sound in a fresh game, a reload and a replay with animations")
    p.add_argument("--hide-hud", action="store_true",
                   help="check that Hide HUD between turns holds through each round and restores on the human turn")
    args = p.parse_args()
    if args.animations and (args.clock not in (None, 1) or args.check_handoffs or args.compare_native or args.reload):
        p.error("--animations needs --clock 1 and no other check")
    if args.vsync == "off" and not args.animations:
        p.error("--vsync off needs --animations")
    args.clock = args.clock or (1 if args.animations else 3)
    if args.hide_hud and not args.check_handoffs:
        p.error("--hide-hud requires --check-handoffs")
    if args.check_handoffs and (not args.reload or args.opening or args.compare_native):
        p.error("--check-handoffs needs --reload on the unmodified staged mod")
    if sys.platform != "darwin" or not 1 <= args.turns < 500:
        p.error("requires macOS and a trial of 1 to 499 rounds")
    if args.save_benchmark:
        if not args.compare_native:
            p.error("--save-benchmark requires --compare-native")
        if args.save_benchmark.exists() or args.save_benchmark.is_symlink():
            p.error("--save-benchmark requires a new private directory")
    if args.compare_native:
        if args.lineup not in {"site", *ASSIGNED_LINEUPS, *solo.planner_lanes()} or args.turns < 2 or args.opening:
            p.error("a recorded comparison requires a fresh game with a supported lineup and at least two rounds")
        if not args.compare_native.is_file() or not shutil.which("lua5.1"):
            p.error("a recorded comparison requires a native worker and lua5.1")
    if args.independent_seats and not (args.no_bonuses and args.compare_native):
        p.error("--independent-seats requires --compare-native and --no-bonuses")
    if args.last_seen and not (args.no_bonuses and args.compare_native):
        p.error("--last-seen requires --compare-native and --no-bonuses")
    if args.no_bonuses and (args.turns < 2 or args.lineup == "split"):
        p.error("--no-bonuses requires all CIVVIS rivals and at least two rounds")
    if args.opening and args.turns >= 499:
        p.error("a saved opening allows at most 498 rounds")
    if args.reload and args.turns < 3:
        p.error("reloading requires at least three rounds")

    def halt(*_):
        raise KeyboardInterrupt

    signal.signal(signal.SIGTERM, halt)
    verify(args.content)
    settings = dict(clock=args.clock, live_rules=args.live_rules, modes=args.game_mode,
                    map_script=args.map, start_era=args.start_era, no_bonuses=args.no_bonuses,
                    animations=args.animations, vsync=args.vsync == "on")
    if args.opening:
        result = matched(args.opening, args.content, args.map_size, args.lineup, args.ruleset, args.turns,
                         shared_lab=args.shared_lab, **settings)
        print(json.dumps(result, indent=2))
        return
    settings["independent_seats"] = args.independent_seats
    settings["last_seen"] = args.last_seen
    settings["hide_hud"] = args.hide_hud
    with profile(args.shared_lab) as homes:
        trial = Trial(args.content, args.map_size, args.lineup, args.ruleset, args.turns,
                      native=args.compare_native, homes=homes, **settings)
        trial.check_handoffs = args.check_handoffs
        report = trial.exercise()
        if args.reload:
            resumed = Trial(args.content, args.map_size, args.lineup, args.ruleset, trial.until,
                            first=trial.until - 1, native=args.compare_native, homes=homes, **settings)
            resumed.check_handoffs = args.check_handoffs
            report["resume"] = resumed.exercise()
            if report["resume"]["board"] != report["board"]:
                raise ValueError("the board changed across a reload")
            if trial.draw != resumed.draw:
                raise ValueError("the assignment changed across a reload")
        if args.check_handoffs:
            with profile(args.shared_lab) as probe_homes:
                # Replay all requested rounds in the same era. Two turns
                # in the Ancient Era miss most visible moves and combat.
                probe = Trial(args.content, args.map_size, args.lineup, args.ruleset, args.turns,
                              homes=probe_homes, **settings)
                probe.check_handoffs = probe.trace_mixer = True
                report["mixer"] = probe.exercise()
        if args.save_benchmark:
            from workshop_benchmark import save_trial
            folder = args.save_benchmark
            folder.mkdir(mode=0o700)
            save_trial(trial.out / "Automation.log", report, folder / "game.jsonl.gz")
            if args.reload:
                save_trial(resumed.out / "Automation.log", report["resume"], folder / "resume.jsonl.gz")
        print(json.dumps(report, indent=2))


if __name__ == "__main__":
    main()
