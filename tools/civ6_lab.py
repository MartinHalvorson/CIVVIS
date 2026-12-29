#!/usr/bin/env python3
"""Many computer-only Civilization VI games at once, to test CIVVIS AI fix on a Mac.

`civ6_ai_fix_bench.py` plays one game at a time in the user's own home and clicks
through the menu. This plays six or eight side by side, 100 to 150 games an hour on
an 18-core Mac, without a click and without a window on the screen, and it can play
two versions of the mod from the same saved start.

    python3 tools/civ6_lab.py arm main --ref origin/main     # a build of the mod under a name
    python3 tools/civ6_lab.py arm walls ~/walls/rivals       # one from a `rivals` folder with a change
    python3 tools/civ6_lab.py run jobs.txt --parallel 6      # play a list
    python3 tools/civ6_lab_read.py main walls                # compare them

A job is a line of the list, taken from the top:

    SAVE ARM UNTIL OUT [SEATS]            d1_t4 walls 110 d1mix/walls 1,3,5
    +NAME ARM [KEY=VALUE ...]             +d1 main             (a new map, saved on turn 4 as d1_t4)
                                          +e1 walls UNTIL=110 AT=1,3,5 REST=main OUT=e1a/walls

`SEATS`, or `AT` for a new map, are the computer seats that play the arm, all five
without it. The others keep the original AI, or with `REST` they play that arm: two
builds in one game. `-` as the arm is the original AI in every seat. The name of a new
map is its seed too: the same name with the same setup gives the same map and the same
opponents. It takes any value of the setup, such as `GameSpeed=GAMESPEED_STANDARD`,
`GAMEMODE_SECRETSOCIETIES=true` or `VICTORY_TECHNOLOGY=false`, and with `UNTIL=110` it
is played to that turn instead of being saved. A line `stop` ends the run after the
games that are on. A list can grow while it is played: append before it runs out.

How it works, and the rules it keeps, are in docs/CIV6_LAB.md. In short: every game
gets a home of its own (`HOME` and `CFFIXED_USER_HOME`) under `~/civvis-civ6-lab`,
and the program is the installed game itself, unchanged. Nothing is written into the
game or into the user's own Civilization VI folder. No game starts while a
Civilization VI is open that is not one of these, or while another harness holds the
lock they all share (`civ6_control/gamelock.py`). This run holds it while it plays.
"""

from __future__ import annotations

import argparse
import json
import os
import plistlib
import re
import shutil
import signal
import subprocess
import sys
import tempfile
import threading
import time
import zlib
from pathlib import Path

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

import civ6_env as env  # noqa: E402
import civ6_play  # noqa: E402
from civ6_control import gamelock, install, rivals  # noqa: E402

LAB = Path(os.environ.get("CIVVIS_CIV6_LAB") or Path.home() / "civvis-civ6-lab")
SUPPORT = "Library/Application Support"
CIV = "Sid Meier's Civilization VI"
OPTIONS = f"{SUPPORT}/{CIV}/Firaxis Games/{CIV}"
DOCUMENTS = f"{SUPPORT}/{CIV}/{CIV}"
#: The name of the copied save in every home.
SAVE = "civvis-lab"
#: Games that may load their map at the same time, for 35 to 50 seconds each.
LOADING = 3
#: Percent of the processors that must be idle before a game starts, so that everything on the
#: Mac together stays under 90%. The user may be working on it. A game takes more of them late than
#: early, and on a full Mac every game costs up to twice as much processor time.
ROOM = 25.0
TURN_LIMIT_S = 180
#: Set when the run is broken off: no other game starts.
BROKEN_OFF = threading.Event()
#: The lab's name in the lock that all harnesses share. Several runs of the lab play side by side.
SEAT = "civ6-lab"

#: Nobody watches these games: no sound, small windows, nothing drawn but the interface.
#: One engine thread and a pause of 5 ms between frames: the engine's helper threads mostly wait by
#: spinning, and without a pause the game draws as fast as it can. The moves stay the same. A pause of
#: 10 ms makes a turn take longer, for the game goes on with a turn only from frame to frame.
APP_OPTIONS = {"RenderWidth": 1280, "RenderHeight": 800, "FullScreen": 0, "EnableAudio": 0, "PlayIntroVideo": 0,
               "MaxJobThreads": 1, "TickIntervalInMS": 5, "LoadGameTickIntervalInMS": 0, "InactiveTickIntervalInMS": 5,
               "ThrottleWhileInactive": 0, "EnableBugCollection": 0, "EnableDumpCollection": 0,
               "SuppressInfoPopups": 1, "EnableTuner": 0}
GRAPHICS_OPTIONS = {"VSync": 0, "EnableShadows": 0, "EnableCloudShadows": 0, "EnableBloom": 0,
                    "EnableDynamicLighting": 0, "EnableAO": 0, "MSAA": 1, "UIOnlyRendering": 1}
USER_OPTIONS = {"AutoSaveKeepCount": 5, "QuickMovement": 1, "QuickCombat": 1, "PlayVignettes": 0, "NetMessageLogs": 0}

