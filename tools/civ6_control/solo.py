"""The CIVVIS engine in the computer rivals' seats of a game a person sets up.

Two halves that never touch each other's files:

* What the mod carries (`payload`): the script that opens and closes the rivals'
  turns, its interface half, the agent once (`BODY`) and one short script a seat
  that loads it. The same files for everybody, as a Steam Workshop item must be.
* What the CIVVIS program leaves for it (`publish`, `tools/civ6_solo.py --person`):
  each seat's settings, in a small database at a fixed path the scripts read when
  the game loads (`workshop_loader.lua`).

The ordinary package waits for the app. A package with the verified embedded
planner can use the same controller without it. Only one of them may reserve
a seat, and neither may do so if the controller did not load.

`build` writes the files as a mod of their own, for a computer whose copy of
CIVVIS AI fix does not carry them yet.
"""

from __future__ import annotations

import hashlib
import os
import tempfile
import xml.etree.ElementTree as ET
from pathlib import Path

from civ6_control import install, workshop

#: Every computer player a standard game can have beside the person.
SEATS = tuple(range(1, 12))
#: The settings, one path per system (see `workshop.SHARED_DB`; Hot Seat keeps its own).
SETTINGS = {"darwin": "/Users/Shared/CIVVIS/civvis-single-player.sqlite",
            "win32": "C:/Users/Public/CIVVIS/civvis-single-player.sqlite"}
#: Another place for them, for a check that must leave a player's own alone.
SETTINGS_ENV = "CIVVIS_SOLO_SETTINGS"
#: The agent, once for every seat: Civ VI drops a script much above 1 MB, and eleven
#: whole copies would make every subscriber's download eleven times the size.
BODY = "CivvisSoloBody"
ADAPTER = "CivvisSoloAdapter"
# The game's wildcard imports run in their respective UI contexts.
PANELS = (f"{install.SOLO_NOTIFICATIONS}.lua", "TechFilterFunctions_Civvis.lua",
          "CityBannerManager_Civvis.lua", "ToolTipLoader_CivvisProduction.lua",
          "ToolTipLoader_CivvisMap.lua", "MapSearchPanel_Civvis.lua")
MOD_NAME = "CivvisSinglePlayer"
MOD_ID = "0f5b8a53-6c1e-4d0b-8a77-52f0c1c5e9d4"
MANIFEST = f"{MOD_NAME}.modinfo"
OPTIONS = "CivvisBonusOptions.sql"
BACKFILL = "CivvisSoloBackfill.sql"

# Late-LoadOrder backfill for standalone CivvisSinglePlayer so custom
# AiOperationTypes / PerWarOperationTypes added by late-loading AI mods
# (e.g. RHAI v5 at LoadOrder 1092-1094) are suppressed on CIVVIS engine seats.
# Guard with NOT EXISTS because Civ VI's real AiFavoredItems PK includes
# nullable StringVal, where SQLite treats NULL != NULL under INSERT OR IGNORE.
_BACKFILL = """INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_PLANS', OperationType, 1, -100 FROM AiOperationTypes
WHERE EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_PLANS')
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = 'CIVVIS_ENGINE_SEAT_PLANS'
                    AND existing.Item = AiOperationTypes.OperationType);
INSERT OR IGNORE INTO AiFavoredItems (ListType, Item, Favored, Value)
SELECT DISTINCT 'CIVVIS_ENGINE_SEAT_WARS', Item, 1, -100 FROM AiFavoredItems
WHERE ListType IN (SELECT ListType FROM AiLists WHERE System = 'PerWarOperationTypes')
  AND Item IN (SELECT OperationType FROM AiOperationTypes)
  AND EXISTS (SELECT 1 FROM AiLists WHERE ListType = 'CIVVIS_ENGINE_SEAT_WARS')
  AND NOT EXISTS (SELECT 1 FROM AiFavoredItems existing
                  WHERE existing.ListType = 'CIVVIS_ENGINE_SEAT_WARS'
                    AND existing.Item = AiFavoredItems.Item);
"""