#: Appended to the main menu's own script, in a scratch home only. `Network.LoadGame` as in
#: Automation_StandardTests.lua "LoadGame", hosting as in its "PlayGame".
#: Start both additions with a statement. On Windows My2K ends in a call
#: without a semicolon, so another "(" can be parsed as a second call.
MENU = r"""

-- Added by tools/civ6_lab.py, in a scratch home only: load the save, or host the game, this home is for.
do
	local cfg = %s
	local function say(text)
		pcall(function() Automation.Log("CIVVISLAB " .. text .. "\n"); Automation.Log("CIVVISLAB .\n"); end);
	end
	local function load()
		local file = { Location = SaveLocations.LOCAL_STORAGE, Type = SaveTypes.SINGLE_PLAYER,
			IsAutosave = false, IsQuicksave = false, Directory = SaveDirectories.DEFAULT, Name = cfg.Save };
		return Network.LoadGame(file, ServerType.SERVER_TYPE_NONE);
	end
	local function mapDefaults()
		-- Leave stock benchmarks and fully specified team games alone. These
		-- four are the base game's global map options. A map mod can add
		-- others that SetToDefaults leaves nil, even on Continents.
		if cfg.Teams or not BuildHeadlessGameSetup or GameConfiguration.IsHotseat() then return; end
		local options = DB.ConfigurationQuery([[
			SELECT ConfigurationId FROM Parameters
			WHERE ConfigurationGroup='Map' AND GroupId='MapOptions' AND Key1 IS NULL
			AND SupportsSinglePlayer=1 AND DefaultValue IS NOT NULL
			AND ConfigurationId NOT IN ('MAP_SCRIPT','MAP_SIZE','resources','start')
		]]);
		for _, row in ipairs(options or {}) do
			local key = row.ConfigurationId;
			if MapConfiguration.GetValue(key) == nil and (cfg.MapValues or {})[key] == nil then
				-- MainMenu.lua:OnStateTransition (Play Now) resolves types,
				-- dependencies and defaults. Apply explicit lab settings last.
				BuildHeadlessGameSetup();
				RebuildPlayerParameters(true);
				GameSetup_RefreshParameters();
				ReleasePlayerParameters();
				HideGameSetup();
				return;
			end
		end
	end
	local function host()
		GameConfiguration.SetToDefaults();
		GameConfiguration.SetValue("RULESET", nil);
		GameConfiguration.SetRuleSet(cfg.RuleSet);
		MapConfiguration.SetScript(cfg.MapScript);
		MapConfiguration.SetMapSize(cfg.MapSize);
		mapDefaults();
		local size = GameInfo.Maps[MapConfiguration.GetMapSize()];
		local players = size and size.DefaultPlayers;
		if not players then
			-- Modded sizes can exist only in the front-end configuration
			-- until the game loads. GameSetupLogic.lua:MapSize_ValueChanged.
			local rows = DB.ConfigurationQuery("SELECT DefaultPlayers FROM MapSizes WHERE Domain=? AND MapSizeType=?",
				"StandardMapSizes", cfg.MapSize);
			players = rows and rows[1] and rows[1].DefaultPlayers;
			if not players then say("start failed=MAP_SIZE"); return; end
		end
		MapConfiguration.SetMaxMajorPlayers(players);
		GameConfiguration.SetParticipatingPlayerCount(players + GameConfiguration.GetHiddenPlayerCount());
		GameConfiguration.SetHandicapType(cfg.Difficulty);
		GameConfiguration.SetGameSpeedType(cfg.GameSpeed);
		if cfg.StartEra then GameConfiguration.SetStartEra(cfg.StartEra); end
		if cfg.MapSeed then MapConfiguration.SetValue("RANDOM_SEED", cfg.MapSeed); end
		if cfg.GameSeed then GameConfiguration.SetValue("GAME_SYNC_RANDOM_SEED", cfg.GameSeed); end
		if cfg.MaxTurns then
			GameConfiguration.SetMaxTurns(cfg.MaxTurns);
			GameConfiguration.SetTurnLimitType(TurnLimitTypes.CUSTOM);
		end
		for key, value in pairs(cfg.GameValues or {}) do GameConfiguration.SetValue(key, value); end
		for key, value in pairs(cfg.MapValues or {}) do MapConfiguration.SetValue(key, value); end
		if cfg.Teams then
			GameConfiguration.SetValue("GAME_TURN_LIMIT", DB.MakeHash("TURNLIMIT_GAMESPEED"));
			GameConfiguration.SetValue("TURN_PHASE_TYPE", DB.MakeHash("TURNPHASE_SIMULTANEOUS"));
			-- StagingRoom.lua OnTeamPull uses the player configuration's SetTeam.
			for slot, team in ipairs(cfg.Teams) do PlayerConfigurations[slot - 1]:SetTeam(team); end
		end
		if cfg.PracticeMap then
			-- Match PlayerSetupLogic.lua:57-87 and the three player fields from
			-- SetupParameters.xml:53. Conditional DLC reads these before GameCore
			-- resolves the player. A bare leader type can lose the entire seat.
			local domain = "Players:Expansion2_Players";
			local names, choices = {}, {};
			local sql = "SELECT LeaderType, LeaderName FROM Players WHERE Domain=? AND HumanPlayable=1 ORDER BY LeaderType";
			for _, row in ipairs(DB.ConfigurationQuery(sql, domain)) do
				names[row.LeaderType] = row.LeaderName;
				choices[#choices+1] = domain .. "::" .. row.LeaderType;
			end
			local values = table.concat(choices, ",");
			for slot = 1, #cfg.Teams do
				local seat = PlayerConfigurations[slot - 1];
				if cfg.DraftLeaders then
					local leader = cfg.DraftLeaders[slot];
					assert(names[leader], "missing draft leader " .. leader);
					seat:SetLeaderName(names[leader]);
					seat:SetLeaderTypeName(leader);
				end
				seat:SetValue("LEADER_DOMAIN", domain);
				seat:SetValue("LEADER_VALUES", values);
				seat:SetValue("LEADER_VALUE_DOMAIN", domain);
			end
		elseif cfg.Leader and cfg.CivvisDecides then
			-- Before hosting, GetHumanPlayerIDs can be empty. Single Player's local
			-- configuration is slot zero (Base/Assets/UI/FrontEnd/TutorialSetup.lua:136-140).
			PlayerConfigurations[0]:SetLeaderTypeName(cfg.Leader);
		elseif cfg.Leader then
			for _, id in ipairs(GameConfiguration.GetHumanPlayerIDs()) do
				PlayerConfigurations[id]:SetLeaderTypeName(cfg.Leader);
			end
		end
		return Network.HostGame(ServerType.SERVER_TYPE_NONE);
	end
	-- The count lives on the engine's side: this script starts over whenever the front end does.
	local shipped, waited, here = OnShow, 0, 0;
	say("menu script loaded");
	ContextPtr:SetShowHandler(function(...)
		local tried, fault = here, nil;
		pcall(function() tried = Automation.GetLocalParameter("CivvisLabTries", here); end);
		pcall(function() fault = Modding.GetLastLoadError(); end);
		say("menu tries=" .. tostring(tried) .. " error=" .. tostring(fault));
		-- MainMenu.lua:OnShow would post the launch error to an unattended
		-- window. Record the same reason and let the lab end this game.
		if fault and fault ~= 0 then
			local reason = tostring(fault);
			for _, key in ipairs({"MOD_CONTENT", "MOD_CONFIG", "MOD_OWNERSHIP", "SCRIPT_PROCESSING",
				"UNKNOWN_VERSION", "CHALLENGE_FAILURE"}) do
				if fault == DB.MakeHash(key) then reason = key; break; end
			end
			say("start failed=" .. reason);
			return;
		end
		shipped(...);
		if tried >= 2 then return; end
		ContextPtr:SetUpdate(function(delta)
			waited = waited + delta;
			if waited < 1 then return; end
			ContextPtr:ClearUpdate();
			here = tried + 1;
			pcall(function() Automation.SetLocalParameter("CivvisLabTries", tried + 1); end);
			local ok, answer = pcall(cfg.Save and load or host);
			say((cfg.Save and "load" or "host") .. " ok=" .. tostring(ok) .. " answer=" .. tostring(answer));
			if not ok then say("start failed=" .. (cfg.Save and "LOAD_LUA" or "HOST_LUA")); end
		end);
	end);
end
"""

#: With the 2K login unreachable its notice ("Connection Issue ... OK") stands before the main menu,
#: which does not show until it is gone. This acknowledges that one notice with the shipped function
#: of its own OK button, as `civ6_play.dismiss_connection_issue` does with a click. A legal text or a
#: login page stays where it is: those are the user's to answer.
NOTICE = r"""

-- Added by tools/civ6_lab.py, in a scratch home only: acknowledge the "Connection Issue" notice.
do
	local shipped = CreateMessageDialog;
	function CreateMessageDialog()
		shipped();
		local data, text = m_currentDialogData, "TXT_KEY_MY2K_ADDITION_FIRAXIS_LIVE_NOT_CONNECTED";
		if not data or data.message ~= text and data.message ~= Locale.Lookup(text) then return; end
		local waited, press = 0, m_cancelFunction;
		ContextPtr:SetUpdate(function(delta)
			waited = waited + delta;
			if waited < 0.5 then return; end
			ContextPtr:ClearUpdate();
			if press and m_currentDialogData == data then press(); end
		end);
	end
end
"""


def program() -> Path:
    return env.install_dir() / "Civ6.app/Contents/MacOS/Civ6_Exe_Child"


def assets() -> Path:
    return env.install_dir() / "Civ6.app/Contents/Assets"


def set_options(path: Path, wanted: dict) -> list[str]:
    """Set `KEY VALUE` lines of one of the game's option files. Returns the keys it does not have."""
    text, missing = path.read_text(errors="replace"), []
    for key, value in wanted.items():
        text, count = re.subn(rf"(?m)^({re.escape(key)})[ \t]+\S*[ \t]*$", rf"\g<1> {value}", text, count=1)
        if not count:
            missing.append(key)
    path.write_text(text)
    return missing


def installed_version(app: Path) -> str:
    text = (app / "Contents/AspyrAssets/global/String/App.json").read_text(errors="replace")
    found = [re.search(rf'"App\.{name}"\s*:\s*"([^"]+)"', text) for name in ("WinProductVersion", "WinProductVersionStr")]
    return " ".join(match.group(1) for match in found if match)


def accepted_version(options: str) -> str | None:
    """The version whose copyright notice the user accepted in their own game, as the game keeps it."""
    found = re.search(r"(?m)^CopyrightAccept[ \t]+(.+?)[ \t]*$", options)
    return found.group(1) if found else None


def require_notice(options: Path) -> None:
    """Only the user accepts the game's copyright notice (docs/CIV6_COMPUTER_CONTROL.md). Their record comes
    along in the copy of their options; it is never written here."""
    accepted = accepted_version((options / "UserOptions.txt").read_text(errors="replace"))
    installed = installed_version(env.install_dir() / "Civ6.app")
    if accepted != installed:
        raise SystemExit("open Civilization VI once and answer its copyright notice: "
                         f"{accepted or 'nothing'} is accepted, {installed} is installed")