# A Steam download can finish after the companion quits. Civ VI then
# sees both mods until the next launch of the app. Let the item's strategy
# load first (950), and enable the extra scripts only if it wasn't there.
# This belongs to the current gameplay database, never to a saved game.
_CLAIM = """INSERT INTO GlobalParameters (Name, Value)
SELECT 'CIVVIS_COMPANION_SEATS', '1'
WHERE NOT EXISTS (SELECT 1 FROM Types WHERE Type = 'CIVVIS_ENGINE_SEAT');
"""
_GUARD = ("if not GlobalParameters or tonumber(GlobalParameters.CIVVIS_COMPANION_SEATS) ~= 1 "
          "then return; end\n")


def settings_db() -> Path:
    named = os.environ.get(SETTINGS_ENV)
    if named:
        return Path(named)
    return Path(SETTINGS["win32" if workshop.env.on_windows() else "darwin"])


def own_folder() -> Path:
    """Where the files go as a mod of their own: the folder Civ VI reads a player's mods from."""
    env = workshop.env
    return (env.scanned_user_mods_dir() or env.mods_dir()) / MOD_NAME


def _managed(folder: Path) -> set[Path]:
    """Refresh only our own mod. Never replace a link or a player's other files."""
    try:
        if install.linked(folder) or install.linked(folder / MANIFEST):
            raise ValueError("a link")
        if not folder.exists():
            return set()
        files = set(folder.iterdir())
        if not files:
            return files
        info = ET.parse(folder / MANIFEST).getroot()
        if info.get("id", "").lower() != MOD_ID:
            raise ValueError("a different mod")
        names = {node.text for node in info.findall("Files/File")} | {MANIFEST}
        for path in files:
            if (install.linked(path) or not path.is_file()
                    or path.name not in names or path.stat().st_nlink > 1):
                raise ValueError(f"unrecognized file {path.name}")
        return files
    except (OSError, ET.ParseError, ValueError) as error:
        raise SystemExit(f"Cannot refresh {folder} ({error}). Move this folder out of Mods first.") from error


def _unlink(path: Path) -> None:
    try:
        path.unlink()
    except PermissionError:
        if not install.clear_readonly(path):
            raise
        path.unlink()


def remove(*, keep_bonuses: bool = False) -> bool:
    """Remove the helper with Civ VI closed. Return whether it was removed."""
    folder = own_folder()
    if not (folder / MANIFEST).is_file():
        return False
    files = _managed(folder)
    # For the original Steam item these files supply the saved game's
    # modifiers and outstanding city grants, even with the engine off.
    if keep_bonuses and folder / OPTIONS in files:
        return False
    # A file may still be held open. Keep the manifest until the last unlink
    # so _managed can recognize and finish this removal on the next Play.
    for path in sorted(files, key=lambda p: p.name == MANIFEST):
        _unlink(path)
    try:
        folder.rmdir()
    except PermissionError:
        # Civ VI ignores an empty folder. Let Play continue if OneDrive
        # still holds the directory, but surface any unexpected contents.
        try:
            if install.clear_readonly(folder):
                folder.rmdir()
                return True
        except PermissionError:
            pass
        if any(folder.iterdir()):
            raise
    return True


def _source(name: str) -> str:
    return install.installed_lua((install.MOD_SOURCE / name).read_text(encoding="utf-8"))


def body() -> str:
    return install.agent_body()


def body_sha256(folder: Path) -> str | None:
    """Fingerprint the selected agent. Steam and the app can update separately."""
    name = _helper_name(BODY) if folder == own_folder() else BODY
    try:
        source = (folder / f"{name}.lua").read_bytes()
    except OSError:
        return None  # a missing fingerprint must not prevent play or name another build
    # As with the rendered agent, the same script on Windows has the same ID.
    return hashlib.sha256(source.replace(b"\r\n", b"\n")).hexdigest() if source else None


def specialist_lanes() -> dict[str, str]:
    """The adaptive seat and victory specialists shared by Hot Seat and the mod."""
    import hotseat_options

    return {agent: lane for agent, lane in hotseat_options.AGENT_LANES.items()
            if agent not in ("forward", "foundry")}


def planner_lanes() -> dict[str, str]:
    """The named deployment plans in the app and the verified Workshop controller."""
    return {**specialist_lanes(), "forward": "civvis", "foundry": "production"}


# These lane additions also change how the UI casts the seat's votes. Culture
# and Religion share a Lua switch but are armed independently by the worker.
CONGRESS_TAGS = {
    "science": "science-seat-races-the-congress",
    "culture": "culture-and-religion-race-the-congress",
    "religious": "culture-and-religion-race-the-congress",
}