def open_games() -> dict[int, int | None]:
    """Every open Civilization VI: its process, and which home of this lab it was started with, if any."""
    found = {}
    for pid in env.game_pids():
        told = subprocess.run(["ps", "-Ewwo", "command=", "-p", str(pid)], capture_output=True, text=True, check=False).stdout
        home = re.search(re.escape(f"CFFIXED_USER_HOME={LAB}/homes/") + r"(\d+)\b", told)
        found[pid] = int(home.group(1)) if home else None
    return found


def hold_seat() -> str | None:
    """Take the lock that all harnesses share, or keep it. Without it one could start in the seconds
    between two of these games, or put its mod into the app while they play. Returns who has it, if not the lab."""
    if gamelock.acquire(SEAT) or (gamelock._holder() or {}).get("tag") == SEAT:
        return None
    return gamelock.operator_halt_description() or gamelock.foreign_run(SEAT) or f"the seat is {gamelock.describe()}"


def leave_seat() -> None:
    """Give the lock back, if it is this run's."""
    if (gamelock._holder() or {}).get("pid") == os.getpid():
        gamelock.release()


def seat_taken() -> str | None:
    """Why no game may start: a Civ VI of the user's or of another harness, a mod another harness has
    put into the app for its own game, or its lock. When there is no reason, the lock is the lab's."""
    homes = open_games()
    others = sorted(pid for pid, home in homes.items() if home is None)
    left = sorted(folder.name for folder in (assets() / "DLC").glob("[Cc]ivvis*"))
    if not others and not left:
        return hold_seat()
    if len(others) == len(homes):
        leave_seat()  # A run that only waits must not keep the user's own Hot Seat game from starting.
    return (f"another Civilization VI is open ({', '.join(map(str, others))})" if others
            else f"a harness has its mods in the app ({', '.join(left)})")


def claim_home(number: int):
    """An open, locked file: this run has the home to itself. None when another run has it. Ends a game that
    was left over in it by a run that was killed."""
    # Offline Workshop checks also import this module on Windows. Require
    # POSIX locks at each entry point, before creating or changing files.
    import fcntl

    (LAB / "homes" / str(number)).mkdir(parents=True, exist_ok=True)
    file = open(LAB / "homes" / str(number) / "lock", "w")  # noqa: SIM115 - held as long as the run plays
    try:
        fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
    except OSError:
        file.close()
        return None
    for pid, home in open_games().items():
        if home == number:
            os.kill(pid, signal.SIGKILL)
    return file


def make_home(number: int, *, save_every_turn: bool = False, ai_logs: bool = False) -> Path:
    """A home that differs from the user's own only in what a test game needs."""
    user, root = Path.home(), LAB / "homes" / str(number)
    options, documents = root / OPTIONS, root / DOCUMENTS
    for folder in (options, documents / "Mods", documents / "Saves/Single", documents / "ModUserData",
                   root / "Library/Preferences", root / "Library/Caches", root / "Library/Logs"):
        folder.mkdir(parents=True, exist_ok=True)
    steam = root / SUPPORT / "Steam"
    if not steam.is_symlink():
        steam.symlink_to(user / SUPPORT / "Steam")
    for name in ("AppOptions.txt", "GraphicsOptions.txt", "UserOptions.txt", "InputSettings.json", "SoundOpts.txt"):
        if (user / OPTIONS / name).exists():
            shutil.copy2(user / OPTIONS / name, options / name)
    require_notice(options)
    aspyr = user / SUPPORT / CIV / "Aspyr"
    if aspyr.is_dir():
        shutil.copytree(aspyr, root / SUPPORT / CIV / "Aspyr", dirs_exist_ok=True)
    set_options(options / "AppOptions.txt", APP_OPTIONS)
    set_options(options / "GraphicsOptions.txt", GRAPHICS_OPTIONS)
    set_options(options / "UserOptions.txt", {**USER_OPTIONS, "AutoSaveFrequency": 1 if save_every_turn else 100,
                                             "AI_MasterLogging": int(ai_logs)})
    (root / "Library/Preferences/com.aspyr.civ6.steam.plist").write_bytes(
        plistlib.dumps({"DisplayFullScreen": 0, "NSAppSleepDisabled": True}))
    return root


def build_arm(name: str, source: Path | None = None, ref: str | None = None) -> str:
    """Build a version of the mod under `name`, from a `rivals` folder or from a commit. Returns its build id."""
    if not re.fullmatch(r"[\w.]+", name):
        raise SystemExit("an arm's name is letters, digits, dots and underscores")
    with tempfile.TemporaryDirectory() as folder:
        stage = Path(folder)
        wanted = ("tools/civ6_control", "tools/civ6_env.py", "tools/_common.py", "data")
        if ref:
            packed = subprocess.run(["git", "archive", ref, *wanted], cwd=HERE.parent, capture_output=True, check=True).stdout
            subprocess.run(["tar", "-x", "-C", str(stage)], input=packed, check=True)
        else:
            for part in wanted:
                (stage / part).parent.mkdir(parents=True, exist_ok=True)
                subprocess.run(["cp", "-cR", str(HERE.parent / part), str(stage / part)], check=True)
        rivals = stage / "tools/civ6_control/rivals"
        if source:
            shutil.rmtree(rivals)
            shutil.copytree(source, rivals, ignore=shutil.ignore_patterns("__pycache__"))
        script = ("import json, sys; sys.path.insert(0, 'tools'); from civ6_control import rivals; "
                  "print(json.dumps([rivals.trial_files(), rivals.build_id(rivals.files())]))")
        done = subprocess.run([sys.executable, "-c", script], cwd=stage, capture_output=True, text=True, check=False)
        if done.returncode:
            raise SystemExit(f"{name} does not build:\n{done.stderr[-2000:]}")
        files, build = json.loads(done.stdout)
    target = LAB / "arms" / name
    shutil.rmtree(target, ignore_errors=True)
    target.mkdir(parents=True)
    for file, text in files.items():
        (target / file).write_bytes(text.encode())
    (LAB / "arms" / f"{name}.build").write_text(build + "\n")
    return build


#: What a trial build calls itself (`rivals.trial_files`), and what the second build of a game is called instead.
SECOND = (("CIVTRY_", "CIVTWO_"), ("CivvisTrial", "CivvisSecond"), ("CivvisAiFixTrial", "CivvisAiFixSecond"),
          (rivals.TRIAL_ID, "7d0f4a86-31c5-4b7e-9a55-6f0c2e8b14d3"), ("(trial build)", "(second build)"))


def second_build(files: dict[str, str], seats: list[int]) -> dict[str, str]:
    """An arm under names of its own, for a game that has another arm in it. The control mod tells only the
    first one which seats it has, so this one carries its list in its scripts."""
    told, asked = "ExposedMembers and ExposedMembers.CivvisAiFixSecondOnly", 0
    renamed = {}
    for name, text in files.items():
        for old, new in SECOND:
            name, text = name.replace(old, new), text.replace(old, new)
        asked += text.count(told)
        renamed[name] = text.replace(told, f'",{",".join(map(str, seats))},"')
    if asked != 2:
        raise RuntimeError(f"{asked} scripts of the second build ask for their seats, not two")
    return renamed


def game_config(root: Path, arm: str | None, seats: str, setup: dict) -> dict:
    """The control mod's settings, as `civ6_play.py --firaxis-self-play` makes them."""
    given = ["--firaxis-self-play", "--firaxis-self-play-observe", "none"]
    if arm:
        given += ["--ai-fix-seats", seats, "--ai-fix-trial", "--ai-fix-lineup", "mixed"]
    args = civ6_play.build_parser().parse_args(given)
    args.tag = f"lab{root.name}-{time.strftime('%Y%m%dT%H%M%S')}"
    config = civ6_play.build_config(args)
    # Nobody reads the pop-ups.
    config.update(AnnouncementSeconds=0.05, EraAnnouncementSeconds=0.05, DebugTimeScale=3.0, MaxTurns=250,
                  OrdersDb=str(root / "orders.sqlite"), Difficulty="DIFFICULTY_DEITY")
    for part in ("GameValues", "GameModes"):
        config[part] = {**(config.get(part) or {}), **setup.get(part, {})}
    config.update({key: value for key, value in setup.items() if key not in ("GameValues", "GameModes")})
    return config


def install_mods(root: Path, arm: str | None, config: dict, front: dict, seats: str = "", rest: str = "",
                 *, menu_source: Path | None = None) -> None:
    """The control mod, with the lab's menu scripts, and the arm or two arms, in this home's own Mods folder."""
    mods = root / DOCUMENTS / "Mods"
    for old in mods.iterdir():
        shutil.rmtree(old)
    control = mods / "CivvisControl"
    install._write_mod(control, config)  # noqa: SLF001 - what `install` writes into the app, written here instead
    menu = (menu_source or assets() / "Base/Assets/UI/FrontEnd/MainMenu.lua").read_text(encoding="utf-8-sig")
    notice = (assets() / "Base/Assets/UI/FiraxisLive/My2K.lua").read_text(encoding="utf-8")
    if "function CreateMessageDialog()" not in notice or "m_cancelFunction" not in notice:
        raise RuntimeError("My2K.lua is not the script the lab's lines were written against")
    (control / "MainMenu.lua").write_text(menu + MENU % install.lua_value(front), encoding="utf-8")
    (control / "My2K.lua").write_text(notice + NOTICE, encoding="utf-8")
    info = control / "CivvisControl.modinfo"
    info.write_text(menu_modinfo(info.read_text(encoding="utf-8"), order=10001 if menu_source else 9999),
                    encoding="utf-8")
    if arm:
        shutil.copytree(LAB / "arms" / arm, mods / "CivvisRival_CivvisAiFixTrial")
    if arm and rest:
        files = {path.name: path.read_bytes().decode() for path in (LAB / "arms" / rest).iterdir()}
        target = mods / "CivvisRival_CivvisAiFixSecond"
        target.mkdir()
        for name, text in second_build(files, sorted({1, 2, 3, 4, 5} - {int(seat) for seat in seats.split(",")})).items():
            (target / name).write_bytes(text.encode())


def menu_modinfo(text: str, *, order: int = 9999) -> str:
    """The control mod's manifest with the lab's two menu scripts in place of its own front-end actions."""
    action = (f'\t<FrontEndActions>\n\t\t<ImportFiles id="CivvisLabMenu"><Properties><LoadOrder>{order}</LoadOrder></Properties>'
              "<File>MainMenu.lua</File><File>My2K.lua</File></ImportFiles>\n\t</FrontEndActions>\n")
    text, count = re.subn(r"\t<FrontEndActions>.*?</FrontEndActions>\n", lambda _: action, text, count=1, flags=re.S)
    if not count or "\t</Files>" not in text:
        raise RuntimeError("the control mod's manifest has no FrontEndActions or no Files")
    return text.replace("\t</Files>", "\t\t<File>MainMenu.lua</File>\n\t\t<File>My2K.lua</File>\n\t</Files>", 1)


def idle_percent() -> float:
    """Percent of the processors with nothing to do, over three seconds."""
    done = subprocess.run(["/usr/bin/top", "-l", "2", "-n", "0", "-s", "3"], capture_output=True, text=True, check=False)
    seen = re.findall(r"([\d.]+)% idle", done.stdout)
    return float(seen[-1]) if seen else 100.0