def congress_lanes(lanes: dict[str, list[str]]) -> dict[str, bool]:
    return {lane: True for lane, tag in CONGRESS_TAGS.items() if tag in lanes.get(lane, ())}


def _embedded_settings() -> dict:
    """Single Player's normal dispatcher, without a run directory or a supervisor.

    Resolve the host's mod keys from this checkout only. A developer's local
    overrides and the runtime's experimental arms must not enter a package.
    """
    import civ6_solo as app
    import genes
    from wasm_gene_prune import string_list

    # A local controller can run with optional defaults. When assembling
    # the standalone controller those defaults become permanent settings
    # in every seat. A missing ledger silently removed both alliance keys.
    for path in (genes.LEDGER_JSON, app.hotseat.LIVE_FORCE_FILE,
                 app.hotseat.HOTSEAT_FORCE_FILE, app.play.TREE_MOD_ARMS_FILE):
        if not path.is_file():
            raise ValueError(f"Missing {path.name} while building the standalone controller")
    deployed = genes.deployment_genome()
    engine = string_list(genes.REGISTRY_PATH.read_text(encoding="utf-8"), "DEPLOYMENT_GENOME")
    if changed := sorted(deployed ^ engine):
        raise ValueError("gene_ledger.json and the engine disagree on " + ", ".join(changed))

    settings = app.play.build_parser().parse_args([
        "--tag", "embedded", "--civvis-decides", "--civvis-victory", "civvis",
        "--wc-join-competitions"])
    # A named engine uses the deployment genome. The app also enables
    # host-side switches from the live and Hot Seat lists, including
    # diplomacy and contact replans. Match those in the dispatcher only.
    settings.civvis_with = (app.hotseat.force_tags(app.hotseat.LIVE_FORCE_FILE.read_text(encoding="utf-8"))
                            + app.hotseat.hotseat_treatments())
    settings.civvis_shipped_with = sorted(set(app.play.MOD_KEY_GENES) & deployed)
    for arm in app.play.read_tree_mod_arms(app.play.TREE_MOD_ARMS_FILE):
        entry = app.play.TREE_MOD_ARMS.get(arm)
        if entry is not None:
            key, value = entry if isinstance(entry, tuple) else (entry, True)
            setattr(settings, key, value)
    own = app.persons_own(app.play.build_config(settings))
    # The standalone worker compiles these files. Only a seat explicitly
    # playing competition tactics may use its own additions after the deal.
    loader = app.play.lane_force
    shared = settings.civvis_with + settings.civvis_shipped_with
    lanes = {lane: loader.additions(loader.parse(loader.lane_file(lane).read_text(encoding="utf-8")), shared)[0]
             for lane in CONGRESS_TAGS}
    own["SoloCongressLanes"] = congress_lanes(lanes)
    own.update(DebugTimeScale=None, DebugTimeScaleAB=None, VSyncABTurns=None, OrdersDb=None,
               SoloEmbedded=True, SoloRoster=True, SoloNamed=True, SoloSeats=list(SEATS))
    return own


def payload(*, embedded: bool = False) -> dict[str, str]:
    """The default item and helper use the app. Only the verified planner build opts in."""
    planner = ""
    if embedded:
        planner = (f"CivvisControlConfig.SoloDeploymentLanes = {install.lua_value(planner_lanes())};\n"
                   + "CivvisControlConfig.SoloSplitInvite = true;\n"
                   + _source("CivvisSoloEmbedded.lua"))
    settings = _embedded_settings() if embedded else None
    context = (install.MOD_SOURCE / f"{install.SOLO_MARK}.xml").read_text(encoding="utf-8")
    live, adapter = _source(f"{install.SOLO_LIVE}.lua"), _source(f"{install.SOLO_SEAT}.lua")
    if embedded:
        # Only this item can play the selected tactics without the app.
        live += "CivvisSoloBeat.hasPlanner = true;\n"
    files = {name: _source(name) for name in PANELS}
    files.update({
        f"{install.SOLO_TURNS}.lua": _source(f"{install.SOLO_TURNS}.lua"),
        f"{install.SOLO_TURNS}.sql": (install.MOD_SOURCE / f"{install.SOLO_TURNS}.sql").read_text(encoding="utf-8"),
        f"{install.SOLO_MARK}.lua": (workshop.loader(None, SETTINGS) + live + planner
                                     + _source(f"{install.SOLO_MARK}.lua")),
        f"{install.SOLO_MARK}.xml": context,
        f"{BODY}.lua": body(),
    })
    if embedded:
        # Each active UI context runs the same adapter with its own globals.
        # A vacant seat never reads it. Leave the companion's files intact.
        files[f"{ADAPTER}.lua"] = adapter
    for seat in SEATS:
        name = install.SOLO_AGENT.format(seat=seat)
        script = workshop.loader(seat, SETTINGS) + live
        if settings is None:
            script += (f"if CivvisControlConfig.HarnessRun ~= nil and CivvisSoloLive() and CivvisSoloSeated({seat}) then\n"
                       + adapter + f'include("{BODY}");\n'
                       + "if ContextPtr.SetShutdown then ContextPtr:SetShutdown(CivvisSolo.leave); end\nend\n")
        else:
            # In the game a seat can load before or after Mark. Join once
            # when Mark knows the original roster and has verified its code.
            # No callbacks, agent copies or rows live in a cross-game queue.
            config = install.solo_seat_config(settings, seat, {})
            script += ("local function loadSeat(planner)\n"
                       f"if not CivvisSoloSeated({seat}) then return; end\n"
                       f"if planner then CivvisControlConfig = {install.lua_value(config)}; end\n"
                       + f'include("{ADAPTER}");\n'
                       + f"if planner then CivvisSolo.channel = planner.connect({seat}, CivvisControlConfig, CivvisSolo.congress);\n"
                       + 'elseif CivvisControlConfig.SoloNamed == true and CivvisControlConfig.VictoryLane == "civvis" then\n'
                       + "    CivvisSolo.readNamedLane = true;\nend\n"
                       + f'include("{BODY}");\n'
                       + 'if planner and type(CivvisSettleTurn) == "function" then CivvisSolo.channel.loaded(CivvisSolo.look, CivvisSolo.stale); end\n'
                       + "end\n"
                       + "local waiting, ready = true, nil;\n"
                       + "if ContextPtr.SetShutdown then ContextPtr:SetShutdown(function()\n"
                       + "    waiting = false;\n"
                       + "    pcall(function() LuaEvents.CivvisSoloPlannerReady.Remove(ready); end);\n"
                       + "    if CivvisSolo then CivvisSolo.leave(); end\n"
                       + "end); end\n"
                       + "local app = CivvisControlConfig.HarnessRun ~= nil and CivvisSoloLive();\n"
                       + 'if app and GameConfiguration.GetValue("CIVVIS_LINEUP") ~= "split" then loadSeat(nil); return; end\n'
                       + "function ready()\n"
                       + "    if not waiting then return; end\n"
                       + "    local wanted = ExposedMembers.CivvisSoloSplitWanted;\n"
                       + "    if app and not wanted then return; end\n"
                       + "    waiting = false;\n"
                       + "    if app then\n"
                       + f"        if wanted[{seat}] and CivvisSoloLive() then\n"
                       + "            loadSeat(nil);\n"
                       + f'            if type(CivvisSettleTurn) == "function" then wanted[{seat}] = nil; end\n'
                       + "        end\n"
                       + "        return;\n"
                       + "    end\n"
                       + "    local planner = ExposedMembers.CivvisSoloPlanner;\n"
                       + f"    if planner and planner.wants({seat}) then loadSeat(planner); end\n"
                       + "end\n"
                       + "LuaEvents.CivvisSoloPlannerReady.Add(ready);\n")
        files[f"{name}.lua"] = script
        files[f"{name}.xml"] = context
    return files