def loading_place():
    """An open, locked file: one of the LOADING places for a game that loads its map. Closing it frees the place."""
    import fcntl

    (LAB / "locks").mkdir(parents=True, exist_ok=True)
    while not BROKEN_OFF.is_set():
        for number in range(LOADING):
            file = open(LAB / "locks" / f"loading-{number}", "w")  # noqa: SIM115 - held until the first turn
            try:
                fcntl.flock(file, fcntl.LOCK_EX | fcntl.LOCK_NB)
                return file
            except OSError:
                file.close()
        time.sleep(0.5)
    return open(os.devnull)  # noqa: SIM115 - no game starts any more


class Game:
    """One game in one home, from its mods to its logs in `out`."""

    menu_source: Path | None = None

    def __init__(self, number: int, out: Path, arm: str | None, until: int, *, save: str | None = None,
                 setup: dict | None = None, seats: str = "1,2,3,4,5", rest: str = "", start: str | None = None,
                 keep: str | None = None, ai_logs: bool = False):
        self.number, self.out, self.arm, self.until, self.save = number, Path(out), arm, until, save
        self.label = arm or "original AI"
        self.start = save or start
        self.setup, self.seats, self.rest, self.keep, self.ai_logs = setup or {}, seats, rest, keep, ai_logs
        self.root = LAB / "homes" / str(number)
        self.logs = self.root / OPTIONS / "Logs"
        self.limit_s = 600 + 10 * until
        self.process, self.read_to, self.menu_read_to = None, 0, 0

    def say(self, text: str) -> None:
        name = self.start or self.out.name
        print(f"{time.strftime('%H:%M:%S')} [{self.number}] {name} {self.label}: {text}", flush=True)

    def controller_config(self) -> dict:
        return game_config(self.root, self.arm, self.seats, self.setup)

    def prepare(self) -> None:
        told = None
        while reason := seat_taken():
            if reason != told:
                self.say(f"waiting: {reason}")
                told = reason
            if BROKEN_OFF.wait(5):
                return
        make_home(self.number, save_every_turn=bool(self.keep), ai_logs=self.ai_logs)
        shutil.rmtree(self.logs, ignore_errors=True)
        saves = self.root / DOCUMENTS / "Saves/Single"
        for old in saves.glob("*.Civ6Save"):
            old.unlink()
        shutil.rmtree(saves / "auto", ignore_errors=True)
        config = self.controller_config()
        if self.save:
            shutil.copy2(LAB / "saves" / f"{self.save}.Civ6Save", saves / f"{SAVE}.Civ6Save")
            front = {"Save": SAVE}
        else:
            front = {key: config[key] for key in ("RuleSet", "MapScript", "MapSize", "Difficulty", "GameSpeed", "MapSeed",
                                                  "GameSeed", "MaxTurns", "GameValues", "MapValues", "Teams", "StartEra",
                                                  "Leader", "CivvisDecides", "DraftLeaders", "PracticeMap")
                     if config.get(key) is not None}
        install_mods(self.root, self.arm, config, front, self.seats, self.rest, menu_source=self.menu_source)
        (self.root / OPTIONS / "Mods.sqlite").unlink(missing_ok=True)

    def running(self) -> bool:
        return self.process is not None and self.process.poll() is None

    def turn(self) -> int:
        """The last turn in the game's own statistics, -1 before the first."""
        try:
            with open(self.logs / "Player_Stats.csv", "rb") as file:
                file.seek(max(0, os.fstat(file.fileno()).st_size - 400))
                return int(file.read().decode(errors="replace").strip().splitlines()[-1].split(",")[0])
        except (OSError, ValueError, IndexError):
            return -1

    def _records(self, offset: int) -> tuple[bytes, int]:
        """Leave an incomplete record for the next poll."""
        try:
            with (self.logs / "Automation.log").open("rb") as log:
                log.seek(offset)
                fresh = log.read()
        except OSError:
            return b"", offset
        whole = fresh.rfind(b"\n") + 1
        return fresh[:whole], offset + whole

    def start_error(self) -> str | None:
        """Check menu records without consuming the game or relay's events."""
        lines, self.menu_read_to = self._records(self.menu_read_to)
        match = re.search(rb"(?m)^CIVVISLAB start failed=([A-Z_]+|-?\d+)\r?$", lines)
        return match[1].decode("ascii") if match else None

    def result(self, turn: int, *, stop_on_defeat: bool = False) -> str | None:
        """An autoplay observer can keep watching after its first seat loses."""
        lines, self.read_to = self._records(self.read_to)
        if re.search(rb'"kind"\s*:\s*"victory"', lines):
            return f"won on turn {turn}"
        if stop_on_defeat and b'"defeat"' in lines:
            # PlayerDefeat fires for every seat. Only the loss of seat zero
            # ends this game, often before the next Player_Stats update.
            for match in re.finditer(rb'(?m)^CIVVISJSON (\{.*"defeat".*)$', lines):
                try:
                    event = json.loads(match[1])
                except (ValueError, RecursionError):
                    continue
                if (event.get("ctx") == "agent" and event.get("kind") == "defeat" and event.get("ours") is True
                        and all(type(event.get(key)) is int and event[key] == 0 for key in ("player", "local_player"))
                        and type(event.get("turn")) is int and event["turn"] >= 0):
                    return f"defeated on turn {event['turn']}"
        return None

    def wait(self, seconds: float) -> None:
        """Time between checks. A game with a decision worker relays boards here."""
        time.sleep(seconds)

    def play(self) -> str:
        self.prepare()
        if BROKEN_OFF.is_set():
            return "broken off"
        place = loading_place()
        try:
            while not BROKEN_OFF.is_set():
                idle = idle_percent()
                # Loading slots and CPU time can take minutes. Even the idle
                # sample takes three seconds. A person can start Civ VI in
                # the meantime, including while the lab owns the lock.
                if BROKEN_OFF.is_set() or gamelock.operator_halt_description():
                    return "broken off"
                reason = seat_taken()
                if not reason and idle >= ROOM:
                    return self._play(place)
                self.say(f"waiting: {reason}" if reason else f"waiting: {idle:.0f}% of the processors are idle")
                BROKEN_OFF.wait(8)
            return "broken off"
        finally:
            place.close()

    def launch_command(self) -> list[str]:
        """A release trial can restrict this process's view of older installed mods."""
        return [str(program())]

    def _play(self, place) -> str:
        # SDL then neither takes the focus nor shows a Dock icon: the user is working on this Mac.
        environ = dict(os.environ, HOME=str(self.root), CFFIXED_USER_HOME=str(self.root), SteamAppId="289070",
                       SteamGameId="289070", SDL_MAC_BACKGROUND_APP="1")
        self.out.mkdir(parents=True, exist_ok=True)
        if BROKEN_OFF.is_set():
            return "broken off"
        started = moved = time.monotonic()
        with open(self.out / "game.out", "w") as sink:
            # No lower priority: under `taskpolicy -c utility` a turn takes three times as long, even
            # with half the processors idle. ROOM keeps the Mac usable instead.
            self.process = subprocess.Popen(self.launch_command(), cwd=program().parent, env=environ, stdout=sink,
                                            stderr=subprocess.STDOUT, start_new_session=True)
        (self.root / "pid").write_text(str(self.process.pid))
        seen, first, ending = -1, None, "stopped"
        try:
            while True:
                self.wait(0.5)
                now = time.monotonic()
                if self.process.poll() is not None:
                    ending = f"the game ended by itself ({self.process.returncode})"
                    break
                turn = self.turn()
                if first is None and turn < 0 and (reason := self.start_error()):
                    ending = f"start failed ({reason})"
                    break
                if turn != seen:
                    seen, moved = turn, now
                    if first is None:
                        first = round(now - started, 1)
                        place.close()
                if turn > self.until:
                    ending = f"turn {turn}"
                    break
                if result := self.result(turn):
                    self.wait(2)
                    ending = result
                    break
                if now - started > self.limit_s or now - moved > TURN_LIMIT_S:
                    ending = f"stuck on turn {turn}"
                    break
        finally:
            used = subprocess.run(["ps", "-o", "cputime=", "-p", str(self.process.pid)], capture_output=True, text=True,
                                  check=False).stdout.strip()
            try:
                self.collect()
            finally:
                self.stop()
        took = round(time.monotonic() - started, 1)
        timing = f"the first turn after {first} s" if first is not None else "before the first turn"
        self.say(f"{ending} ({took:.0f} s, {timing})")
        (self.out / "lab.json").write_text(json.dumps(
            {"save": self.save, "start": self.start, "arm": self.arm, "seats": self.seats if self.arm else "", "rest": self.rest, "until": self.until,
             "ending": ending, "seconds": took, "first_turn_s": first, "cpu": used, "setup": self.setup}, indent=1))
        return ending

    def collect(self) -> None:
        """The game's logs, the control mod's rows and the mod's own notes, out of the scratch home."""
        for file in [*self.logs.glob("*.csv"), *self.logs.glob("*.log")]:
            shutil.copy2(file, self.out / file.name)
        try:
            lines = (self.logs / "Automation.log").read_text(errors="replace").splitlines()
        except OSError:
            lines = []
        (self.out / "events.jsonl").write_text("".join(line[line.index("{"):] + "\n" for line in lines if "CIVVISJSON {" in line))
        (self.out / "orders.txt").write_text("".join(line + "\n" for line in lines if "CIVPROBE" in line))
        made = self.root / DOCUMENTS / "Saves/Single/auto/AutoSave_0004.Civ6Save"
        if self.keep and made.is_file():
            (LAB / "saves").mkdir(exist_ok=True)
            shutil.copy2(made, LAB / "saves" / f"{self.keep}_t4.Civ6Save")

    def stop(self) -> None:
        """This home has nothing of the user's to lose: ask once, then end it."""
        if not self.running():
            return
        self.process.send_signal(signal.SIGTERM)
        try:
            self.process.wait(timeout=6)
        except subprocess.TimeoutExpired:
            self.process.kill()
            self.process.wait(timeout=20)