def actions(*, embedded: bool = False) -> str:
    """The modinfo's in-game actions for `payload`."""
    names = [install.SOLO_MARK] + [install.SOLO_AGENT.format(seat=seat) for seat in SEATS]
    panels = "".join(f"      <File>{name}</File>\n" for name in PANELS)
    contexts = "".join(f"      <File>{name}.xml</File>\n" for name in names)
    adapter = f'      <File>{ADAPTER}.lua</File>\n' if embedded else ""
    return (f'    <ImportFiles id="CivvisSoloBody">\n      <File>{BODY}.lua</File>\n'
            f'{adapter}{panels}    </ImportFiles>\n'
            f'    <UpdateDatabase id="CivvisSoloRest">\n      <Properties><LoadOrder>950</LoadOrder></Properties>\n'
            f'      <File>{install.SOLO_TURNS}.sql</File>\n    </UpdateDatabase>\n'
            f'    <AddGameplayScripts id="CivvisSoloTurns">\n      <File>{install.SOLO_TURNS}.lua</File>\n'
            f'    </AddGameplayScripts>\n    <AddUserInterfaces id="CivvisSoloSeats">\n'
            f'      <Properties><Context>InGame</Context></Properties>\n{contexts}    </AddUserInterfaces>\n')


def listed() -> str:
    return "".join(f"    <File>{name}</File>\n" for name in payload())


def _helper_name(name: str) -> str:
    """Civ VI resolves UI contexts, imports and their paired scripts by name."""
    if name == OPTIONS:
        return name
    return name.replace("Civvis", "CivvisCompanion", 1)


def _helper_file(name: str, text: str) -> str:
    if name == f"{install.SOLO_TURNS}.sql":
        return _CLAIM + text
    if name in ("CivvisBonuses.lua", "CivvisBonusesMatch.lua"):
        # The original controller can also supply the old subscription's
        # missing bonus files. Leave its reporting and hooks to one copy.
        return _GUARD + "if tonumber(GlobalParameters.CIVVIS_CONTROL_BONUSES) == 1 then return; end\n" + text
    if name.endswith(".lua") and name != f"{BODY}.lua":
        # Keep the actual agent body byte-identical. Only its caller can
        # include it, and only the winner of the claim can reach that call.
        return _GUARD + text.replace(f'include("{BODY}")', f'include("{_helper_name(BODY)}")')
    return text


def modinfo(*, supplement: bool = False) -> str:
    extra = before = after = ""
    description = ("While the CIVVIS program runs beside the game, its engine plays the computer "
                   "players of your Single Player games.")
    if supplement:
        from civ6_control import rivals

        description += (" With CIVVIS AI fix, choose CIVVIS bonuses in Advanced Setup before an "
                        "Ancient Era start. Keep this mod enabled when you load that game.")
        before = f"""  <References>
    <Mod id="{rivals.MOD_ID}" title="CIVVIS AI fix"/>
  </References>
  <ActionCriteria>
{rivals.bonus_criteria()}{rivals.MATCH_CRITERIA}  </ActionCriteria>
  <FrontEndActions>
    <UpdateDatabase id="CivvisCompanionOptions">
      <Properties><LoadOrder>200000</LoadOrder></Properties>
      <File>{OPTIONS}</File>
    </UpdateDatabase>
  </FrontEndActions>
"""
        after = rivals.BONUS_ACTIONS + rivals.MATCH_ACTIONS
        extra = "".join(f"    <File>{name}</File>\n" for name in (OPTIONS, *rivals.bonuses(), *rivals.match_bonuses()))
    backfill_action = (
        f'    <UpdateDatabase id="CivvisSoloBackfill">\n'
        f'      <Properties><LoadOrder>300000050</LoadOrder></Properties>\n'
        f'      <File>{BACKFILL}</File>\n    </UpdateDatabase>\n'
    )
    backfill_file = f"    <File>{BACKFILL}</File>\n"
    manifest = f"""<?xml version="1.0" encoding="utf-8"?>
<Mod id="{MOD_ID}" version="1">
  <Properties>
    <Name>CIVVIS Single Player</Name>
    <Teaser>The CIVVIS engine plays your computer opponents.</Teaser>
    <Description>{description}</Description>
    <Authors>CIVVIS</Authors>
    <EnabledByDefault>1</EnabledByDefault>
    <CompatibleVersions>2.0</CompatibleVersions>
    <AffectsSavedGames>0</AffectsSavedGames>
  </Properties>
{before}  <InGameActions>
{after}{actions()}{backfill_action}  </InGameActions>
  <Files>
{extra}{listed()}{backfill_file}  </Files>
</Mod>
"""
    # Keep the mod and configuration IDs for saved games, but use private
    # action and file names, including the NotificationPanel_ extension.
    root = ET.fromstring(manifest)
    for node in root.iter("File"):
        node.text = _helper_name(node.text)
    for action in root.find("InGameActions"):
        action.set("id", _helper_name(action.get("id")))
        if action.findtext("Properties/LoadOrder") == "950":
            action.find("Properties/LoadOrder").text = "951"
    for criterion in root.findall("ActionCriteria/Criteria"):
        criterion.set("id", _helper_name(criterion.get("id")))
    for action in root.findall("InGameActions/*[@criteria]"):
        action.set("criteria", _helper_name(action.get("criteria")))
    return '<?xml version="1.0" encoding="utf-8"?>\n' + ET.tostring(root, encoding="unicode") + "\n"