def job(number: int, line: str, *, ai_logs: bool = False) -> Game:
    """The game a line of the list asks for."""
    words = line.split()
    if not words[0].startswith("+"):
        if not 4 <= len(words) <= 5 or not words[2].isdigit():
            raise ValueError(f"not a job (SAVE ARM UNTIL OUT [SEATS]): {line}")
        save, arm, until, out, *more = words
        level = "DIFFICULTY_PRINCE" if save.startswith("p") else "DIFFICULTY_DEITY"
        return Game(number, LAB / "out" / out, None if arm == "-" else arm, int(until), save=save, ai_logs=ai_logs,
                    setup={"Difficulty": level}, seats=more[0] if more else "1,2,3,4,5")
    if len(words) < 2 or not all("=" in word for word in words[2:]):
        raise ValueError(f"not a job (+NAME ARM [KEY=VALUE ...]): {line}")
    name, arm, given = words[0][1:], words[1], dict(word.split("=", 1) for word in words[2:])
    until, players = int(given.pop("UNTIL", 4)), int(given.pop("SEATS", 5))
    seats, rest = given.pop("AT", ",".join(map(str, range(1, players + 1)))), given.pop("REST", "")
    out = given.pop("OUT", f"{'new' if until > 4 else 'starts'}/{name}")
    if rest and until <= 4:
        raise ValueError(f"a save opens with the mods it was made with, so play two builds from turn 1 (UNTIL=110): {line}")
    seed = zlib.crc32(name.encode()) % 2**31
    setup: dict = {"Difficulty": "DIFFICULTY_PRINCE" if name.startswith("p") else "DIFFICULTY_DEITY", "MapSeed": seed, "GameSeed": seed}
    # Game modes, victories and the like are plain values of the game's configuration.
    values = {key: given.pop(key) == "true" for key in list(given) if key.startswith(("GAMEMODE_", "VICTORY_"))}
    if values:
        setup["GameValues"] = values
        setup["GameModes"] = {key: on for key, on in values.items() if key.startswith("GAMEMODE_")}
    setup.update({key: int(value) if value.isdigit() else value for key, value in given.items()})
    return Game(number, LAB / "out" / out, None if arm == "-" else arm, until, setup=setup, seats=seats, rest=rest, start=name,
                keep=name if until == 4 else None, ai_logs=ai_logs)