def helper_payload(*, supplement: bool = False) -> dict[str, str]:
    """The companion's private copies, including their own mod manifest."""
    wanted = payload()
    wanted[BACKFILL] = _BACKFILL
    if supplement:
        from civ6_control import rivals

        wanted[OPTIONS] = (rivals.SOURCE / OPTIONS).read_text(encoding="utf-8")
        wanted.update(rivals.bonuses())
        wanted.update(rivals.match_bonuses())
    wanted = {_helper_name(name): _helper_file(name, text) for name, text in wanted.items()}
    wanted[MANIFEST] = modinfo(supplement=supplement)
    return wanted


def build(target: Path, *, supplement: bool = False) -> Path:
    """The files as a mod of their own, in `target` (made, or refreshed file by file)."""
    target = Path(target)
    old = _managed(target)
    wanted = helper_payload(supplement=supplement)
    # write_text emits CRLF on Windows. An unchanged Play must not open
    # those files for writing again, especially in a synced Mods folder.
    changed = {name: text for name, text in wanted.items()
               if target / name not in old
               or (target / name).read_bytes().replace(b"\r\n", b"\n") != text.encode("utf-8")}
    stale = [path for path in old if path.name not in wanted]
    if not changed and not stale:
        return target
    target.mkdir(parents=True, exist_ok=True)
    # Validate changes before touching the installed scripts. Keep the
    # staging folder outside the helper and on the same volume for replace.
    with tempfile.TemporaryDirectory(dir=target.parent, prefix=".civvis-") as scratch:
        # A crash must not leave a second .modinfo for Civ VI to discover.
        drafts = {name: Path(scratch) / (name + ".pending") for name in changed}
        for name, text in changed.items():
            if name.endswith(".lua"):
                install._write_script(drafts[name], text)
            else:
                drafts[name].write_text(text, encoding="utf-8")
        # Old names disappear before the new manifest, new names only
        # appear after it. Even an interrupted refresh stays recognizable.
        for path in stale:
            _unlink(path)
        for name in sorted(changed, key=lambda n: n != MANIFEST):
            path = target / name
            try:
                drafts[name].replace(path)
            except PermissionError:
                if path not in old or not install.clear_readonly(path):
                    raise
                drafts[name].replace(path)
    return target


def seat_sets(config: dict, settings: dict) -> dict[int, dict]:
    """Every script's settings by seat, `workshop.BASE_SEAT` for the turn scripts."""
    base = {key: config.get(key) for key in ("RunTag", "HarnessRun", "OrdersDb", "HarnessFreshSeconds")}
    # An older app would silently deal the mixed roster for the new options.
    base["SoloRoster"] = config.get("SoloRoster", False)
    base["SoloNamed"] = config.get("SoloNamed", False)
    # Older Workshop versions ignore this. New ones identify each load.
    base["SoloLoadCheck"] = True
    sets = {workshop.BASE_SEAT: {**base, "RequireHarness": True}}
    # The verified Workshop controller can send the full assignment,
    # including Jack seats when only a few victories are enabled.
    if base["SoloNamed"]:
        sets[workshop.BASE_SEAT]["SoloSharedDeal"] = True
    for seat in SEATS:
        own = install.solo_seat_config(dict(config, SoloSeats=list(SEATS)), seat, settings)
        # Lists of one kind of thing are all the loader reads back.
        sets[seat] = {**own, **base, "RequireHarness": True,
                      "RunTag": install.hotseat_seat_tag(config.get("RunTag"), seat)}
    return sets


def publish(config: dict, settings: dict, path: Path | None = None) -> Path:
    return workshop.write_settings(seat_sets(config, settings), config.get("RunTag"),
                                   settings_db() if path is None else Path(path))