def take(jobs: Path) -> str | None:
    """The next line of the list, taken off it. Several runs may share one list. None at its end, at a line
    `stop`, and while the operator's halt is on."""
    if BROKEN_OFF.is_set():
        return None
    if halted := gamelock.operator_halt_description():
        print(f"no more games: {halted}", flush=True)
        return None
    import fcntl

    (LAB / "locks").mkdir(parents=True, exist_ok=True)
    with open(LAB / "locks" / "jobs", "w") as held:
        fcntl.flock(held, fcntl.LOCK_EX)
        lines = jobs.read_text().splitlines()
        line = next((line for line in lines if line.strip() and not line.startswith("#")), None)
        if line is None or line.strip() == "stop":
            return None
        lines.remove(line)
        jobs.write_text("".join(kept + "\n" for kept in lines))
        return line


def run(jobs: Path, parallel: int, first: int = 1, ai_logs: bool = False) -> int:
    """Play the list with `parallel` games at a time. Returns how many games did not end as they should."""
    require_notice(Path.home() / OPTIONS)
    failed, playing = [], {}

    def worker(number: int) -> None:
        home = claim_home(number)
        if home is None:
            print(f"home {number} belongs to another run: choose others with --first", flush=True)
            return
        with home:
            BROKEN_OFF.wait(8 * (number - first))
            while line := take(jobs):
                try:
                    game = playing[number] = job(number, line, ai_logs=ai_logs)
                    ending = game.play()
                    if ending.startswith(("stuck", "the game ended", "broken off", "start failed")):
                        failed.append(line)
                except Exception as error:  # noqa: BLE001 - one broken game must not end the others
                    failed.append(line)
                    print(f"{time.strftime('%H:%M:%S')} [{number}] FAILED {line}: {type(error).__name__}: {error}", flush=True)

    threads = [threading.Thread(target=worker, args=(number,), daemon=True) for number in range(first, first + parallel)]
    for thread in threads:
        thread.start()
    try:
        for thread in threads:
            while thread.is_alive():
                thread.join(timeout=2)
                if any(game.running() for game in list(playing.values())):
                    hold_seat()  # The run of the lab that had it may be over.
    except KeyboardInterrupt:
        # The games run in sessions of their own: without this they would play on with nobody to read them.
        BROKEN_OFF.set()
        for game in list(playing.values()):
            game.stop()
        for thread in threads:
            thread.join(timeout=30)
    finally:
        leave_seat()
    print("done" + "".join(f"\n  did not end well: {line}" for line in failed), flush=True)
    return len(failed)


def interrupt(*_) -> None:
    raise KeyboardInterrupt


def main(argv: list[str] | None = None) -> int:
    ap = argparse.ArgumentParser(description=__doc__, formatter_class=argparse.RawDescriptionHelpFormatter)
    sub = ap.add_subparsers(dest="what", required=True)
    arm = sub.add_parser("arm", help="build a version of the mod under a name")
    arm.add_argument("name")
    arm.add_argument("source", nargs="?", type=Path, help="a `rivals` folder; without it and without --ref, this checkout's")
    arm.add_argument("--ref", help="build a commit, a branch or a pull request's ref instead")
    play = sub.add_parser("run", help="play a list of games")
    play.add_argument("jobs", type=Path)
    play.add_argument("--parallel", type=int, default=2)
    play.add_argument("--first", type=int, default=1, help="the number of the first home (a second run takes others)")
    play.add_argument("--ai-logs", action="store_true", help="keep the AI's own logs too (AI_*.csv): a quarter more work")
    args = ap.parse_args(argv)
    if sys.platform != "darwin":
        ap.error("the lab starts the macOS build of the game")
    if args.what == "arm":
        if args.source and args.ref:
            ap.error("a folder or --ref, not both")
        print(args.name, build_arm(args.name, args.source, args.ref))
        return 0
    signal.signal(signal.SIGTERM, interrupt)
    return 1 if run(args.jobs, args.parallel, args.first, args.ai_logs) else 0


if __name__ == "__main__":
    sys.exit(main())
