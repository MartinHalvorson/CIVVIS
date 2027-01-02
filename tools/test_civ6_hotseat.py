#!/usr/bin/env python3
"""The hotseat launcher: settings, per-seat install, menu reading, turn record."""

from __future__ import annotations

import argparse
import contextlib
import io
import json
import os
import re
import subprocess
import sys
import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import Mock, patch

sys.path.insert(0, str(Path(__file__).resolve().parent))

import civ6_hotseat as hotseat  # noqa: E402
import hotseat_options  # noqa: E402
from civ6_control import gamelock  # noqa: E402
from civ6_control import install  # noqa: E402


def game_args(**overrides) -> argparse.Namespace:
    values = dict(tag="hotseat-test", difficulty="DIFFICULTY_KING", map="Pangaea.lua",
                  map_size="MAPSIZE_TINY", speed="GAMESPEED_ONLINE", max_turns=250,
                  victory="civvis", leader="LEADER_SALADIN", players=4,
                  auto_human=None, save_every=10, no_notify=True)
    values.update(overrides)
    return argparse.Namespace(**values)


class HotseatConfigTest(unittest.TestCase):
    def test_the_operator_is_seat_zero_and_jack_plays_the_rest(self) -> None:
        config = hotseat.hotseat_config(game_args(), Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertTrue(config["Hotseat"])
        self.assertEqual(config["HotseatSeats"], [1, 2, 3])
        self.assertEqual(config["HotseatHumanSeats"], [0])
        self.assertEqual(config["HotseatStubSeats"], [])
        self.assertEqual(config["HotseatNames"],
                         {"1": "CIVVIS jack 1", "2": "CIVVIS jack 2", "3": "CIVVIS jack 3"})
        # The live seat's controller, deciding through the orders channel.
        self.assertTrue(config["CivvisDecides"])
        self.assertEqual(config["OrdersDb"], "/tmp/run/o.sqlite")
        self.assertEqual(config["VictoryLane"], "civvis")
        # The game the operator asked for, every seat at their difficulty.
        self.assertEqual((config["MapScript"], config["MapSize"], config["GameSpeed"]),
                         ("Pangaea.lua", "MAPSIZE_TINY", "GAMESPEED_ONLINE"))
        self.assertEqual(config["PlayerDifficulty"], "DIFFICULTY_KING")
        self.assertEqual(config["Leader"], "LEADER_SALADIN")
        self.assertEqual(config["HotseatSaveEvery"], 10)
        # Nothing that changes how the game runs for the person at it.
        self.assertIsNone(config["DebugTimeScale"])
        self.assertIsNone(config["DebugTimeScaleAB"])
        self.assertIsNone(config["VSyncABTurns"])

    def test_the_test_stub_takes_the_operators_seat(self) -> None:
        config = hotseat.hotseat_config(game_args(auto_human="stub"), Path("/tmp/r"),
                                        Path("/tmp/r/o.sqlite"))
        self.assertEqual(config["HotseatHumanSeats"], [])
        self.assertEqual(config["HotseatStubSeats"], [0])
        self.assertEqual(hotseat.agent_seats(4, "stub"), [1, 2, 3, 0])
        gated = hotseat.hotseat_config(game_args(auto_human="gated"), Path("/tmp/r"),
                                       Path("/tmp/r/o.sqlite"))
        self.assertEqual((gated["HotseatHumanSeats"], gated["HotseatStubSeats"]), ([0], [0]))
        self.assertEqual(hotseat.agent_seats(3, False), [1, 2])

    def test_the_stand_in_deals_are_for_test_tables_only(self) -> None:
        keys = ("StandInDeals", "StandInDealHoldSeconds", "StandInDealAnswer", "StandInDealActivate")
        plain = hotseat.hotseat_config(game_args(auto_human="gated"), Path("/tmp/r"),
                                       Path("/tmp/r/o.sqlite"))
        self.assertFalse(set(keys) & set(plain), "not asked: no key at all")
        asked = dict(stand_in_deal="5:*:PROPOSE;give=GOLD=25;get=  9:3:PROPOSE;give=GOLD=5;get=GOLD=4@30",
                     stand_in_deal_hold=6.0, stand_in_deal_answer="ACCEPT", stand_in_deal_activate=True)
        config = hotseat.hotseat_config(game_args(auto_human="gated", **asked), Path("/tmp/r"),
                                        Path("/tmp/r/o.sqlite"))
        self.assertEqual(config["StandInDeals"], [
            {"turn": 5, "to": -1, "verb": "PROPOSE;give=GOLD=25;get="},
            {"turn": 9, "to": 3, "verb": "PROPOSE;give=GOLD=5;get=GOLD=4@30"}])
        self.assertEqual((config["StandInDealHoldSeconds"], config["StandInDealAnswer"],
                          config["StandInDealActivate"]), (6.0, "ACCEPT", True))
        # A person's table never carries them, whatever the namespace holds.
        person = hotseat.hotseat_config(game_args(**asked), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertFalse(set(keys) & set(person))
        # The command refuses them without --auto-human, and a spec it cannot read.
        with patch.object(hotseat, "run") as run, patch.object(hotseat, "read_current", return_value=None), \
                contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertEqual(hotseat.main(["--stand-in-deal", "5:*:PROPOSE;give=GOLD=25;get="]), 2)
            self.assertEqual(hotseat.main(["--stand-in-deal-answer", "ACCEPT"]), 2)
            self.assertEqual(hotseat.main(["--stand-in-deal-activate"]), 2)
            self.assertEqual(hotseat.main(["--auto-human", "gated", "--stand-in-deal", "5:x:BRIBE"]), 2)
            run.assert_not_called()
        self.assertIn("go with --auto-human", err.getvalue())
        self.assertIn("expected TURN:SEAT:VERB", err.getvalue())
        with patch.object(hotseat, "run", side_effect=lambda args: args) as ran, \
                patch.object(hotseat, "read_current", return_value=None):
            hotseat.main(["--auto-human", "gated", "--stand-in-deal", "7:2:PROPOSE;give=GOLD=10;get=",
                          "--stand-in-deal-hold", "4"])
            given = ran.call_args.args[0]
        config = hotseat.hotseat_config(given, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual(config["StandInDeals"], [{"turn": 7, "to": 2, "verb": "PROPOSE;give=GOLD=10;get="}])
        self.assertEqual(config["StandInDealHoldSeconds"], 4.0)
        self.assertNotIn("StandInDealAnswer", config)

    def test_a_random_leader_pins_nothing(self) -> None:
        config = hotseat.hotseat_config(game_args(leader=None), Path("/tmp/r"),
                                        Path("/tmp/r/o.sqlite"))
        self.assertIsNone(config["Leader"])

    def test_the_turn_limit_follows_the_speed(self) -> None:
        self.assertEqual(hotseat.default_max_turns("GAMESPEED_ONLINE"), 250)
        self.assertEqual(hotseat.default_max_turns("GAMESPEED_STANDARD"), 500)

    def test_the_brain_is_the_live_seats_brain_pinned_to_one_binary(self) -> None:
        command = hotseat.brain_command(Path("/r/hs-p2"), Path("/r/o.sqlite"),
                                        Path("/r/civvis_orders"), "civvis")
        self.assertIn("civ6_brain.py", command[1])
        joined = " ".join(command)
        self.assertIn("--run-dir /r/hs-p2 --orders-db /r/o.sqlite --mode civvis", joined)
        self.assertIn("--github-refresh-seconds 0", joined)
        self.assertIn("--github-cache /r/runtime-cache", joined)
        # jack is the deployment genome, which civvis_orders plays unasked.
        self.assertNotIn("--strategy", command)
        self.assertNotIn("--poll-seconds", command, "the worker's own 25 ms unless asked")

    def test_fast_turns_has_each_worker_and_the_relay_read_every_10_ms(self) -> None:
        self.assertIsNone(hotseat.poll_seconds(game_args()))
        self.assertEqual(hotseat.relay_seconds(game_args()), 0.02)
        fast = game_args(fast_turns=True)
        self.assertEqual((hotseat.poll_seconds(fast), hotseat.relay_seconds(fast)), (0.01, 0.01))
        command = hotseat.brain_command(Path("/r/hs-p2"), Path("/r/o.sqlite"),
                                        Path("/r/civvis_orders"), "civvis", poll_s=0.01)
        self.assertEqual(command[-2:], ["--poll-seconds", "0.01"])
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(hotseat.subprocess, "Popen") as popen, \
                patch.object(hotseat, "stop_stale_worker", return_value=None):
            popen.return_value.pid = 4242
            brains = hotseat.Brains(Path(tmp), "hs", [1], Path(tmp) / "o.sqlite",
                                    Path("/r/civvis_orders"), "civvis", lambda *_: None,
                                    poll_s=hotseat.poll_seconds(fast))
            brains.start(1)
            self.assertEqual(popen.call_args.args[0][-2:], ["--poll-seconds", "0.01"],
                             "a started worker is given it")

    def test_losing_the_companion_before_the_first_board_ends_the_worker(self) -> None:
        popen = subprocess.Popen
        for refuse in (False, True):
            with self.subTest(refuse=refuse), tempfile.TemporaryDirectory() as tmp:
                root = Path(tmp)
                brains = hotseat.Brains(root, "hs", [1], root / "orders.sqlite", root / "unused",
                                        "civvis", lambda *_: None, wake_stdin=True, prewarm=True)

                def launch(cmd, **kwargs):
                    # Keep the launcher's real pipe options, but never start a decider.
                    cmd[cmd.index("--mode") + 1] = "stub"
                    cmd[cmd.index("--seconds") + 1] = "90"
                    proc = popen(cmd, **kwargs)
                    if refuse:
                        proc.stdin.write = Mock(side_effect=OSError(1450, "first wake refused"))
                    return proc

                try:
                    with patch.object(hotseat.subprocess, "Popen", side_effect=launch):
                        brains.start(1)
                    worker = brains.procs[1]
                    if refuse:
                        worker.stdin.write.assert_called_once_with("\n")
                    worker.stdin.close()
                    self.assertEqual(worker.wait(timeout=15), 0)
                    self.assertEqual((brains.seat_dir(1) / "events.jsonl").read_bytes(), b"")
                finally:
                    brains.stop()

    def test_an_explicit_binary_must_exist(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "civvis_orders"
            self.assertIsNone(hotseat.resolve_orders_bin(str(binary)))
            binary.write_text("#!/bin/sh\n")
            self.assertEqual(hotseat.resolve_orders_bin(str(binary)), binary)


class HotseatInstallTest(unittest.TestCase):
    def install(self, config: dict) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        with patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp.name), config)
        return Path(tmp.name)

    def test_each_jack_seat_gets_its_own_agent_context(self) -> None:
        config = hotseat.hotseat_config(game_args(), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        out = self.install(config)
        modinfo = (out / "CivvisControl.modinfo").read_text()
        tree = ET.fromstring(modinfo)
        contexts = [f.text for f in tree.findall(
            "./InGameActions/AddUserInterfaces[@id='CivvisControlAgentUI']/File")]
        self.assertEqual(contexts, [f"CivvisControlAgentSeat{s}.xml" for s in (1, 2, 3)])
        files = {f.text for f in tree.findall("./Files/File")}
        for seat in (1, 2, 3):
            self.assertIn(f"CivvisControlAgentSeat{seat}.lua", files)
            self.assertIn(f"CivvisControlAgentSeat{seat}.xml", files)
            script = (out / f"CivvisControlAgentSeat{seat}.lua").read_text()
            head = script.split("}\n", 1)[0]
            self.assertIn(f'RunTag = "hotseat-test-p{seat}",', head)
            self.assertIn(f"HotseatSeat = {seat},", head)
            self.assertIn(f'HotseatName = "CIVVIS jack {seat}",', head)
            self.assertIn("CivvisDecides = true,", head)
        replaced = {p.findtext("LuaContext") for p in
                    tree.findall("./InGameActions/ReplaceUIScript/Properties")}
        self.assertIn("PlayerChange", replaced)
        # The scenarios' event popup is served in hotseat only.
        self.assertIn("EventPopup", replaced)
        served = [p.findtext("LuaReplace") for p in tree.findall("./InGameActions/ReplaceUIScript/Properties")
                  if p.findtext("LuaContext") == "EventPopup"]
        self.assertEqual(served, ["CivvisControlAutoClose.lua"])
        self.assertNotIn("<LuaContext>EventPopup</LuaContext>",
                         (install.MOD_SOURCE / "CivvisControl.modinfo").read_text())
        # Gathering Storm's Turn 1 ExpansionIntro popup is wrapped in hotseat
        # only so clicking Next -> Continue cannot leak a double-click onto the
        # Turn 1 Settler underneath.
        self.assertIn("ExpansionIntro", replaced)
        intro_served = [p.findtext("LuaReplace")
                        for p in tree.findall("./InGameActions/ReplaceUIScript/Properties")
                        if p.findtext("LuaContext") == "ExpansionIntro"]
        self.assertEqual(intro_served, ["CivvisControlAutoClose.lua"])
        self.assertNotIn("<LuaContext>ExpansionIntro</LuaContext>",
                         (install.MOD_SOURCE / "CivvisControl.modinfo").read_text())
        # The leader screen's closer sits above Quick Deals' replacement of the same
        # context (LoadOrder 99999).
        orders = {p.findtext("LuaContext"): p.findtext("LoadOrder") for p in
                  tree.findall("./InGameActions/ReplaceUIScript/Properties")}
        self.assertEqual(orders["DiplomacyActionView"], str(install.HOTSEAT_LOAD_ORDER))
        self.assertGreater(install.HOTSEAT_LOAD_ORDER, 99999)
        shipped = ET.fromstring((install.MOD_SOURCE / "CivvisControl.modinfo").read_text())
        shipped_orders = {p.findtext("LuaContext"): p.findtext("LoadOrder") for p in
                          shipped.findall("./InGameActions/ReplaceUIScript/Properties")}
        self.assertIsNone(shipped_orders["DiplomacyActionView"], "the installer chooses the order")
        self.assertEqual({k: orders[k] for k in shipped_orders if k != "DiplomacyActionView"},
                         {k: v for k, v in shipped_orders.items() if k != "DiplomacyActionView"},
                         "no other screen's order changes")
        # The screens and the HUD keep the run's own tag.
        closer = (out / "CivvisControlAutoClose.lua").read_text().split("}\n", 1)[0]
        self.assertIn('RunTag = "hotseat-test",', closer)
        self.assertIn("HotseatHumanSeats = { 0 },", closer)
        frontend = (out / "CivvisControlConfig.xml").read_text()
        self.assertIn("<DefaultValue>DIFFICULTY_KING</DefaultValue>", frontend)

    def test_every_hotseat_install_repairs_the_notification_list(self) -> None:
        """Civ VI empties the list at every change of the local player, and leaves
        every second entry with a destroyed button (NotificationPanel_Civvis.lua)."""
        config = hotseat.hotseat_config(game_args(), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        name = f"{install.HOTSEAT_NOTIFICATIONS}.lua"
        self.assertTrue(name.startswith("NotificationPanel_"), "the shipped panel loads it by this prefix")
        for humans in (config["HotseatHumanSeats"], []):
            out = self.install({**config, "HotseatHumanSeats": humans})
            tree = ET.parse(out / "CivvisControl.modinfo")
            self.assertEqual(1, [f.text for f in tree.findall("Files/File")].count(name))
            self.assertEqual([name], [f.text for f in tree.findall(
                "InGameActions/ImportFiles[@id='CivvisHotseatNotifications']/File")])
            self.assertTrue((out / name).is_file())
        self.assertNotIn(name, (install.MOD_SOURCE / "CivvisControl.modinfo").read_text())

    def test_quick_deals_wraps_only_person_facing_hotseat_trade_contexts(self) -> None:
        config = hotseat.hotseat_config(game_args(), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        out = self.install(config)
        tree = ET.parse(out / "CivvisControl.modinfo")
        refs = {m.get("id") for m in tree.findall("References/Mod")}
        self.assertIn(install.QUICK_DEALS_MOD_ID, refs)
        self.assertIn(install.BETTER_TRADE_SCREEN_MOD_ID, refs)
        wrapper = f"{install.QUICK_DEALS_COMPAT}.lua"
        terms = f"{install.QUICK_DEALS_TERMS}.lua"
        self.assertEqual(
            {f.text for f in tree.findall("InGameActions/ImportFiles[@id='CivvisQuickDealsFiles']/File")},
            {wrapper, terms},
        )
        self.assertEqual(
            {p.findtext("LuaContext") for p in tree.findall("InGameActions/ReplaceUIScript/Properties")
             if p.findtext("LuaReplace") == wrapper},
            set(install.QUICK_DEALS_CONTEXTS),
        )
        self.assertIn('RunTag = "hotseat-test",', (out / wrapper).read_text())
        self.assertTrue((out / terms).is_file())

        unattended = self.install({**config, "HotseatHumanSeats": []})
        self.assertFalse((unattended / wrapper).exists())
        self.assertFalse((unattended / terms).exists())
        self.assertNotIn(install.QUICK_DEALS_MOD_ID, (unattended / "CivvisControl.modinfo").read_text())

    def test_the_stub_seat_plays_the_fallback_ladder(self) -> None:
        config = hotseat.hotseat_config(game_args(auto_human="stub"), Path("/tmp/r"),
                                        Path("/tmp/r/o.sqlite"))
        out = self.install(config)
        stub = (out / "CivvisControlAgentSeat0.lua").read_text().split("}\n", 1)[0]
        self.assertIn("CivvisDecides = false,", stub)
        self.assertIn('RunTag = "hotseat-test-p0",', stub)

    def test_unattended_single_player_changes_only_the_leader_screen_order(self) -> None:
        source = (install.MOD_SOURCE / "CivvisControl.modinfo").read_text()
        probe = self.install({"RunTag": "civvis-probe", "Play": True, "CivvisDecides": False})
        self.assertEqual((probe / "CivvisControl.modinfo").read_text(), source)
        out = self.install({"RunTag": "civvis-solo", "Play": True, "CivvisDecides": True})
        self.assertEqual((out / "CivvisControl.modinfo").read_text(), install.leader_screen_load_order(source))
        self.assertEqual(list(out.glob("CivvisControlAgentSeat*")), [])
        frontend = (out / "CivvisControlConfig.xml").read_text()
        update = re.search(r'ParameterId="PlayerDifficulty".*?<DefaultValue>(\w+)<', frontend, re.S)
        self.assertEqual(update.group(1), "DIFFICULTY_PRINCE",
                         "the per-player row renders to the shipped default")

    def test_seat_tags_are_shared_by_installer_and_harness(self) -> None:
        self.assertEqual(install.hotseat_seat_tag("hs", 3), "hs-p3")
        self.assertEqual(install.hotseat_agent_seats({"Hotseat": True, "HotseatSeats": [1, 2],
                                                      "HotseatStubSeats": [0]}), [1, 2, 0])
        self.assertEqual(install.hotseat_agent_seats({"HotseatSeats": [1]}), [])


def ocr(*rows) -> list[dict]:
    return [{"text": t, "x": x, "y": y, "norm": hotseat._norm(t)} for t, x, y in rows]


#: The staging room as it read on this Mac (2026-11-17), window (0, 33, 864, 1084).
STAGING = ocr(("Players", 191, 419), ("Team", 302, 419), ("Difficulty", 507, 419),
              ("Player 1", 237, 435), ("Random Leader", 415, 439), ("Prince", 526, 440),
              ("™ Host", 201, 443),
              ("Player 2", 237, 460), ("Random Leader", 416, 465), ("Player", 195, 470),
              ("Random Leader", 236, 485), ("Computer", 201, 495),
              ("Random Leader", 236, 511), ("computer", 200, 521),
              ("Random Leader", 236, 536), ("Computer", 199, 547),
              ("ADD PLAYER", 432, 592), ("START GAME", 432, 859))
BOUNDS = (0, 33, 864, 1084)


class StagingRoom:
    """The staging room as the harness meets it: seats that read as live ones
    did on 2026-11-27 (window (0, 0, 1710, 1107): a name line every 45 points
    from 223, the seat type 17 under it; an open seat reads only "Open" on its
    name line, with its list a line lower), lists that open on a click on a
    seat's type line, and a screen reader that can be told to drop a row."""

    BOUNDS = (0, 0, 1710, 1107)

    def __init__(self, kinds: list[str], dropped: dict[int, int] | None = None,
                 stuck: dict[int, int] | None = None, host_unread: bool = False):
        self.kinds = list(kinds)
        # Fast Vision never reads the host's "Host" beside its crown
        # (watch-person-20261203T1745Z): its type line is missing every reading.
        self.host_unread = host_unread
        self.open_list: int | None = None
        self.dropped = dict(dropped or {})      # reading number -> seat index not read
        # seat index -> clicks on its type line that open nothing first
        # (hotseat-20261128T031456Z: row 5's list did not open in 20 tries,
        # `setup/slot-20-open.png`).
        self.stuck = dict(stuck or {})
        self.readings = 0
        self.clicks: list[tuple[int, int]] = []
        self.parked = 0

    def type_y(self, index: int) -> int:
        return 240 + 45 * index + (1 if self.kinds[index] == "open" else 0)

    def read(self, _run_dir, name: str, _fallback=None):
        staging = name.startswith("staging-")
        if staging:
            self.readings += 1
        rows = [("Players", 427, 196), ("ADD PLAYER", 857, 240 + 45 * len(self.kinds) + 20),
                ("START GAME", 855, 1090), ("STAGING ROOM", 855, 120)]
        for i, kind in enumerate(self.kinds):
            if staging and self.dropped.get(self.readings) == i:
                continue
            if kind == "open":
                rows.append(("Open", 508, 223 + 45 * i))
            else:
                rows.append((f"Player {i + 1}" if kind != "computer" else "Random Leader", 508, 223 + 45 * i))
                if not (kind == "host" and self.host_unread):
                    rows.append((kind.capitalize(), 442, 240 + 45 * i))
        if self.open_list is not None:
            base = self.type_y(self.open_list)
            rows += [("Closed", 509, base + 46), ("Human", 508, base + 69)]
        return self.BOUNDS, ocr(*rows)

    def click(self, _log, point) -> None:
        x, y = point
        self.clicks.append((x, y))
        if self.open_list is not None:
            base, index = self.type_y(self.open_list), self.open_list
            self.open_list = None
            if abs(y - (base + 46)) <= 8:
                del self.kinds[index]
            elif abs(y - (base + 69)) <= 8:
                self.kinds[index] = "player"
            return
        if abs(y - (240 + 45 * len(self.kinds) + 20)) <= 8 and x > 700:
            self.kinds.append("open")
            return
        for i in range(len(self.kinds)):
            if abs(y - self.type_y(i)) <= 8 and 412 <= x <= 600:
                if self.stuck.get(i, 0) > 0:
                    self.stuck[i] -= 1
                    return
                self.open_list = i


class SeatingTest(unittest.TestCase):
    def seat(self, room: StagingRoom, players: int) -> tuple[bool, list[str]]:
        said: list[str] = []
        with patch.object(hotseat, "read_screen", side_effect=room.read), \
                patch.object(hotseat, "click", side_effect=room.click), \
                patch.object(hotseat.time, "sleep"), \
                patch.object(hotseat.play, "ensure_game_frontmost", return_value=True) as front, \
                patch.object(hotseat.play, "park_setup_pointer",
                             side_effect=lambda bounds: setattr(room, "parked", room.parked + 1)), \
                patch.object(hotseat.play.macos_input, "press_key"):
            done = hotseat.seat_the_players(Path("/tmp/r"), room.BOUNDS, players, said.append)
            self.fronted = front.call_count
        return done, said

    def test_six_computer_seats_become_six_hotseat_humans(self) -> None:
        room = StagingRoom(["host"] + ["computer"] * 5)
        done, said = self.seat(room, 6)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host"] + ["player"] * 5)
        self.assertIn("staging room: 6 hotseat seats and 0 Firaxis AI, verified", said[-1])
        self.assertEqual(self.fronted, room.readings, "the game is in front for every reading")
        self.assertEqual(room.parked, 5, "the pointer is parked after every pick")

    def test_a_row_dropped_for_one_reading_adds_no_seat(self) -> None:
        # 2026-11-27: one row unread for a frame made five seats of six, ADD
        # PLAYER was pressed, and a seventh seat stood in the room.
        room = StagingRoom(["host"] + ["computer"] * 5, dropped={1: 4, 4: 2})
        done, said = self.seat(room, 6)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host"] + ["player"] * 5, "six seats, never seven")
        self.assertFalse([c for c in room.clicks if c[0] > 700], "ADD PLAYER was never pressed")

    def test_a_table_larger_than_the_map_offers_is_still_filled(self) -> None:
        room = StagingRoom(["host", "computer", "computer", "computer"])
        done, said = self.seat(room, 6)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host"] + ["player"] * 5)
        self.assertEqual(len([c for c in room.clicks if c[0] > 700]), 2, "two seats added, on second readings")

    def test_an_open_seat_too_many_is_closed_by_its_own_list(self) -> None:
        # Its list is a line under its name: a click on the name never opened it.
        room = StagingRoom(["host", "player", "player", "player", "computer", "player", "open"])
        done, said = self.seat(room, 6)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host"] + ["player"] * 5)
        first = room.clicks[0]
        self.assertEqual(first, (508 + 30, 223 + 45 * 6 + int(hotseat.OPEN_LIST_DROP * 1107)),
                         "the open seat's list, not its name")
        self.assertFalse([line for line in said if "did not offer" in line], said)

    def test_an_unread_host_line_is_still_the_host_row(self) -> None:
        # watch-person-20261203T1745Z: accurate Vision timed out and fast Vision
        # never read "Host"; Host, Computer, Player, Player read as Computer,
        # Player, Player, and setup died on StopIteration with no row to change.
        room = StagingRoom(["host", "computer", "player", "player"], host_unread=True)
        done, said = self.seat(room, 3)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host", "player", "player"])
        self.assertEqual(len([line for line in said if "host's seat line went unread" in line]), 1,
                         "said once")
        self.assertFalse([c for c in room.clicks if c[0] > 700], "ADD PLAYER was never pressed")

    def test_an_unread_host_line_adds_no_seat_for_it(self) -> None:
        # With the host unread, Player, Player read as two seats of three: the
        # seat a person would see as missing is the host's, not one to add.
        room = StagingRoom(["host", "player", "player"], host_unread=True)
        done, said = self.seat(room, 3)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host", "player", "player"], "three seats, never four")
        self.assertFalse([c for c in room.clicks if c[0] > 700], "ADD PLAYER was never pressed")

    def test_a_top_row_misread_with_nothing_to_change_is_read_again(self) -> None:
        # No pitch to measure (one seat line) and that line is no host: no
        # crash, the room is read again until the steps run out.
        room = StagingRoom(["host", "player"])
        real = room.read

        def computer_on_top(run_dir, name, fallback=None):
            bounds, rows = real(run_dir, name, fallback)
            return bounds, [dict(r, text="Computer", norm="computer") if r["norm"] == "host" else r
                            for r in rows]

        room.read = computer_on_top
        done, said = self.seat(room, 2)
        self.assertFalse(done)
        self.assertEqual(room.kinds, ["host", "player"], "nothing was changed")
        self.assertIn("could not seat the players", said[-1])

    def test_a_first_row_one_pitch_under_the_header_is_left_as_read(self) -> None:
        rows = hotseat.slot_rows(STAGING, BOUNDS)
        self.assertEqual(hotseat.with_unread_host(STAGING, rows), rows)

    def test_a_seated_seat_too_many_is_closed_on_its_type_line(self) -> None:
        room = StagingRoom(["host", "computer", "computer"])
        done, said = self.seat(room, 2)
        self.assertTrue(done, said)
        self.assertEqual(room.kinds, ["host", "player"])
        self.assertEqual(room.clicks[0], (442 + 30, 240 + 45 * 2))


#: The six-player room the person was left with on 2026-11-28
#: (hotseat-20261128T031456Z `rescue.log`, `setup/staging-29.png`).
LEFT_ROOM = ["host", "player", "player", "player", "computer", "player", "open"]


class SetupHandOverTest(unittest.TestCase):
    """hotseat-20261128T031456Z: the harness gave up seating the room after
    29 tries ("could not seat the players; the staging room is left as it
    is"), told the person "make Players 2-6 'Human'" while the room held a
    Computer row and a seventh, Open row, started five decision workers for
    seats nobody had seated, and five minutes later said "no hand-over event
    five minutes after START GAME; is the game up?". The game began 10.5
    minutes after launch, finished by hand from another session."""

    def test_the_person_is_told_each_click_that_is_left(self) -> None:
        want = hotseat.wanted_slots(6)
        self.assertEqual(hotseat.seat_fixes(LEFT_ROOM, want),
                         ["row 5 (Computer): open its list and choose Human",
                          "row 7 (Open): open its list and choose Closed"])
        self.assertEqual(hotseat.seat_fixes(["host", "computer"], hotseat.wanted_slots(4)),
                         ["row 2 (Computer): open its list and choose Human",
                          "ADD PLAYER, then row 3: choose Human", "ADD PLAYER, then row 4: choose Human"])
        # An unattended table's Firaxis seats are Computer, not Human.
        self.assertEqual(hotseat.seat_fixes(["host", "player", "player"], hotseat.wanted_slots(3, 2)),
                         ["row 3 (Player): open its list and choose Computer"])
        self.assertEqual(hotseat.seat_fixes(hotseat.wanted_slots(6), want), [])
        # A room never read: the whole column, said plainly.
        self.assertEqual(hotseat.seat_fixes(None, want),
                         ["rows 2-6: open each row's list and choose Human", "any row after row 6: choose Closed"])
        args = game_args(players=6, difficulty="DIFFICULTY_PRINCE")
        steps = hotseat.setup_help({"step": "seats", "kinds": LEFT_ROOM}, args)
        self.assertEqual(steps, ["row 5 (Computer): open its list and choose Human",
                                 "row 7 (Open): open its list and choose Closed",
                                 "every row's Difficulty: Prince", "START GAME (the orb at the bottom)"])
        self.assertEqual(hotseat.setup_help({"step": "start"}, args), ["START GAME (the orb at the bottom)"])
        menu = hotseat.setup_help({"step": "menu"}, game_args(players=6, map="Continents.lua",
                                                              map_size="MAPSIZE_SMALL", difficulty="DIFFICULTY_PRINCE"))
        self.assertIn("main menu -> Multiplayer -> Hot Seat; set Map Continents, Map Size Small", menu[0])
        self.assertIn("Load Game -> civvis-hotseat-resume", hotseat.setup_help({"step": "load"}, args)[0])
        said, told, lines = io.StringIO(), [], []
        with contextlib.redirect_stdout(said):
            hotseat.hand_over_setup(game_args(players=6, no_notify=False), {"step": "seats", "kinds": LEFT_ROOM},
                                    lines.append, tell=lambda title, text: told.append(text))
        self.assertIn("  1. row 5 (Computer): open its list and choose Human\n", said.getvalue())
        self.assertIn("CIVVIS takes its seats the moment the game starts", said.getvalue())
        self.assertTrue(lines[0].startswith("setup handed to the person: row 5 (Computer)"))
        self.assertTrue(told and told[0].startswith("row 5 (Computer)"), "on screen too")
        with contextlib.redirect_stdout(io.StringIO()):
            hotseat.hand_over_setup(game_args(players=6, no_notify=True), {"step": "start"}, lines.append,
                                    tell=lambda title, text: told.append(text))
        self.assertEqual(len(told), 1, "--no-notify: no notification")

    def set_up(self, room: StagingRoom) -> tuple[bool, argparse.Namespace, list[str]]:
        args = game_args(players=6, resume_save=None, civvis_seats=None)
        lines: list[str] = []

        def read(run_dir, name, fallback=None):
            bounds, rows = room.read(run_dir, name, fallback)
            return bounds, rows + (ocr(("Confirm Settings", 1300, 1060)) if name == "host-settings" else [])

        with patch.object(hotseat, "open_hotseat_setup", return_value=room.BOUNDS), \
                patch.object(hotseat, "read_screen", side_effect=read), \
                patch.object(hotseat, "check_host_settings", return_value=[]), \
                patch.object(hotseat, "click", side_effect=room.click), \
                patch.object(hotseat.time, "sleep"), \
                patch.object(hotseat.play, "ensure_game_frontmost", return_value=True), \
                patch.object(hotseat.play, "park_setup_pointer"), \
                patch.object(hotseat.play.macos_input, "press_key"), \
                patch.object(hotseat, "set_difficulties", return_value=True), \
                patch.object(hotseat, "start_game", return_value=True):
            done = hotseat.set_up_game(Path("/tmp/r"), args, lines.append)
        return done, args, lines

    def test_a_room_the_seating_gave_up_on_gets_one_more_shorter_pass(self) -> None:
        # Tonight's room, its row 5 list opening only on the 31st click.
        room = StagingRoom(list(LEFT_ROOM), stuck={4: 30})
        done, args, lines = self.set_up(room)
        self.assertTrue(done, lines)
        self.assertIn("[setup] seating the players once more", lines)
        self.assertEqual(room.kinds, ["host"] + ["player"] * 5)
        # A row that never opens: the second pass is short, and what is left is kept.
        room = StagingRoom(list(LEFT_ROOM), stuck={4: 10 ** 6})
        done, args, lines = self.set_up(room)
        self.assertFalse(done)
        self.assertEqual(args.setup_failed, {"step": "seats", "kinds": ["host", "player", "player", "player",
                                                                         "computer", "player"]})
        self.assertLessEqual(room.readings, 29 + hotseat.SEAT_RETRY_STEPS)

    def test_no_game_yet_is_read_off_the_screen_and_said_with_what_to_do(self) -> None:
        def advice(rows, *, bounds=StagingRoom.BOUNDS, active=False, players=6):
            with patch.object(hotseat, "read_screen", return_value=(bounds, rows)) as read, \
                    patch.object(hotseat.operator_presence, "operator_active", return_value=active), \
                    patch.object(hotseat, "host_strain", return_value={"memory_free_gb": 3.2}), \
                    patch.object(hotseat.play, "ensure_game_frontmost") as front:
                said = hotseat.not_started_advice(Path("/tmp/r"), game_args(players=players), 300.0)
            front.assert_not_called()
            return said, read.called

        left = StagingRoom(list(LEFT_ROOM)).read(None, "x")[1]
        said, _ = advice(left)
        self.assertEqual(said, "the staging room is still up: row 5 (Computer): open its list and choose Human; "
                               "row 7 (Open): open its list and choose Closed; then START GAME")
        said, _ = advice(StagingRoom(["host"] + ["player"] * 5).read(None, "x")[1])
        self.assertEqual(said, "the staging room reads right (6 seats): press START GAME")
        said, _ = advice(text("SINGLE PLAYER", "MULTIPLAYER", "Options"))
        self.assertIn("Civ VI is at its main menu", said)
        self.assertIn("memory free now: 3.2 GB", said)
        self.assertIn("`civ6-hotseat.sh --stop --quit-game`, then the same command again", said)
        self.assertIn("still loading", advice(text("Loading, Please Wait..."))[0])
        self.assertIn("bring Civ VI to the front", advice(text("ada@air ~ %"))[0])
        self.assertIn("window was not found", advice([], bounds=None)[0])
        said, read = advice(left, active=True)
        self.assertFalse(read, "not read while someone is at the keyboard")
        self.assertIn("the Mac is in use", said)


class SeatCheckTest(unittest.TestCase):
    """Which seats CIVVIS plays, from the game itself: a seat that never
    takes a turn on the hand-over screen is Civ VI's AI, whatever the setup
    meant."""

    def monitor(self, run_dir: Path, seats: list[int], **args) -> tuple["hotseat.Monitor", list[str]]:
        lines: list[str] = []
        monitor = hotseat.Monitor(run_dir, "hs", seats, game_args(players=len(seats) + 1, **args), lines.append)
        self.addCleanup(monitor.close)
        return monitor, lines

    @staticmethod
    def poll(monitor) -> None:
        with contextlib.redirect_stdout(io.StringIO()):
            monitor.poll()

    @staticmethod
    def turns(run_dir: Path, *pairs) -> None:
        with (run_dir / "events.jsonl").open("a") as out:
            for turn, player in pairs:
                out.write(json.dumps({"kind": "hotseat_turn", "phase": "begin", "player": player,
                                      "turn": turn, "human": player == 0}) + "\n")

    def test_a_civvis_seat_that_is_civs_ai_is_found_on_the_first_whole_round(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir, [1, 2, 3, 4, 5])
            # Row 5 (seat 4) left a Computer: it never gets a hand-over.
            self.turns(run_dir, (1, 0), (1, 1), (1, 2), (1, 3), (1, 5))
            self.poll(monitor)
            self.assertEqual(monitor.take_unseated(), [], "not before the round is whole")
            self.turns(run_dir, (2, 0))
            self.poll(monitor)
            self.assertEqual(monitor.take_unseated(), [4])
            self.assertEqual(monitor.take_unseated(), [], "each once")
            warned = [line for line in lines if line.startswith("⚠ row 5 is not a Hot Seat human")]
            self.assertEqual(len(warned), 1, lines)
            self.assertIn("its decision worker is stopped", warned[0])
            self.turns(run_dir, (2, 1), (3, 0))
            self.poll(monitor)
            self.assertEqual(monitor.take_unseated(), [], "checked once")

    def test_a_seat_gone_from_a_game_picked_up_part_way_is_not_called_a_setup_fault(self) -> None:
        # A resumed game (#6011's check, live 2026-11-28 review): row 5's seat was
        # eliminated before this run began, so it takes no turn and nothing here
        # recorded its end. It is retired as before, in words that fit both cases.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir, [1, 2, 3, 4, 5])
            self.turns(run_dir, (57, 0), (57, 1), (57, 2), (57, 3), (57, 5), (58, 0))
            self.poll(monitor)
            self.assertEqual(monitor.take_unseated(), [4])
            warned = [line for line in lines if line.startswith("⚠ row 5 took no turn 57")]
            self.assertEqual(len(warned), 1, lines)
            self.assertIn("eliminated earlier in this game, or not a Hot Seat human", warned[0])
            self.assertIn("its decision worker is stopped", warned[0])
            self.assertFalse([line for line in lines if "is not a Hot Seat human in this game" in line])
        # One this run saw eliminated: said as such, no warning at all.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir, [1, 2])
            monitor.defeated.add(2)
            self.turns(run_dir, (1, 0), (1, 1), (2, 0))
            self.poll(monitor)
            self.assertEqual(monitor.take_unseated(), [2])
            self.assertIn("row 3: eliminated, so its decision worker is stopped", lines)
            self.assertFalse([line for line in lines if line.startswith("⚠")], lines)

    def test_every_seat_taking_its_turn_is_said_once_and_a_late_start_waits_for_a_whole_round(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir, [1, 2])
            # Attached mid-round 7: round 7 is not whole, round 8 is.
            self.turns(run_dir, (7, 2), (8, 0), (8, 1), (8, 2), (9, 0))
            self.poll(monitor)
            self.assertEqual(monitor.take_unseated(), [])
            self.assertIn("seats verified: every CIVVIS seat (row 2 and row 3) took turn 8 as a Hot Seat human",
                          lines)

    def test_a_human_seat_civvis_does_not_play_is_said_at_once(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir, [1, 2])
            self.turns(run_dir, (1, 0), (1, 1), (1, 2), (1, 3), (2, 0), (2, 1), (2, 2), (2, 3))
            self.poll(monitor)
            foreign = [line for line in lines if "row 4 is a Human seat in this game that CIVVIS does not play" in line]
            self.assertEqual(len(foreign), 1)
            self.assertIn("press Start Turn and play it", foreign[0])
        # A test stub's seat 0 is not such a seat.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir, [1], auto_human="gated")
            self.turns(run_dir, (1, 0), (1, 1), (2, 0))
            self.poll(monitor)
            self.assertFalse([line for line in lines if "does not play" in line])

    def test_a_handed_over_setup_starts_the_workers_with_the_game_and_retires_an_unseated_seat(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            clock = [1000.0]
            started, retired, advised = [], [], []
            script = {1200.0: [{"kind": "hotseat_armed"}],
                      1201.0: [{"kind": "hotseat_turn", "phase": "begin", "player": p, "turn": 1, "human": p == 0}
                               for p in (0, 1, 2)],
                      1202.0: [{"kind": "hotseat_turn", "phase": "begin", "player": 0, "turn": 2, "human": True}]}

            def sleep(seconds: float) -> None:
                clock[0] += seconds
                for at in [at for at in script if at <= clock[0]]:
                    with (root / "hs" / "events.jsonl").open("a") as out:
                        for event in script.pop(at):
                            out.write(json.dumps(event) + "\n")

            class Liveness:
                def alive(self) -> bool:
                    return clock[0] < 1210.0

            class Brains:
                def __init__(self, *a, **k):
                    self.procs = {}

                def start_all(self):
                    started.append(clock[0])

                def retire(self, seat):
                    retired.append(seat)

                def keep_alive(self): pass
                def stop(self): pass

            def set_up(run_dir, args, log):
                args.setup_failed = {"step": "seats", "kinds": ["host", "player", "player", "computer"]}
                return False

            class Bridge:
                def __init__(self, *a, **k): pass
                def pump(self): return 0

            args = game_args(players=4, tag="hs", attach=False, resume_save=None, resume_notes=[],
                             orders_bin=None, stall_seconds=180.0, turns=None, no_notify=True, name=None,
                             genome="stock")
            said = io.StringIO()
            with contextlib.ExitStack() as stack:
                for target, name, value in (
                        (hotseat.signal, "signal", None), (hotseat, "RUN_ROOT", root),
                        (hotseat, "CURRENT", root / "current.json"), (hotseat.gamelock, "release", None),
                        (hotseat, "reset_orders_db", None), (hotseat.modinstall, "uninstall", None),
                        (hotseat, "apply_person_options", None), (hotseat.launcher, "clear_run_logs", None),
                        (hotseat.play, "place_game", None), (hotseat, "fit_on_screen", None),
                        (hotseat, "notify", None), (hotseat.watch, "EventLogBridge", Bridge),
                        (hotseat.watch, "GameLiveness", Liveness), (hotseat, "Brains", Brains)):
                    stack.enter_context(patch.object(target, name) if value is None
                                        else patch.object(target, name, value))
                for target, name, returned in (
                        (hotseat.env, "game_pids", []), (hotseat.gamelock, "acquire", True),
                        (hotseat.gamelock, "operator_halt_description", None),
                        # A real subprocess can poll with our patched sleep and advance
                        # the clock before the player even reaches the staging room.
                        (hotseat, "checkout_revision", "abcd1234"), (hotseat, "engine_blocked", None),
                        (hotseat, "resolve_orders_bin", Path("/bin/sh")), (hotseat, "freeze_binary", Path("/bin/sh")),
                        (hotseat.modinstall, "install", "DLC"), (hotseat, "host_strain", {}),
                        (hotseat.launcher, "launch", argparse.Namespace(pid=4242)),
                        (hotseat.launcher, "wait_for_launched_main_menu", True)):
                    stack.enter_context(patch.object(target, name, return_value=returned))
                for target, name, effect in (
                        (hotseat, "set_up_game", set_up),
                        (hotseat, "not_started_advice",
                         lambda *a: advised.append(clock[0]) or "the staging room is still up"),
                        (hotseat.time, "monotonic", lambda: clock[0]), (hotseat.time, "sleep", sleep)):
                    stack.enter_context(patch.object(target, name, side_effect=effect))
                stack.enter_context(contextlib.redirect_stdout(said))
                self.assertEqual(hotseat.run(args), 0)
            log = (root / "hs" / "hotseat.log").read_text()
            self.assertIn("setup handed to the person: row 4 (Computer): open its list and choose Human", log)
            self.assertIn("1. row 4 (Computer)", said.getvalue())
            self.assertEqual(len(started), 1)
            self.assertGreaterEqual(started[0], 1200.0, "no worker before the game has started")
            self.assertIn("the game has started: CIVVIS takes its seats", log)
            self.assertEqual(retired, [3], "row 4 stayed Civ VI's AI: its worker goes")
            self.assertTrue(advised and 1120.0 <= advised[0] < 1200.0,
                            "the screen is read two minutes into the person's finishing")
            self.assertNotIn("is the game up?", log)


class MenuReadingTest(unittest.TestCase):
    def test_seat_types_are_read_row_by_row(self) -> None:
        rows = hotseat.slot_rows(STAGING, BOUNDS)
        self.assertEqual([r["slot"] for r in rows],
                         ["host", "player", "computer", "computer", "computer"])
        self.assertEqual([r["y"] for r in rows], [443, 470, 495, 521, 547])

    def test_a_misread_seat_word_is_still_that_seat(self) -> None:
        # The first 6-player table (2026-11-27, Small map, window (0, 0, 1710, 1107)):
        # the fifth row's "Computer" read "Comouter" on every reading. Uncounted,
        # it made five seats of six, and ADD PLAYER was pressed for a seventh.
        six = ocr(("Players", 427, 196), ("Team", 627, 194), ("Player 1", 508, 223), ("HOST", 449, 240),
                  ("Player 2", 508, 268), ("Player", 432, 286),
                  ("Random Leader", 508, 313), ("Computer", 442, 331),
                  ("Random Leader", 507, 358), ("Computer", 441, 376),
                  ("Random Leader", 507, 403), ("Comouter", 441, 421),
                  ("Random Leader", 507, 450), ("Computer", 442, 467),
                  ("ADD PLAYER", 857, 505), ("START GAME", 855, 1090))
        rows = hotseat.slot_rows(six, (0, 0, 1710, 1107))
        self.assertEqual([r["slot"] for r in rows],
                         ["host", "player", "computer", "computer", "computer", "computer"])
        self.assertEqual(rows[4]["y"], 421, "the misread row, where it is")
        self.assertTrue(hotseat.slots_match([r["slot"] for r in rows][:2] + ["player"] * 4,
                                            hotseat.wanted_slots(6)))
        for read, want in {"computer": "computer", "comouter": "computer", "compuler": "computer",
                           "plaver": "player", "closad": "closed", "humon": "human",
                           "host": "host", "open": "open",
                           # Short words match exactly only; a name is not a seat.
                           "hast": None, "opan": None, "leader": None, "2": None, "": None,
                           "commuters": None}.items():
            self.assertEqual(hotseat.slot_word(read), want, read)
        # The seat's name line is never a seat type, misread or not.
        self.assertEqual([r["slot"] for r in hotseat.slot_rows(STAGING, BOUNDS)],
                         ["host", "player", "computer", "computer", "computer"])

    def test_a_name_read_as_one_word_is_not_a_seat(self) -> None:
        # Live 2026-12-05 (st-fix-20261206a, staging-1, the fast screen reader):
        # "Player 1" read "Player1", one letter off the seat word "Player". Five
        # seats of four: the last was closed, then the next, and with the
        # host's own line taken for an unread one the room never matched.
        room = ocr(("Players", 191, 419), ("Team", 304, 419), ("Difficulty", 507, 418),
                   ("Player1", 236, 435), ("Trajan", 403, 439), ("Prince", 527, 441),
                   ("Host", 205, 444),
                   ("Random Leader", 237, 460), ("Random Leader", 416, 465), ("Computer", 200, 470),
                   ("Random Leader", 237, 486), ("Random Leader", 416, 491), ("Computer", 201, 496),
                   ("Random Leader", 236, 511), ("Random Leader", 416, 516), ("Computer", 200, 521),
                   ("ADD PLAYER", 433, 541), ("START GAME", 432, 859))
        rows = hotseat.slot_rows(room, BOUNDS)
        self.assertEqual([(r["slot"], r["y"]) for r in rows],
                         [("host", 444), ("computer", 470), ("computer", 496), ("computer", 521)])
        self.assertEqual(hotseat.with_unread_host(room, rows), rows, "and the host's line was read")
        for read in ("player1", "player2", "plaver12", "human3"):
            self.assertIsNone(hotseat.slot_word(read), read)
        # A hotseat human's own row: its name line squeezed too, its type line as ever.
        two = ocr(("Players", 191, 419), ("Player1", 236, 435), ("Host", 205, 444),
                  ("Player2", 236, 460), ("Player", 195, 470), ("ADD PLAYER", 433, 541))
        self.assertEqual([r["slot"] for r in hotseat.slot_rows(two, BOUNDS)], ["host", "player"])

    def test_the_setup_page_is_read_back(self) -> None:
        rows = ocr(("Game Speed", 336, 562), ("Online", 439, 563), ("Map", 350, 576),
                   ("Pangaea", 440, 577), ("Map Size", 342, 590), ("Small", 440, 590))
        self.assertEqual(hotseat.value_beside(rows, "Map"), "Pangaea")
        problems = hotseat.check_host_settings(rows, game_args())
        self.assertEqual(problems, ["Map Size shows 'Small', wanted 'Tiny'"])
        rows[-1] = dict(rows[-1], text="Tiny", norm="tiny")
        self.assertEqual(hotseat.check_host_settings(rows, game_args()), [])


class NearMatchTest(unittest.TestCase):
    """OCR misreads a letter now and then; a label is still found."""

    def test_a_misread_letter_still_finds_the_button(self) -> None:
        # Read on a 1710x1107 MacBook Air (2026-11-19): setup stalled here.
        rows = ocr(("Load Game", 520, 1088), ("Confirm Settinas", 1194, 1088))
        self.assertEqual([r["text"] for r in hotseat.find(rows, "Confirm Settings")],
                         ["Confirm Settinas"])

    def test_an_exact_reading_wins_over_a_near_one(self) -> None:
        rows = ocr(("START GANE", 900, 700), ("START GAME", 900, 740))
        self.assertEqual([r["y"] for r in hotseat.find(rows, "START GAME")], [740])

    def test_short_labels_match_exactly_only(self) -> None:
        rows = ocr(("OR", 10, 10), ("Kong", 10, 30), ("YEA", 10, 50))
        for label in ("OK", "King", "YES"):
            self.assertEqual(hotseat.find(rows, label), [], label)

    def test_a_different_label_is_not_a_misread(self) -> None:
        rows = ocr(("Load Game", 10, 10), ("STAGING ROOM", 10, 30))
        self.assertEqual(hotseat.find(rows, "Load Configuration"), [])
        self.assertEqual(hotseat.find(rows, "START GAME"), [])

    def test_the_setup_page_reads_back_through_a_misread(self) -> None:
        rows = ocr(("Game Speed", 336, 562), ("Onlime", 439, 563), ("Map", 350, 576),
                   ("Pangaea", 440, 577), ("Map Size", 342, 590), ("Tiny", 440, 590))
        self.assertEqual(hotseat.check_host_settings(rows, game_args()), [])


class PersonOptionsTest(unittest.TestCase):
    """A person plays a hotseat game: only the front end's options move."""

    def test_how_the_game_plays_and_looks_stays_theirs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            user = Path(tmp)
            (user / "AppOptions.txt").write_text(
                "PlayIntroVideo 1\nAcceptedUnknownDevice 0\nAcceptedOutdatedDriver 0\n")
            mine = "AutoSaveFrequency 1\nAutoSaveKeepCount 10\nPlayHistoricMomentAnimation 1\n"
            (user / "UserOptions.txt").write_text(mine)
            graphics = "EnableShadows 1\nEnableCloudShadows 1\nVSync 1\n"
            (user / "GraphicsOptions.txt").write_text(graphics)
            with patch.object(hotseat.env, "user_dir", return_value=user), \
                    patch.object(hotseat.env, "game_pids", return_value=[]):
                applied = hotseat.apply_person_options(lambda _message: None)
            self.assertEqual(set(applied), {"AppOptions.txt"})
            self.assertEqual((user / "UserOptions.txt").read_text(), mine)
            self.assertEqual((user / "GraphicsOptions.txt").read_text(), graphics)
            self.assertIn("PlayIntroVideo 0", (user / "AppOptions.txt").read_text())


class ParkUpperLeftTest(unittest.TestCase):
    """Once setup is over the game leaves the setup half for the saved corner."""

    SAVED = (0, 33, 864, 542)

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.options = Path(folder.name) / "AppOptions.txt"

    def draws(self, width: int, height: int) -> None:
        self.options.write_text(f"[Video]\nRenderWidth {width}\n\nRenderHeight {height}\n")

    def park(self, windows, frame=SAVED, settle_s=3.0, **options):
        placed, lines, now = [], [], [0.0]
        seen = iter(windows)

        def sleep(seconds):
            now[0] += seconds

        with patch.object(hotseat.play.window_layout, "frame_for",
                          lambda quadrant, screen: frame if quadrant == "upper-left" else None), \
                patch.object(hotseat.env, "app_options_path", lambda: self.options), \
                patch.object(hotseat.play, "GAME_CONFIGURED", False):
            got = hotseat.park_upper_left(
                lines.append, get_window=lambda: next(seen, None),
                get_desktop=lambda: (1728, 1117), place=placed.append, settle_s=settle_s,
                poll_s=1.0, clock=lambda: now[0], sleep=sleep, **options)
            configured = hotseat.play.GAME_CONFIGURED
        return got, placed, lines, configured

    def test_the_full_left_side_goes_to_the_saved_upper_left_frame(self) -> None:
        got, placed, lines, configured = self.park([(0, 33, 864, 1084), self.SAVED])
        self.assertEqual(got, self.SAVED)
        self.assertEqual(placed, [self.SAVED])
        self.assertTrue(configured)
        self.assertIn("upper-left", lines[0])

    def test_a_resize_while_the_map_loads_is_put_back(self) -> None:
        _, placed, _, _ = self.park([(0, 33, 864, 1084), self.SAVED, (0, 0, 1728, 1117), self.SAVED])
        self.assertEqual(placed, [self.SAVED, self.SAVED])

    def test_recording_display_keeps_the_window_once_play_begins(self) -> None:
        # Series 5 Game 11 started before the minute of setup corrections
        # expired. The recorder moved the window away eight times.
        away = (1728, 1159, 1920, 1108)
        for watch, expected in [(0.5, [self.SAVED]), (None, [self.SAVED, self.SAVED])]:
            table = hotseat.ScriptedTable.__new__(hotseat.ScriptedTable)
            table.args = argparse.Namespace(watch=watch)
            table.nobody_there, table.run_dir, table.log, table.monitor = True, self.options.parent, Mock(), None
            with patch.object(hotseat, "clear_crash_alert"), patch.object(hotseat, "set_up_game", return_value=True), \
                    patch.object(hotseat.threading, "Thread") as thread:
                table.set_up_table()
            options = thread.call_args.kwargs.get("kwargs", {})

            def windows():
                yield (0, 33, 864, 1084)
                table.monitor = argparse.Namespace(turn=-1)
                yield self.SAVED
                table.monitor.turn = 1
                yield away
                yield self.SAVED

            # Report the first turn during a window lookup.
            _, placed, _, _ = self.park(windows(), **options)
            self.assertEqual(placed, expected)

    def test_the_window_is_no_taller_than_the_picture(self) -> None:
        self.draws(3456, 1944)
        got, placed, _, _ = self.park([(0, 33, 864, 1084), (0, 33, 864, 514)])
        self.assertEqual(got, (0, 33, 864, 514))
        self.assertEqual(placed, [(0, 33, 864, 514)])

    def test_a_taller_picture_keeps_the_saved_frame(self) -> None:
        self.draws(3456, 2234)
        self.assertEqual(self.park([(0, 33, 864, 1084), self.SAVED])[0], self.SAVED)

    def test_unreadable_options_keep_the_saved_frame(self) -> None:
        for text in ("", "RenderWidth wide\nRenderHeight 1944\n", "RenderWidth 0\nRenderHeight 0\n"):
            self.options.write_text(text)
            self.assertEqual(self.park([self.SAVED])[0], self.SAVED)

    def test_a_window_already_in_the_corner_is_left_alone(self) -> None:
        _, placed, lines, _ = self.park([(0, 34, 864, 541)])
        self.assertEqual((placed, lines), ([], []))

    def test_no_saved_frame_moves_nothing(self) -> None:
        got, placed, _, configured = self.park([(0, 33, 864, 1084)], frame=None)
        self.assertEqual((got, placed, configured), (None, [], False))


class FitOnScreenTest(unittest.TestCase):
    """A window as tall as the display is lifted until its bottom shows."""

    def fit(self, bounds, screen=(1710, 1107)):
        placed = []
        frame = hotseat.fit_on_screen(get_window=lambda: bounds, get_desktop=lambda: screen,
                                      place=placed.append)
        return frame, placed

    def test_a_full_height_window_under_the_menu_bar_moves_up(self) -> None:
        # Measured 2026-11-19: windowed Civ VI kept 1710x1107 at y=33, and the
        # Confirm Settings row sat below the screen.
        frame, placed = self.fit((0, 33, 1710, 1107))
        self.assertEqual(frame, (0, 0, 1710, 1107))
        self.assertEqual(placed, [(0, 0, 1710, 1107)])

    def test_a_window_that_fits_is_left_alone(self) -> None:
        self.assertEqual(self.fit((0, 33, 1710, 1074)), (None, []))
        self.assertEqual(self.fit((0, 0, 1710, 1107)), (None, []))

    def test_only_as_far_as_needed(self) -> None:
        frame, _ = self.fit((40, 200, 1200, 1000))
        self.assertEqual(frame, (40, 107, 1200, 1000))

    def test_no_window_no_move(self) -> None:
        self.assertEqual(self.fit(None), (None, []))


#: What `civvis_orders` writes first on stderr: its genome (the live game's
#: decider, 0512deb6, asked with the whole live list, 2026-11-28; shortened).
GENOME_LINE = json.dumps({"civ": None, "forced": ["age-closer-2", "recon-replacement"], "kind": "genome",
                          "lane": None, "ledger_withheld": ["war-reinforcement"]})
#: ...and what it says when a `--with` is one it does not know (the same binary).
REFUSED = ('civvis-orders: unknown --with treatment "no-such-tag"; this binary can force: '
           "war-reinforcement, come-ashore, recon-replacement, age-closer-2\n")


class LiveGenomeTest(unittest.TestCase):
    """The live six-player game (hotseat-20261128T031456Z): every seat's
    brain.log said `forced=none`, every why.log the stock genes; 182 of the
    ladder's 285 live tags were off (`recon-replacement` among them: no seat
    built a Scout), and its config held `StalledOperationRelease` false, so a
    stalled Warrior held seat 3 for 7.9 s of the person's wait on turn 15."""

    def test_the_list_is_resolved_as_the_ladders_supervisor_resolves_it(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            repo, local, empty = Path(tmp) / "repo.txt", Path(tmp) / "local", Path(tmp) / "empty"
            repo.write_text("recon-replacement,monument-first\n")
            empty.write_text("")

            def resolve(environ, local_text=None):
                if local_text is None:
                    local.unlink(missing_ok=True)
                else:
                    local.write_text(local_text)
                return hotseat.live_treatments(environ, repo, local)

            self.assertEqual(resolve({}), (["recon-replacement", "monument-first"], "deploy/live-force-on.txt"))
            # A host's own list wins while it is not empty; an empty one is no override.
            self.assertEqual(resolve({}, "chop-for-expansion")[0], ["chop-for-expansion"])
            self.assertEqual(resolve({}, "  \n")[0], ["recon-replacement", "monument-first"])
            # The environment's, and a named file's even when empty (the stock genome).
            self.assertEqual(resolve({"CIVVIS_WITH": "a,b,a"}, "x")[0], ["a", "b"])
            self.assertEqual(resolve({"CIVVIS_WITH_FILE": str(empty)}, "x"), ([], f"CIVVIS_WITH_FILE ({empty})"))
            repo.unlink()
            self.assertEqual(resolve({}), ([], "no live list in this install"))

    @staticmethod
    def decider(*answers):
        """A `civvis_orders` that answers each ask in turn: (exit code, stderr)."""
        asked = []

        def run(command, **_):
            asked.append([word for word in command[3:] if word != "--with"])
            code, stderr = answers[min(len(asked), len(answers)) - 1]
            return argparse.Namespace(returncode=code, stderr=stderr, stdout="")
        return run, asked

    def test_the_decider_is_asked_first_and_keeps_only_what_it_can_play(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run, asked = self.decider((0, GENOME_LINE + "\n"))
            armed = hotseat.armed_treatments(Path("/bin/civvis_orders"), ["age-closer-2", "recon-replacement",
                                                                         "monument-first"], Path(tmp), run)
            self.assertEqual(armed["with"], ["age-closer-2", "recon-replacement", "monument-first"])
            self.assertEqual(armed["forced"], ["age-closer-2", "recon-replacement"], "the decider's own word")
            self.assertEqual(asked, [["age-closer-2", "recon-replacement", "monument-first"]])
            self.assertFalse((Path(tmp) / "genome-check").exists(), "the empty board is cleaned up")
            # A tag this binary does not know would kill every worker at its start.
            # Only the tags it names go: `monument-first` is not in its "can force"
            # list because its deployment genome already plays it, and it is kept.
            held = ('civvis-orders: --with treatment "not-held" is not a ledger-held live treatment or '
                    'held-off opt-in (tag "not-held"); this binary can force: recon-replacement\n')
            run, asked = self.decider((2, REFUSED), (2, held), (0, GENOME_LINE))
            armed = hotseat.armed_treatments(Path("/bin/civvis_orders"),
                                             ["recon-replacement", "no-such-tag", "monument-first", "not-held"],
                                             Path(tmp), run)
            self.assertEqual((armed["with"], armed["dropped"]),
                             (["recon-replacement", "monument-first"], ["no-such-tag", "not-held"]))
            self.assertEqual(asked[-1], ["recon-replacement", "monument-first"])
            # A refusal that never ends is not asked forever.
            run, asked = self.decider((2, REFUSED))
            armed = hotseat.armed_treatments(Path("/bin/x"), ["no-such-tag"] * 1 + ["a"], Path(tmp), run)
            self.assertEqual(armed["with"], [])
            self.assertLessEqual(len(asked), hotseat.MOST_REFUSED)
            # Refused with no list of its own, or not runnable: the stock genome, said.
            run, _ = self.decider((2, "civvis-orders: something else\n"))
            armed = hotseat.armed_treatments(Path("/bin/x"), ["recon-replacement"], Path(tmp), run)
            self.assertEqual(armed["with"], [])
            self.assertIn("the decider refused the list (civvis-orders: something else)", armed["note"])

            def broken(command, **_):
                raise OSError("no such file")
            armed = hotseat.armed_treatments(Path("/bin/x"), ["recon-replacement"], Path(tmp), broken)
            self.assertEqual((armed["with"], armed["dropped"]), ([], ["recon-replacement"]))
            run, _ = self.decider((2, "civvis-orders: --with treatment(s) x already ship in the "
                                      "deployment genome; name at least one\n"))
            self.assertEqual(hotseat.armed_treatments(Path("/bin/x"), ["x"], Path(tmp), run)["with"], [])

    def test_a_decider_the_system_does_not_run_is_said_and_nothing_else_is(self) -> None:
        def ends(code):
            return lambda *_, **__: argparse.Namespace(returncode=code)

        def raises(error):
            def run(*_, **__):
                raise error
            return run
        for runs in (ends(2), ends(0), ends(101), raises(subprocess.TimeoutExpired("x", 1))):
            self.assertIsNone(hotseat.engine_blocked(Path("/bin/civvis_orders"), runs))
        import civvis_play_app as window
        for run, why in ((ends(-9), "stopped at once, signal 9"), (ends(0xC0000022), "stopped at once, 0xC0000022"),
                         (raises(PermissionError(13, "Permission denied")), "error 13"),
                         (raises(OSError(8, "Exec format error")), "error 8")):
            said = hotseat.engine_blocked(Path("/bin/civvis_orders"), run)
            self.assertIn(why, said)
            # The window shows this line as it is, and not the advice for a locked mod folder.
            self.assertEqual(window.failure_kind(said), "other")
            self.assertEqual(window.last_line("[06:01:02] ready\n" + said + "\n"), said)

    @unittest.skipIf(os.name == "nt", "a shell script stands in for the decider")
    def test_no_game_is_set_up_for_a_decider_that_does_not_run(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            decider = root / "civvis_orders"
            decider.write_text("#!/bin/sh\nkill -9 $$\n")
            decider.chmod(0o755)
            places = {"CIV6_INSTALL": "install", "CIV6_USER_DIR": "user", "CIVVIS_GAME_LOCK_DIR": "game.lock",
                      "CIVVIS_OPERATOR_HALT_FILE": "halt.json", "CIVVIS_HOTSEAT_RUNS": "runs",
                      "CIVVIS_PLAYER_MODS_DIR": "player-mods"}
            for name in ("install", "user"):
                (root / name).mkdir()
            done = subprocess.run(
                [sys.executable, str(Path(hotseat.__file__)), "--manual-lobby", "--orders-bin", str(decider)],
                env={**os.environ, "CIVVIS_SCREEN_FREE": "1", **{k: str(root / v) for k, v in places.items()}},
                stdin=subprocess.DEVNULL, capture_output=True, text=True, timeout=120)
            self.assertEqual(done.returncode, 4, done.stdout[-600:] + done.stderr[-600:])
            self.assertIn("did not run civvis_orders, the program that decides", done.stdout)
            self.assertEqual(list((root / "install").rglob("*")), [], "no mod is installed for it")

    def test_every_seats_worker_and_the_mod_play_the_live_arms(self) -> None:
        command = hotseat.brain_command(Path("/r/hs-p2"), Path("/r/o.sqlite"), Path("/r/civvis_orders"),
                                        "culture", ["recon-replacement", "culture-seat-allies"])
        self.assertEqual(command[-4:], ["--with", "recon-replacement", "--with", "culture-seat-allies"])
        with tempfile.TemporaryDirectory() as tmp:
            arms = Path(tmp) / "live-mod-arms.txt"
            arms.write_text("stalled-operation-release\ndebug-timescale-3\npoll-20ms\n")
            with patch.object(hotseat, "MOD_ARMS_FILE", arms):
                live = hotseat.hotseat_config(game_args(genome="live", treatments=["culture-seat-allies"]),
                                              Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
                stock = hotseat.hotseat_config(game_args(genome="stock", treatments=[]),
                                               Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertTrue(live["StalledOperationRelease"])
        self.assertEqual(live["OrdersPeekSeconds"], 0.02)
        # The key a live gene switches on in the mod, as on the ladder (`civ6_play.build_config`).
        self.assertTrue(live["CultureAllies"])
        # The ladder's debug timescale is not a person's game's.
        self.assertIsNone(live["DebugTimeScale"])
        self.assertIsNone(live["DebugTimeScaleAB"])
        self.assertFalse(stock["StalledOperationRelease"])
        self.assertIsNone(stock["OrdersPeekSeconds"])
        self.assertFalse(stock["CultureAllies"])

    def test_the_mod_keys_follow_the_genes_the_decider_ships(self) -> None:
        # Hotseat rhai5-match-20261217T100113Z: the decider shipped
        # `culture-and-religion-race-the-congress` and the mod ran with
        # `LaneCongressRacer` false, so the Religious seat skipped every
        # competition and Aid Request and banked its Favor.
        tag = "culture-and-religion-race-the-congress"
        asked: list[str] = []

        def decider(command, **_):
            named = command[command.index("--with") + 1]
            asked.append(named)
            if named == tag:
                return argparse.Namespace(returncode=2, stdout="", stderr=(
                    f'civvis-orders: --with treatment(s) "{tag}" already ship in the deployment '
                    "genome; name at least one ledger-held live treatment\n"))
            return argparse.Namespace(returncode=0, stdout=GENOME_LINE, stderr="")

        with tempfile.TemporaryDirectory() as tmp:
            binary = Path(tmp) / "civvis_orders"
            binary.write_text("")
            # `live_genome` names the decider it armed, whatever the genome.
            stock = game_args(genome="stock")
            hotseat.live_genome(stock, binary, Path(tmp), lambda line: None)
            self.assertEqual(stock.decider_binary, binary)

            def config(**given):
                with patch.object(hotseat.subprocess, "run", side_effect=decider), \
                        contextlib.redirect_stdout(io.StringIO()):
                    return hotseat.hotseat_config(game_args(**given), Path("/tmp/r"),
                                                  Path("/tmp/r/o.sqlite"))

            live = config(genome="live", treatments=["recon-replacement"], decider_binary=binary)
            self.assertTrue(live["LaneCongressRacer"])
            self.assertIn(tag, asked)
            self.assertNotIn("recon-replacement", asked, "a gene the run arms is not asked")
            # The genes the decider does not ship keep their keys off.
            self.assertFalse(live["ScienceCongressRacer"])
            self.assertFalse(live["CultureAllies"])
            # A table with no decider, and the stock genome, ask nothing.
            asked.clear()
            self.assertFalse(config(genome="live", treatments=[])["LaneCongressRacer"])
            self.assertFalse(config(genome="stock", treatments=[], decider_binary=binary)["LaneCongressRacer"])
            self.assertEqual(asked, [])

    def test_a_run_says_and_keeps_what_its_seats_play_and_an_attach_plays_the_same(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            lines: list[str] = []
            args = game_args(genome="live")
            run, _ = self.decider((2, REFUSED), (0, GENOME_LINE))
            with patch.object(hotseat, "live_treatments",
                              return_value=(["age-closer-2", "recon-replacement", "no-such-tag"],
                                            "deploy/live-force-on.txt")), \
                    patch.object(hotseat, "hotseat_treatments", return_value=[]), \
                    patch.object(hotseat.subprocess, "run", side_effect=run):
                hotseat.live_genome(args, Path("/bin/civvis_orders"), run_dir, lines.append)
            self.assertEqual(args.treatments, ["age-closer-2", "recon-replacement"])
            self.assertIn("decider genome: the live ladder's, from deploy/live-force-on.txt: 2 of 3 listed "
                          "genes armed, 2 of them beyond this decider's deployment genome", lines[0])
            self.assertIn("cannot play 1 listed gene(s), so they are off: no-such-tag", lines[1])
            # What a rated game was against is on its record.
            monitor = hotseat.Monitor(run_dir, "hs", [1], game_args(players=2, name="dev", victories_off=[]),
                                      lambda m: None)
            self.addCleanup(monitor.close)
            record = hotseat.table_record(monitor, args, [1], {})
            self.assertEqual((record["genome"]["genome"], record["genome"]["forced"]),
                             ("live", ["age-closer-2", "recon-replacement"]))
            # A re-attached harness restarts the workers on the same list.
            again = game_args()
            hotseat.kept_genome(again, run_dir)
            self.assertEqual((again.genome, again.treatments), ("live", ["age-closer-2", "recon-replacement"]))
            # A run from before this armed nothing, and its re-attach arms nothing.
            hotseat.kept_genome(again, run_dir / "older")
            self.assertEqual((again.genome, again.treatments), ("stock", []))
            # `--genome stock` asks nothing and arms nothing.
            stock, lines = game_args(genome="stock"), []
            with patch.object(hotseat.subprocess, "run") as asked:
                hotseat.live_genome(stock, Path("/bin/civvis_orders"), run_dir, lines.append)
            asked.assert_not_called()
            self.assertEqual(stock.treatments, [])
            self.assertIn("decider genome: stock", lines[0])

    def test_the_hotseat_only_genes_go_on_top_of_the_ladders(self) -> None:
        # The gameplay lanes' genes for a person's game (findings/for-launcher.md,
        # 2026-11-28): before, `CIVVIS_WITH` was the only way, and it replaces the
        # ladder's whole list.
        with tempfile.TemporaryDirectory() as tmp:
            listed = Path(tmp) / "hotseat-force-on.txt"
            listed.write_text("# a note\nmonument-first  # the ladder has it already\n\n"
                              "gold-buys-the-opening-builder\ngold-buys-the-opening-builder\n"
                              "science-seat-writes-first,taken-settler-is-retaken\n")
            self.assertEqual(hotseat.hotseat_treatments(listed),
                             ["monument-first", "gold-buys-the-opening-builder", "science-seat-writes-first",
                              "taken-settler-is-retaken"])
            self.assertEqual(hotseat.hotseat_treatments(Path(tmp) / "none.txt"), [])
            run_dir, lines, asked = Path(tmp), [], []

            def run(command, **_):
                asked.append([word for word in command[3:] if word != "--with"])
                return argparse.Namespace(returncode=0, stderr="", stdout="")
            args = game_args(genome="live")
            with patch.object(hotseat, "HOTSEAT_FORCE_FILE", listed), \
                    patch.object(hotseat, "live_treatments",
                                 return_value=(["recon-replacement", "monument-first"],
                                               "deploy/live-force-on.txt")), \
                    patch.object(hotseat.subprocess, "run", side_effect=run):
                record = hotseat.live_genome(args, Path("/bin/civvis_orders"), run_dir, lines.append)
            self.assertEqual(args.treatments, ["recon-replacement", "monument-first",
                                               "gold-buys-the-opening-builder", "science-seat-writes-first",
                                               "taken-settler-is-retaken"], "after the ladder's, each once")
            self.assertEqual(record["hotseat"], ["gold-buys-the-opening-builder", "science-seat-writes-first",
                                                 "taken-settler-is-retaken"])
            self.assertEqual(record["source"], "deploy/live-force-on.txt + deploy/hotseat-force-on.txt (3)")
            self.assertIn("from deploy/live-force-on.txt + deploy/hotseat-force-on.txt (3): 5 of 5 listed", lines[0])
            self.assertEqual(args.genome_record["hotseat"], record["hotseat"], "on the game's record")
            self.assertEqual(json.loads((run_dir / hotseat.GENOME_RECORD).read_text())["hotseat"], record["hotseat"])
            # `--genome stock` plays none of it.
            stock = game_args(genome="stock")
            with patch.object(hotseat, "HOTSEAT_FORCE_FILE", listed):
                hotseat.live_genome(stock, Path("/bin/civvis_orders"), run_dir, lines.append)
            self.assertEqual(stock.treatments, [])

    def test_the_shipped_hotseat_list_names_genes_the_decider_registers(self) -> None:
        # A tag the decider does not know is dropped at the start of a game; a tag
        # the ladder already arms is no addition; one family is armed in one version.
        tags = hotseat.hotseat_treatments()
        self.assertTrue(tags, hotseat.HOTSEAT_FORCE_FILE)
        genes = (hotseat.HERE.parent / "src" / "ai" / "advanced" / "genes.rs").read_text(encoding="utf-8")
        registered = set(re.findall(r'Gene \{ tag: "([^"]+)"', genes))
        self.assertEqual([tag for tag in tags if tag not in registered], [], "every tag is a registered gene")
        ladder = hotseat.force_tags(hotseat.LIVE_FORCE_FILE.read_text(encoding="utf-8"))
        self.assertEqual([tag for tag in tags if tag in ladder], [], "none the ladder's list already arms")
        self.assertFalse({"founding-voyage", "founding-voyage-2"} <= set(tags), "one founding-voyage only")

    def test_a_large_free_for_all_plays_its_own_genes_and_drops_the_deciders(self) -> None:
        # large-table-force-on.txt adds; a withheld gene the decider plays by itself
        # (`garrison-under-fire`) needs `--without`, one that is off already does not,
        # and a seat keeps its own lane's gene.
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            off, on, none = root / "off.txt", root / "on.txt", root / "none.txt"
            off.write_text("garrison-under-fire\nmonument-first\nscience-seat-monuments\nsettle-sooner\n")
            on.write_text("naval-recon-2\n")
            none.write_text("")
            asked = []

            def run(command, **_):
                asked.append(command)
                without = [command[i + 1] for i, flag in enumerate(command) if flag == "--without"]
                bad = next((tag for tag in without if tag in ("monument-first", "settle-sooner")), None)
                return argparse.Namespace(
                    returncode=2 if bad else 0, stdout="",
                    stderr=f'civvis-orders: unknown --without treatment "{bad}"; this binary can' if bad else "")

            def armed(**game):
                args = game_args(genome="live", **game)
                with patch.object(hotseat, "LARGE_TABLE_OFF_FILE", off), \
                        patch.object(hotseat, "LARGE_TABLE_FORCE_FILE", on), \
                        patch.object(hotseat, "HOTSEAT_FORCE_FILE", none), \
                        patch.object(hotseat, "live_treatments",
                                     return_value=(["recon-replacement", "monument-first"], "live")), \
                        patch.object(hotseat.subprocess, "run", side_effect=run):
                    return args, hotseat.live_genome(args, Path("/bin/civvis_orders"), root, lambda _: None)

            args, record = armed(players=10, free_for_all=True)
            self.assertEqual(args.treatments, ["recon-replacement", "naval-recon-2"])
            self.assertEqual(args.withheld, ["garrison-under-fire", "science-seat-monuments"])
            self.assertEqual(record["source"], "live + deploy/large-table-force-on.txt (1)"
                                               " - deploy/large-table-force-off.txt (1)")
            again = argparse.Namespace()
            hotseat.kept_genome(again, root)
            self.assertEqual(again.withheld, args.withheld, "--attach restarts the same seats")
            lanes = {"science": ["science-seat-monuments"]}
            self.assertEqual(hotseat.seat_withheld(args.withheld, lanes, "science"), ["garrison-under-fire"])
            self.assertEqual(hotseat.seat_withheld(args.withheld, lanes, "culture"), args.withheld)
            command = hotseat.brain_command(root, root / "o", Path("/bin/x"), "culture", ["a"], withheld=["b"])
            self.assertEqual(command[command.index("--without") + 1], "b")

            asked.clear()
            args, record = armed(players=6, free_for_all=True)
            self.assertEqual((args.treatments, args.withheld), (["recon-replacement", "monument-first"], []))
            self.assertFalse([c for c in asked if "--without" in c])

    def test_a_decider_that_cannot_say_what_it_withholds_withholds_nothing(self) -> None:
        # A refused list would kill the seat's worker for the whole game.
        with tempfile.TemporaryDirectory() as tmp:
            for reply in (argparse.Namespace(returncode=2, stderr="no idea", stdout=""), OSError("gone")):
                run = Mock(side_effect=[reply])
                self.assertEqual(hotseat.withheld_from_decider(
                    Path("/bin/x"), ["a"], ["b"], Path(tmp), run), [])

    def test_a_large_free_for_all_leaves_the_withheld_genes_off(self) -> None:
        # deploy/large-table-force-off.txt: measured at ten players on a Large map,
        # so a six-player table and a team game keep the ladder's whole list.
        with tempfile.TemporaryDirectory() as tmp:
            off, top = Path(tmp) / "off.txt", Path(tmp) / "top.txt"
            off.write_text("# a note\nmonument-first  # why\ntaken-settler-is-retaken\nnot-armed-anyway\n")
            top.write_text("taken-settler-is-retaken\nscience-seat-writes-first\n")
            run_dir, lines = Path(tmp), []

            def run(command, **_):
                return argparse.Namespace(returncode=0, stderr="", stdout="")

            def armed(**game):
                args = game_args(genome="live", **game)
                with patch.object(hotseat, "LARGE_TABLE_OFF_FILE", off), \
                        patch.object(hotseat, "LARGE_TABLE_FORCE_FILE", Path(tmp) / "no-file"), \
                        patch.object(hotseat, "HOTSEAT_FORCE_FILE", top), \
                        patch.object(hotseat, "live_treatments",
                                     return_value=(["recon-replacement", "monument-first"],
                                                   "deploy/live-force-on.txt")), \
                        patch.object(hotseat.subprocess, "run", side_effect=run):
                    return args, hotseat.live_genome(args, Path("/bin/civvis_orders"), run_dir, lines.append)

            args, record = armed(players=10, free_for_all=True)
            self.assertEqual(args.treatments, ["recon-replacement", "science-seat-writes-first"])
            self.assertEqual(record["hotseat"], ["science-seat-writes-first"])
            self.assertEqual(record["source"], "deploy/live-force-on.txt + deploy/hotseat-force-on.txt (2)"
                                               " - deploy/large-table-force-off.txt (2)")
            whole = ["recon-replacement", "monument-first", "taken-settler-is-retaken",
                     "science-seat-writes-first"]
            for game in (dict(players=6, free_for_all=True), dict(players=10, free_for_all=False),
                         dict(players=10)):
                args, record = armed(**game)
                self.assertEqual(args.treatments, whole, game)
                self.assertNotIn("large-table", record["source"])

    def test_the_shipped_large_table_lists_name_registered_genes_once(self) -> None:
        # A misspelt tag turns nothing on or off and says nothing.
        genes = (hotseat.HERE.parent / "src" / "ai" / "advanced" / "genes.rs").read_text(encoding="utf-8")
        registered = set(re.findall(r'Gene \{ tag: "([^"]+)"', genes))
        withheld = hotseat.hotseat_treatments(hotseat.LARGE_TABLE_OFF_FILE)
        played = hotseat.hotseat_treatments(hotseat.LARGE_TABLE_FORCE_FILE)
        self.assertTrue(withheld and played)
        self.assertEqual([tag for tag in withheld + played if tag not in registered], [])
        self.assertEqual(set(withheld) & set(played), set(), "a gene is on or off")

    def test_live_is_the_default_and_stock_is_asked_for(self) -> None:
        for flags, want in (([], "live"), (["--genome", "stock"], "stock")):
            with patch.object(hotseat, "run", side_effect=lambda a: 0) as run, \
                    patch.object(hotseat, "read_current", return_value=None):
                hotseat.main(flags)
            self.assertEqual(run.call_args.args[0].genome, want)


class LaneGenomeTest(unittest.TestCase):
    """A seat's own lane's genes (`deploy/lane-force-on/<lane>.txt`,
    `tools/lane_force.py`) on top of the list every seat plays: a `moonshot`
    seat plays `science.txt`, a `holy` seat does not."""

    def setUp(self) -> None:
        temporary = tempfile.TemporaryDirectory()
        self.addCleanup(temporary.cleanup)
        self.root = Path(temporary.name)
        self.lanes = self.root / "lane-force-on"
        self.lanes.mkdir()
        (self.lanes / "science.txt").write_text(
            "# a note\nresearch-tier-premium  # why\nrecon-replacement\nnot-in-this-build\n"
            "science-seat-allies\n")
        (self.lanes / "culture.txt").write_text("# none yet\n")
        self.asked: list[list[str]] = []

    def run_decider(self, command, **_):
        self.asked.append([word for word in command[3:] if word != "--with"])
        if "not-in-this-build" in command:
            return argparse.Namespace(returncode=2, stdout="", stderr=(
                'civvis-orders: unknown --with treatment "not-in-this-build"; this binary can force: x'))
        return argparse.Namespace(returncode=0, stderr="", stdout="")

    def test_each_lane_file_is_asked_of_the_decider_once_a_run(self) -> None:
        lines: list[str] = []
        lanes = hotseat.lane_genome(Path("/bin/civvis_orders"), ["recon-replacement"], lines.append,
                                    self.lanes, environ={}, policy_path=self.root / "none",
                                    run=self.run_decider)
        self.assertEqual(lanes, {"science": ["research-tier-premium", "science-seat-allies"]},
                         "a lane with no tags adds nothing; a tag every seat plays is not added again")
        self.assertEqual(self.asked, [
            ["recon-replacement", "research-tier-premium", "not-in-this-build", "science-seat-allies"],
            ["recon-replacement", "research-tier-premium", "science-seat-allies"]])
        self.assertEqual(lines[0], f"[lane-force] science lane: 2 of 4 genes from {self.lanes / 'science.txt'} "
                                   "armed on top of the run's list (1 already in it): research-tier-premium, "
                                   "science-seat-allies")
        self.assertEqual(lines[1], "[lane-force] ⚠ not-in-this-build: this decider does not know it or "
                                   "cannot force it")
        # Off on this computer: nothing is asked and nothing armed, and the log says so.
        lines, self.asked = [], []
        self.assertEqual(hotseat.lane_genome(Path("/bin/civvis_orders"), [], lines.append, self.lanes,
                                             environ={"CIVVIS_LANE_FORCE": "0"}, run=self.run_decider), {})
        self.assertEqual(self.asked, [])
        self.assertIn("are NOT armed (CIVVIS_LANE_FORCE=0 in the environment)", lines[0])
        # A frozen bundle built without the directory arms none.
        self.assertEqual(hotseat.lane_genome(Path("/bin/x"), [], lines.append, self.root / "absent",
                                             environ={}), {})

    def test_a_run_records_them_and_each_seat_plays_its_own_lanes(self) -> None:
        args, lines = game_args(genome="live"), []
        run_dir = self.root / "run"
        run_dir.mkdir()
        with patch.object(hotseat, "LANE_FORCE_DIR", self.lanes), \
                patch.object(hotseat, "live_treatments",
                             return_value=(["recon-replacement"], "deploy/live-force-on.txt")), \
                patch.object(hotseat, "hotseat_treatments", return_value=[]), \
                patch.dict(os.environ, {"CIVVIS_LANE_FORCE": "",
                                        "CIVVIS_VERIFICATION_POLICY": str(self.root / "no-policy")}), \
                patch.object(hotseat.subprocess, "run", side_effect=self.run_decider):
            record = hotseat.live_genome(args, Path("/bin/civvis_orders"), run_dir, lines.append)
        science = ["research-tier-premium", "science-seat-allies"]
        self.assertEqual(args.treatments, ["recon-replacement"], "every seat's list is unchanged")
        self.assertEqual(args.lane_treatments, {"science": science})
        self.assertEqual(record["lane_forced"], {"science": science})
        self.assertEqual(args.genome_record["lane_forced"], {"science": science}, "on the game's record")
        self.assertEqual(json.loads((run_dir / hotseat.GENOME_RECORD).read_text())["lane_forced"],
                         {"science": science})
        self.assertIn("decider genome: the live ladder's", lines[0], "said after the list every seat plays")
        self.assertIn("[lane-force] science lane: 2 of 4 genes", lines[1])
        # Each worker: the list every seat plays, then its own lane's.
        with patch.object(hotseat.subprocess, "Popen") as popen, \
                patch.object(hotseat, "stop_stale_worker", return_value=None):
            popen.return_value.pid = 4242
            brains = hotseat.Brains(run_dir, "hs", [1, 2], run_dir / "o.sqlite", Path("/bin/civvis_orders"),
                                    {1: "science", 2: "religious"}, lines.append, treatments=args.treatments)
            brains.lane_treatments = args.lane_treatments
            brains.start_all()
            given = {call.args[0][call.args[0].index("--victory") + 1]:
                     [word for i, word in enumerate(call.args[0]) if call.args[0][i - 1] == "--with"]
                     for call in popen.call_args_list}
        self.assertEqual(given, {"science": ["recon-replacement", *science], "religious": ["recon-replacement"]})
        self.assertIn("1 live genes; seat 1 adds 2 science-lane genes)", lines[-1])
        # The mod's keys are the game's: a lane gene's key is on (`ScienceAllies`).
        with patch.object(hotseat, "MOD_ARMS_FILE", self.root / "no-arms"):
            config = hotseat.hotseat_config(args, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
            plain = hotseat.hotseat_config(game_args(genome="live", treatments=["recon-replacement"]),
                                           Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertTrue(config["ScienceAllies"])
        self.assertFalse(plain["ScienceAllies"])
        # An attach plays the same; a run from before lane files plays none.
        again = game_args()
        hotseat.kept_genome(again, run_dir)
        self.assertEqual((again.treatments, again.lane_treatments), (["recon-replacement"], {"science": science}))
        (run_dir / hotseat.GENOME_RECORD).write_text(json.dumps({"genome": "live", "with": ["x"]}))
        hotseat.kept_genome(again, run_dir)
        self.assertEqual((again.treatments, again.lane_treatments), (["x"], {}))
        # `--genome stock` plays none and asks nothing.
        stock, self.asked = game_args(genome="stock"), []
        with patch.object(hotseat, "LANE_FORCE_DIR", self.lanes), \
                patch.object(hotseat.subprocess, "run", side_effect=self.run_decider):
            record = hotseat.live_genome(stock, Path("/bin/civvis_orders"), run_dir, lines.append)
        self.assertEqual((record["lane_forced"], stock.lane_treatments, self.asked), ({}, {}, []))

    def test_the_lane_lists_are_the_checkout_s_own(self) -> None:
        self.assertEqual(hotseat.LANE_FORCE_DIR, hotseat.DEPLOY_DIR / "lane-force-on")
        self.assertIn("science", hotseat.lane_force.lane_files(hotseat.LANE_FORCE_DIR),
                      "the checkout's own science list")


class RelayTest(unittest.TestCase):
    """The live six-player game (hotseat-20261128T031456Z, turns 1-15): a
    seat's next board reached its decider 523 ms (median) after its last
    answer, one loop pass, and the next seat's first board 1057 ms after, two
    passes; the decider itself answers in 10 ms. The relay now runs every
    20 ms between passes, and nothing else runs more often than it did."""

    class Bridge:
        def __init__(self, clock: list) -> None:
            self.clock, self.at = clock, []

        def pump(self) -> int:
            self.at.append(self.clock[0])
            return 0

    def test_the_log_is_relayed_every_20_ms_through_the_pass(self) -> None:
        clock = [100.0]
        slept: list[float] = []

        def sleep(seconds: float) -> None:
            slept.append(seconds)
            clock[0] += seconds

        bridges = [self.Bridge(clock) for _ in range(6)]
        hotseat.relay_for(bridges, 0.5, clock=lambda: clock[0], sleep=sleep)
        self.assertAlmostEqual(clock[0], 100.5, places=6, msg="the pass keeps its length")
        self.assertLessEqual(max(slept), 0.02 + 1e-9)
        for bridge in bridges:
            self.assertGreaterEqual(len(bridge.at), 25)
            gaps = [b - a for a, b in zip([100.0] + bridge.at, bridge.at)]
            self.assertLessEqual(max(gaps), 0.02 + 1e-9, "no board waits more than 20 ms")

    def test_the_turn_loop_relays_between_its_passes_and_keeps_its_upkeep_cadence(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            config = hotseat.hotseat_config(game_args(players=6, agents=["holy", "tourist", "moonshot",
                                                                          "siege", "jack"], name="dev"),
                                            root / "hs", root / "hs" / "orders.sqlite")
            config["RunTag"] = "hs"
            clock = [1000.0]
            bridges: list = []
            polls, alive_calls, ps_calls = [], [], []
            passes = 8

            def sleep(seconds: float) -> None:
                clock[0] += seconds

            class Liveness:
                def alive(self) -> bool:
                    alive_calls.append(clock[0])
                    return len(alive_calls) <= passes

            def bridge(run_dir, tag):
                made = self.Bridge(clock)
                bridges.append(made)
                return made

            def pids():
                ps_calls.append(clock[0])
                return [4242]

            class Brains:
                def __init__(self, *a, **k): pass
                def start_all(self): pass
                def keep_alive(self): pass
                def stop(self): pass

            # `run` leaves SIGTERM/SIGINT ignored on its way out: not in this process.
            with patch.object(hotseat.signal, "signal"), \
                    patch.object(hotseat, "RUN_ROOT", root), patch.object(hotseat, "CURRENT", root / "current.json"), \
                    patch.object(hotseat.modinstall, "installed_config", return_value=config), \
                    patch.object(hotseat.env, "game_pids", side_effect=pids), \
                    patch.object(hotseat.gamelock, "acquire", return_value=True), \
                    patch.object(hotseat.gamelock, "release"), \
                    patch.object(hotseat.gamelock, "operator_halt_description", return_value=None), \
                    patch.object(hotseat, "resolve_orders_bin", return_value=Path("/bin/sh")), \
                    patch.object(hotseat.watch, "EventLogBridge", side_effect=bridge), \
                    patch.object(hotseat.watch, "GameLiveness", Liveness), \
                    patch.object(hotseat, "Brains", Brains), \
                    patch.object(hotseat.Monitor, "poll", side_effect=lambda: polls.append(clock[0])), \
                    patch.object(hotseat.time, "monotonic", side_effect=lambda: clock[0]), \
                    patch.object(hotseat.time, "sleep", side_effect=sleep), \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(hotseat.run(game_args(attach=True, tag=None, orders_bin=None,
                                                       stall_seconds=180.0, turns=None)), 0)
            self.assertEqual(len(bridges), 6, "the table's own log and one per CIVVIS seat")
            loop_polls = len(polls) - 2           # less catch_up's and the last one
            self.assertEqual(loop_polls, passes + 1, "the monitor reads once a pass")
            self.assertEqual(len(alive_calls), passes + 1, "Civ VI is looked for once a pass")
            self.assertEqual(len(ps_calls), 2, "no `ps` in the loop: the attach check and the cleanup")
            for made in bridges:
                self.assertGreaterEqual(len(made.at), 25 * passes, "the relay runs 25 times a pass")
            self.assertIn("Civ VI has closed", (root / "hs" / "hotseat.log").read_text())


class StaleWorkerTest(unittest.TestCase):
    """A seat never ends up with two decision workers."""

    def test_a_leftover_worker_on_the_seat_is_stopped(self) -> None:
        import subprocess
        with tempfile.TemporaryDirectory() as tmp:
            seat_dir = Path(tmp) / "run-p1"
            seat_dir.mkdir()
            # Stands in for an orphaned `civ6_brain.py --run-dir <seat_dir>`.
            script = Path(tmp) / "civ6_brain.py"
            script.write_text("import time\ntime.sleep(60)\n")
            worker = subprocess.Popen([sys.executable, str(script), "--run-dir", str(seat_dir)])
            try:
                (seat_dir / "brain.pid").write_text(f"{worker.pid}\n")
                self.assertEqual(hotseat.stop_stale_worker(seat_dir, grace_s=2.0), worker.pid)
                self.assertIsNotNone(worker.wait(timeout=5))
            finally:
                if worker.poll() is None:
                    worker.kill()

    def test_a_reused_pid_is_not_touched(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            seat_dir = Path(tmp) / "run-p1"
            seat_dir.mkdir()
            (seat_dir / "brain.pid").write_text(f"{os.getpid()}\n")
            self.assertIsNone(hotseat.stop_stale_worker(seat_dir))

    def test_no_record_no_action(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            self.assertIsNone(hotseat.stop_stale_worker(Path(tmp)))


class DifficultyCellTest(unittest.TestCase):
    def test_each_seat_reads_its_own_difficulty(self) -> None:
        rows = STAGING + ocr(("King", 526, 466), ("Prince", 526, 492), ("Prince", 526, 517))
        cells = hotseat.difficulty_cells(rows, BOUNDS)
        self.assertEqual([c["norm"] for c in cells[:3]], ["prince", "king", "prince"])
        self.assertEqual([c["y"] for c in cells[:3]], [440, 466, 492])

    def test_another_seats_cell_is_not_a_list_entry(self) -> None:
        # Seat 1 already at King; seat 2's list open below it (2026-11-17 frames).
        before = STAGING + ocr(("King", 527, 441), ("Prince", 526, 467),
                               ("Prince", 526, 492), ("Prince", 526, 517))
        cells = hotseat.difficulty_cells(before, BOUNDS)
        listed = before + ocr(("Settler", 526, 479), ("Chieftain", 527, 492),
                              ("Warlord", 527, 504), ("King", 527, 528),
                              ("Emperor", 526, 540))
        picks = hotseat.dropdown_picks(listed, cells, cells[1], "king", 1084)
        self.assertEqual([(p["x"], p["y"]) for p in picks], [(527, 528)])


class RivalDifficultyTest(unittest.TestCase):
    """`--rival-difficulty`: Prince CIVVIS seats against Emperor rivals."""
    PRINCE, EMPEROR = "DIFFICULTY_PRINCE", "DIFFICULTY_EMPEROR"
    YS = (440, 466, 492, 517, 543, 569)

    def table(self, **overrides) -> argparse.Namespace:
        return game_args(**dict(dict(players=6, civvis_seats=3, difficulty=self.PRINCE,
                                     rival_difficulty=self.EMPEROR), **overrides))

    def room(self, words: list[str | None], opened: int | None = None) -> list[dict]:
        rows = [("STAGING ROOM", 720, 300), ("Players", 191, 415), ("ADD PLAYER", 432, 600)]
        rows += [("Host" if i == 0 else "Player" if i < 3 else "Computer", 200, y + 4)
                 for i, y in enumerate(self.YS)]
        rows += [(word, 526, y) for word, y in zip(words, self.YS) if word]
        if opened is not None:
            y = self.YS[opened]
            rows += [(word, 527, y + 12 * i) for i, word in enumerate(
                ("Settler", "Chieftain", "Warlord", "Prince", "King", "Emperor"), 1)]
        return ocr(*rows)

    def play_room(self, words: list[str | None], unread: int = 0):
        """The staging room under `set_difficulties`: a click on a cell opens
        its list, a click on a list entry sets that row."""
        state = dict(words=list(words), opened=None, unread=unread)
        lines: list[str] = []

        def read(run_dir, name, fallback=None):
            shown = list(state["words"])
            if state["unread"]:
                state["unread"] -= 1
                shown[1] = None  # row 2's word was not read this time
            return BOUNDS, self.room(shown, state["opened"])

        def click(log, at):
            x, y = at
            if state["opened"] is None:
                state["opened"] = min(range(6), key=lambda i: abs(self.YS[i] - y))
                return
            word = round((y - self.YS[state["opened"]]) / 12)
            state["words"][state["opened"]] = (None, "Settler", "Chieftain", "Warlord", "Prince",
                                               "King", "Emperor")[word]
            state["opened"] = None

        with patch.object(hotseat, "read_screen", side_effect=read), \
                patch.object(hotseat, "click", side_effect=click), \
                patch.object(hotseat.play.macos_input, "press_key",
                             side_effect=lambda key: state.update(opened=None)), \
                patch.object(hotseat.time, "sleep"):
            done = hotseat.set_difficulties(Path("/tmp/r"), BOUNDS,
                                            hotseat.row_difficulties(self.table()), lines.append)
        return done, state["words"], lines

    def test_only_the_rivals_rows_get_the_rivals_difficulty(self) -> None:
        self.assertEqual(hotseat.row_difficulties(self.table()), [self.PRINCE] * 3 + [self.EMPEROR] * 3)
        self.assertEqual(hotseat.row_difficulties(self.table(rival_difficulty=None)), [self.PRINCE] * 6)
        # A person's table: the last `--firaxis-seats` rows are Civ VI's own AI's.
        self.assertEqual(hotseat.row_difficulties(game_args(
            players=4, firaxis_seats=1, difficulty=self.PRINCE, rival_difficulty=self.EMPEROR)),
            [self.PRINCE] * 3 + [self.EMPEROR])

    def test_the_staging_room_is_set_row_by_row_and_read_back(self) -> None:
        done, words, lines = self.play_room(["Prince"] * 6)
        self.assertTrue(done, lines)
        self.assertEqual(words, ["Prince"] * 3 + ["Emperor"] * 3)
        self.assertIn("each seat at its own Difficulty, verified: Prince, Prince, Prince, Emperor, "
                      "Emperor, Emperor", lines[-1])
        # The room left the other way round by an earlier table.
        self.assertEqual(self.play_room(["Emperor"] * 3 + ["Prince"] * 3)[1],
                         ["Prince"] * 3 + ["Emperor"] * 3)

    def test_an_unread_row_never_passes_its_word_to_its_neighbour(self) -> None:
        # Row 2 unread twice: rows 3 to 6 would each be held to the row above's word.
        done, words, lines = self.play_room(["Prince"] * 3 + ["Emperor"] * 3, unread=2)
        self.assertTrue(done, lines)
        self.assertEqual(words, ["Prince"] * 3 + ["Emperor"] * 3)
        rows = self.room(["Prince", None, "Prince", "Emperor", "Emperor", "Emperor"])
        self.assertIsNone(hotseat.wrong_difficulties(
            rows, BOUNDS, ["prince"] * 3 + ["emperor"] * 3, hotseat.difficulty_cells(rows, BOUNDS)))

    def test_the_table_keeps_both_difficulties_for_a_resume(self) -> None:
        args = self.table(agents=["holy", "tourist", "moonshot"])
        config = hotseat.hotseat_config(args, Path("/tmp/hs"), Path("/tmp/hs/o.sqlite"))
        self.assertEqual((config["PlayerDifficulty"], config["HotseatRivalDifficulty"]),
                         (self.PRINCE, self.EMPEROR))
        for kept in (hotseat.settings_from_config(config), hotseat.table_settings(args, {})):
            self.assertEqual((kept["difficulty"], kept["rival_difficulty"]), (self.PRINCE, self.EMPEROR))
        self.assertIn("rival_difficulty", hotseat.SAVE_OWN)
        self.assertIn("Prince, Prince, Prince, Emperor, Emperor, Emperor",
                      hotseat.setup_help({"step": "difficulty"}, args)[0])
        # A Firaxis row is raised over its own Difficulty's level, not the CIVVIS seats'.
        with self.assertRaisesRegex(ValueError, "DIFFICULTY_EMPEROR already plays at level 2"):
            hotseat.firaxis_cheat_levels(self.table(firaxis_cheat_level=[2]))

    def test_a_running_game_at_other_difficulties_stops_the_table(self) -> None:
        def fault(args, read):
            with tempfile.TemporaryDirectory() as tmp:
                monitor = hotseat.Monitor(Path(tmp), "hs", [0, 1, 2], args, lambda m: None)
                monitor.read_back_difficulties(0, {"player_difficulties": read} if read else {})
                monitor.close()
                return monitor.setup_fault, monitor.difficulties
        asked = [self.PRINCE] * 3 + [self.EMPEROR] * 3
        self.assertEqual(fault(self.table(), asked), (None, asked))
        self.assertIn("asked for DIFFICULTY_PRINCE", fault(self.table(), [self.PRINCE] * 6)[0])
        self.assertIn("unread", fault(self.table(), None)[0])
        # A table with one difficulty is recorded, never stopped over it.
        self.assertEqual(fault(self.table(rival_difficulty=None), asked), (None, asked))

    def test_a_league_table_stops_unless_the_game_says_it_is_one(self) -> None:
        def fault(league, event):
            with tempfile.TemporaryDirectory() as tmp:
                monitor = hotseat.Monitor(Path(tmp), "hs", [0, 1, 2], self.table(league=league), lambda m: None)
                monitor.read_back_league(0, event)
                monitor.close()
                return monitor.setup_fault
        on = {**dict.fromkeys(hotseat.cpl.LEAGUE_SIGNS, True), "disasters": 1}
        self.assertIsNone(fault("ffa", on))
        self.assertIn("no_barbarians", fault("ffa", {**on, "no_barbarians": None}))
        self.assertIn("bbg", fault("ffa", {}))
        self.assertIn("disaster intensity 1", fault("ffa", {**on, "disasters": None}))
        self.assertIsNone(fault(None, {}))

    def test_a_league_table_is_unattended_and_stays_one_on_a_resume(self) -> None:
        config = hotseat.hotseat_config(self.table(league="ffa"), Path("/tmp/hs"), Path("/tmp/hs/o.sqlite"))
        self.assertEqual(config["League"], "ffa")
        self.assertEqual(hotseat.settings_from_config(config)["league"], "ffa")
        self.assertIn("league", hotseat.SAVE_OWN)
        self.assertNotIn("League", hotseat.hotseat_config(self.table(), Path("/tmp/hs"), Path("/tmp/hs/o.sqlite")))
        with patch.object(hotseat.cpl, "problem", return_value=None):
            self.assertIsNone(hotseat.league_problem(self.table(league="ffa")))
            self.assertIn("unattended", hotseat.league_problem(self.table(league="ffa", civvis_seats=None)))

    def test_a_screen_read_by_quarters_has_every_line_once(self) -> None:
        window = (0, 40, 1000, 800)
        # Text, and where it stands: one in a corner, one on the line between two
        # quarters, one where all four meet.
        lines = [("Hot Seat", 100, 100), ("Computer", 300, 440), ("Pangaea", 500, 440)]

        def recognize(shot, area):
            return [{"text": text, "at": (x / 1000, y / 840)} for text, x, y in lines
                    if area[0] <= x <= area[0] + area[2] and area[1] <= y <= area[1] + area[3]]
        with tempfile.TemporaryDirectory() as tmp, \
                patch.object(hotseat.play, "game_window", return_value=window), \
                patch.object(hotseat.play, "screenshot", return_value=True), \
                patch.object(hotseat.play, "desktop_size", return_value=(1000, 840)), \
                patch.object(hotseat.play, "_observation_point", side_effect=lambda o: o["at"]), \
                patch.object(hotseat.play, "recognize_once", side_effect=recognize) as reads:
            for on, looks in ((False, 1), (True, 4)):
                reads.reset_mock()
                with patch.dict(hotseat.READ_QUARTERS, {"on": on}):
                    _, rows = hotseat.read_screen(Path(tmp), "look")
                self.assertEqual(sorted(r["text"] for r in rows), sorted(t for t, _, _ in lines))
                self.assertEqual(reads.call_count, looks)

    def test_ten_seats_fit_a_large_map(self) -> None:
        parsed = hotseat.build_parser("x\ny", "--manual-lobby").parse_args(
            ["--players", "10", "--map-size", "MAPSIZE_LARGE", "--league", "ffa"])
        self.assertEqual((parsed.players, parsed.map_size, parsed.league), (10, "MAPSIZE_LARGE", "ffa"))

    def test_it_needs_a_row_civ_vis_own_ai_plays(self) -> None:
        for command in (["--players", "4", "--civvis-seats", "4"], ["--players", "4"]):
            with patch.object(hotseat, "run") as run, patch.object(hotseat, "read_current", return_value=None), \
                    patch("builtins.print"), patch("sys.stderr"):
                try:
                    code = hotseat.main([*command, "--rival-difficulty", self.EMPEROR])
                except SystemExit as stopped:
                    code = stopped.code
                self.assertTrue(code)
                run.assert_not_called()


class MonitorTest(unittest.TestCase):
    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.run_dir = Path(tmp.name)
        self.lines: list[str] = []
        self.monitor = hotseat.Monitor(self.run_dir, "hs", [1, 2, 3], game_args(),
                                       lambda m: self.lines.append(m))
        self.addCleanup(self.monitor.close)

    def base(self, **event) -> None:
        with (self.run_dir / "events.jsonl").open("a") as out:
            out.write(json.dumps(dict(event, run="hs")) + "\n")

    def test_turns_are_followed_from_the_mods_events(self) -> None:
        with patch.object(hotseat, "notify") as notified, patch("builtins.print"):
            self.base(kind="hotseat_turn", phase="begin", player=0, turn=4, human=True)
            self.monitor.poll()
            self.assertEqual((self.monitor.active, self.monitor.active_human), (0, True))
            notified.assert_not_called()  # --no-notify
            self.assertTrue(any("your turn" in line for line in self.lines))
            self.assertFalse(self.monitor.stalled(0.0), "a human turn never stalls")
            self.base(kind="hotseat_turn", phase="end", player=0, turn=4, human=True)
            self.base(kind="hotseat_turn", phase="begin", player=1, turn=4, human=False)
            self.monitor.poll()
            self.assertEqual(self.monitor.active, 1)
            self.assertTrue(self.monitor.stalled(-1.0))
            self.base(kind="hotseat_turn", phase="end", player=1, turn=4, human=False)
            self.monitor.poll()
        self.assertIsNone(self.monitor.active)
        self.monitor.timings.flush()
        rows = [json.loads(l) for l in (self.run_dir / "turns.jsonl").read_text().splitlines()]
        self.assertEqual([(r["player"], r["human"]) for r in rows], [(0, True), (1, False)])
        self.assertIsNotNone(rows[1]["seconds"])

    def test_a_seats_turn_record_is_counted(self) -> None:
        seat_dir = self.run_dir / "hs-p2"
        seat_dir.mkdir()
        with (seat_dir / "events.jsonl").open("a") as out:
            out.write(json.dumps({"kind": "turn", "turn": 3, "orders_applied": 7,
                                  "orders_source": "civvis", "cities": 1, "units": 4}) + "\n")
            out.write(json.dumps({"kind": "found", "turn": 3}) + "\n")
        self.monitor.poll()
        stats = self.monitor.stats[2]
        self.assertEqual((stats["turns"], stats["orders_applied"], stats["found"]), (1, 7, 1))
        self.assertEqual(stats["last"]["orders_source"], "civvis")


class NoSilentGiveUpTest(unittest.TestCase):
    """Places the harness used to give up, or warn, without a word a person
    could act on."""

    class Proc:
        def __init__(self, code):
            self.returncode = code

        def poll(self):
            return self.returncode

    def test_a_worker_that_keeps_dying_is_restarted_later_each_time_then_said_to_be_down(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            lines: list[str] = []
            brains = hotseat.Brains(Path(tmp), "hs", [3], Path(tmp) / "o.sqlite", Path("/bin/x"),
                                    "science", lines.append)
            seat_dir = brains.seat_dir(3)
            seat_dir.mkdir(parents=True)
            (seat_dir / "brain.log").write_text("[brain] up\ncivvis-orders: unknown --with treatment \"x\"\n")
            starts: list[float] = []
            clock = [0.0]

            def start(seat):
                starts.append(clock[0])
                brains.procs[seat] = self.Proc(2)

            brains.procs[3] = self.Proc(2)
            with patch.object(brains, "start", side_effect=start):
                for _ in range(4000):
                    brains.keep_alive(clock=lambda: clock[0])
                    clock[0] += 0.5
            self.assertEqual(len(starts), hotseat.WORKER_RESTARTS)
            gaps = [b - a for a, b in zip(starts, starts[1:])]
            self.assertTrue(all(b >= a for a, b in zip(gaps, gaps[1:])), "never sooner than the last wait")
            self.assertGreaterEqual(gaps[-1], hotseat.WORKER_BACKOFF_MAX_S)
            self.assertIn('its last words: civvis-orders: unknown --with treatment "x"', lines[0])
            down = [line for line in lines if "is left down" in line]
            self.assertEqual(len(down), 1, "said once")
            self.assertIn("plays the mod's stand-in ladder, not CIVVIS", down[0])
            self.assertIn(str(seat_dir / "brain.log"), down[0])

    def test_a_missed_start_turn_says_whose_screen_to_press(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            lines: list[str] = []
            monitor = hotseat.Monitor(Path(tmp), "hs", [1, 2], game_args(players=3, agents=["holy", "tourist"]),
                                      lines.append)
            self.addCleanup(monitor.close)
            for seat in (0, 2):
                monitor.on_base({"kind": "hotseat_start_turn", "pressed": False, "player": seat})
            self.assertEqual(lines, ["⚠ could not press Start Turn for seat 0: press it on your hand-over screen",
                                     "⚠ could not press Start Turn for seat 2: its hand-over screen is waiting; "
                                     "press Start Turn there for CIVVIS CultureShock (seat 2)"])

    def test_the_report_counts_every_frames_orders(self) -> None:
        # The live game: 235 orders applied, 33 of them on a turn's later frames,
        # which the turn rows' `orders_applied` (its first frame) leaves out.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            lines: list[str] = []
            monitor = hotseat.Monitor(run_dir, "hs", [1], game_args(players=2), lines.append)
            self.addCleanup(monitor.close)
            (run_dir / "hs-p1").mkdir()
            with (run_dir / "hs-p1" / "events.jsonl").open("a") as out:
                for event in ({"kind": "orders", "applied": 3}, {"kind": "orders", "applied": 2},
                              {"kind": "turn", "turn": 5, "orders_applied": 3, "orders_source": "civvis"}):
                    out.write(json.dumps(event) + "\n")
            monitor.poll()
            self.assertIn("turn 5: CIVVIS jack 1 (seat 1) — 3 opening orders applied (civvis)", lines[0])
            report = hotseat.smoke_report(monitor, lines.append)
            self.assertEqual(report["seats"]["1"]["orders_all"], 5)
            self.assertIn("5 orders applied", lines[-1])


class ResumeTest(unittest.TestCase):
    def test_the_newest_hotseat_save_is_staged_under_one_name(self) -> None:
        import os
        with tempfile.TemporaryDirectory() as tmp:
            saves = Path(tmp)
            (saves / "auto").mkdir()
            old = saves / "hotseat-x-T010.Civ6Save"
            new = saves / "auto" / "AutoSave_0012.Civ6Save"
            old.write_text("old")
            new.write_text("new")
            os.utime(old, (1, 1))
            self.assertEqual(hotseat.newest_save(saves), new)
            staged = hotseat.stage_save(new, saves)
            self.assertEqual(staged.name, "civvis-hotseat-resume.Civ6Save")
            self.assertEqual(staged.read_text(), "new")
            # The staged copy is never itself "the newest save".
            os.utime(staged, (10 ** 10, 10 ** 10))
            self.assertEqual(hotseat.newest_save(saves), new)

    def test_a_crash_alert_over_the_saves_is_cleared_and_the_save_loads(self) -> None:
        # rhai5-ffa-20261229T191612Z, turn 90: "Civilization VI quit unexpectedly"
        # covered the names in the Load Game list, and five looks found no save.
        bounds, alert, log = (0, 0, 1728, 1117), [True], []

        def read(run_dir, name):
            def row(text, x, y):
                return {"text": text, "x": x, "y": y, "norm": hotseat._norm(text)}

            if name == "load-open":
                return bounds, [row("Load Game", 421, 914)]
            if name.endswith("-after"):
                return bounds, [row("STAGING ROOM", 750, 218)]
            hidden = "rhai5-ffa-20261229T1" if alert else hotseat.RESUME_STEM
            return bounds, [row(hidden, 593, 340)]

        def dismiss(*, crashes_only=False):
            self.assertTrue(crashes_only)
            report = [{"action": "Ignore", "dismissed": True}] if alert else []
            alert.clear()
            return report

        with patch.object(hotseat, "read_screen", side_effect=read), \
                patch.object(hotseat.computer_control, "dismiss_modals", side_effect=dismiss), \
                patch.object(hotseat.play, "screenshot"), \
                patch.object(hotseat.play, "_observed_label_points", return_value=[(601, 1000)]), \
                patch.object(hotseat, "click"), patch.object(hotseat.time, "sleep"):
            self.assertTrue(hotseat.load_saved_game(Path("run"), bounds, log.append))
        self.assertEqual([line for line in log if "crash alert" in line],
                         ["[setup] a crash alert was over the game: Ignore"])

    def test_a_setup_goes_on_when_crash_alerts_cannot_be_looked_for(self) -> None:
        log = []
        with patch.object(hotseat.computer_control, "dismiss_modals",
                          side_effect=OSError("no Accessibility")):
            hotseat.clear_crash_alert(log.append)
        self.assertEqual(log, ["[setup] crash alerts could not be looked for: no Accessibility"])

    def test_an_older_save_is_staged_as_the_newest_save(self) -> None:
        # trade-live-2b (2026-11-28 04:35): `--resume .../hotseat-20261128T045523Z-T030`
        # staged a copy that kept the save's own time (23:38 the night before);
        # the Load Game list, sorted by Last Modified, showed 23 newer saves above
        # it and `load_saved_game` never found the row.
        import os
        with tempfile.TemporaryDirectory() as tmp:
            saves = Path(tmp)
            old = saves / "hotseat-20261128T045523Z-T030.Civ6Save"
            old.write_text("the game to go on with")
            os.utime(old, (1000, 1000))
            others = [saves / f"check-{i:02d}-T010.Civ6Save" for i in range(23)]
            others += [saves / "auto" / "AutoSave_0030.Civ6Save", saves / "quick" / "quicksave.Civ6Save"]
            for i, path in enumerate(others):
                path.parent.mkdir(exist_ok=True)
                path.write_text(path.name)
                os.utime(path, (2000 + i, 2000 + i))
            staged = hotseat.stage_save(old, saves)
            self.assertEqual(staged.read_text(), "the game to go on with")
            listed = sorted(saves.glob("*.Civ6Save"), key=lambda p: p.stat().st_mtime, reverse=True)
            self.assertEqual(listed[0], staged)
            self.assertGreater(staged.stat().st_mtime,
                               max(p.stat().st_mtime for p in [old] + others))
            # The save itself is not touched, and a bare `--resume` still means it
            # or a newer save, never the staged copy.
            self.assertEqual(old.stat().st_mtime, 1000)
            self.assertEqual(hotseat.newest_save(saves), others[-1])

    def test_the_staged_copy_is_newest_even_beside_a_save_dated_ahead_of_the_clock(self) -> None:
        # A save copied in from a Mac whose clock runs ahead, or staged again
        # from the staged copy itself: still the top row.
        import os
        with tempfile.TemporaryDirectory() as tmp:
            saves = Path(tmp)
            ahead = saves / "copied-in-T050.Civ6Save"
            ahead.write_text("ahead")
            # 2096 (10 ** 10 s is past the 64-bit nanosecond times APFS keeps).
            os.utime(ahead, (4 * 10 ** 9, 4 * 10 ** 9))
            old = saves / "hotseat-x-T010.Civ6Save"
            old.write_text("old")
            os.utime(old, (1000, 1000))
            staged = hotseat.stage_save(old, saves)
            self.assertGreater(staged.stat().st_mtime, ahead.stat().st_mtime)
            os.utime(staged, (500, 500))
            self.assertEqual(hotseat.stage_save(staged, saves), staged)
            self.assertEqual(staged.read_text(), "old")
            self.assertGreater(staged.stat().st_mtime, ahead.stat().st_mtime)

    def test_a_quicksave_is_a_save_to_go_on_from(self) -> None:
        # The live six-player game of 2026-11-28 made Saves/Hotseat/quick/quicksave
        # at 21:44, newer than every autosave: the save its person means.
        import os
        with tempfile.TemporaryDirectory() as tmp:
            saves = Path(tmp)
            for name, stamp in (("auto/AutoSave_0016.Civ6Save", 100), ("quick/quicksave.Civ6Save", 200),
                                ("hotseat-x-T010.Civ6Save", 50)):
                (saves / name).parent.mkdir(exist_ok=True)
                (saves / name).write_text(name)
                os.utime(saves / name, (stamp, stamp))
            self.assertEqual([p.name for p in hotseat.hotseat_saves(saves)],
                             ["quicksave.Civ6Save", "AutoSave_0016.Civ6Save", "hotseat-x-T010.Civ6Save"])
            self.assertEqual(hotseat.newest_save(saves).name, "quicksave.Civ6Save")


#: The live six-player game's installed config (hotseat-20261128T031456Z/config.json,
#: 2026-11-28), the keys a resume reads.
LIVE_6P = {
    "RunTag": "hotseat-20261128T031456Z", "Hotseat": True, "HotseatSeats": [1, 2, 3, 4, 5],
    "HotseatHumanSeats": [0], "HotseatStubSeats": [],
    "HotseatNames": {"1": "CIVVIS HolyRoller", "2": "CIVVIS TouristTrap", "3": "CIVVIS MoonshotMaven",
                     "4": "CIVVIS SiegeTheDay", "5": "CIVVIS JackOfAllTrades"},
    "HotseatSeatAgents": {"1": "holy", "2": "tourist", "3": "moonshot", "4": "siege", "5": "jack"},
    "HotseatPersonName": "dev", "HotseatPlayers": 6, "HotseatSaveEvery": 10,
    "HotseatSaveName": "hotseat-20261128T031456Z", "HotseatCover": True, "HotseatAutoStart": True,
    "HotseatCoverQueue": True, "HotseatCoverSound": "music", "HotseatCoverTimer": True,
    "PlayerDifficulty": "DIFFICULTY_PRINCE", "Difficulty": "DIFFICULTY_PRINCE",
    "Leader": "LEADER_GILGAMESH", "HumanPlayers": 6, "MapScript": "Continents.lua",
    "MapSize": "MAPSIZE_SMALL", "GameSpeed": "GAMESPEED_ONLINE", "MaxTurns": 250,
    "VictoryLane": "civvis", "VictoriesOff": [], "HotseatStarted": "2026-11-28T03:14:56Z",
    "HotseatRevision": "0512deb6"}
#: An evening rehearsal on the same Mac (smoke-6p-20261128T0244Zb): the test stub in seat 0.
SMOKE_6P = dict(LIVE_6P, RunTag="smoke-6p-20261128T0244Zb", HotseatStubSeats=[0],
                HotseatPersonName="", HotseatStarted="2026-11-28T02:44:00Z")


def fake_save(path: Path, *names: str, stamp: float) -> Path:
    """A save as Civ VI writes one, for what a resume reads of it: the names
    its seats carry, in among compressed bytes (in the live game's saves
    "CIVVIS HolyRoller" stands at byte 39729 and "dev" at 57232, and the mod's
    own "CIVVIS Control" ahead of them)."""
    import os
    import random
    filler = random.Random(7)
    body = bytearray(b"CIV6" + b'{"CIVVIS Control":[]}')
    for name in names:
        body += bytes(filler.randrange(256) for _ in range(4000)) + name.encode() + b"\x00"
    path.parent.mkdir(parents=True, exist_ok=True)
    path.write_bytes(bytes(body))
    os.utime(path, (stamp, stamp))
    return path


class ResumeRestoresTheGameTest(unittest.TestCase):
    """A resumed run is a fresh harness. Before 2026-11-28 a bare `--resume`
    of the person's six-player game (dev as Gilgamesh against holy, tourist,
    moonshot, siege and jack) would have been played as the wrapper's duel
    defaults with jack on its one CIVVIS seat, no name, and no record."""

    PERSON_SAVE_NAMES = ("CIVVIS HolyRoller", "CIVVIS JackOfAllTrades", "CIVVIS SiegeTheDay", "dev",
                         "CIVVIS TouristTrap", "CIVVIS MoonshotMaven")

    def setUp(self) -> None:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        self.root = Path(tmp.name) / "runs"
        self.saves = Path(tmp.name) / "Saves" / "Hotseat"
        self.saves.mkdir(parents=True)
        for target, value in ((hotseat, "RUN_ROOT"), (hotseat, "HOTSEAT_SAVES")):
            patcher = patch.object(target, value, self.root if value == "RUN_ROOT" else self.saves)
            patcher.start()
            self.addCleanup(patcher.stop)

    def a_run(self, config: dict, stamp: float, **files) -> Path:
        import os
        run_dir = self.root / config["RunTag"]
        run_dir.mkdir(parents=True)
        (run_dir / "config.json").write_text(json.dumps(config))
        os.utime(run_dir / "config.json", (stamp, stamp))
        for name, payload in files.items():
            (run_dir / name).write_text(json.dumps(payload))
        return run_dir

    def resumed(self, *flags: str) -> argparse.Namespace:
        with patch.object(hotseat, "run", side_effect=lambda a: 0) as run, \
                patch.object(hotseat, "read_current", return_value=None), \
                patch.object(hotseat, "strongest_agent", return_value="holy"):
            self.assertEqual(hotseat.main(list(flags)), 0)
        return run.call_args.args[0]

    def test_free_for_all_is_a_property_of_the_saved_game(self) -> None:
        fresh = self.resumed("--players", "6", "--civvis-seats", "3", "--free-for-all")
        self.assertTrue(fresh.free_for_all)
        self.a_run(dict(LIVE_6P, HotseatFreeForAll=True), 1000)
        fake_save(self.saves / "auto" / "AutoSave_0016.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        restored = self.resumed("--resume")
        self.assertTrue(restored.free_for_all)
        cfg = hotseat.hotseat_config(restored, self.root, self.root / "orders.sqlite")
        self.assertFalse(cfg["HotseatFellowSeats"])
        self.assertFalse(cfg["HotseatSeatsNeverWar"])

    def test_a_bare_resume_plays_the_game_the_save_is_of(self) -> None:
        self.a_run(LIVE_6P, 1000)
        fake_save(self.saves / "auto" / "AutoSave_0016.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        # Exactly what the wrapper sends for `civ6-hotseat.sh --resume`.
        args = self.resumed("--players", "2", "--map-size", "MAPSIZE_DUEL", "--resume")
        self.assertEqual(args.resume_save.name, "AutoSave_0016.Civ6Save")
        self.assertEqual((args.players, args.map, args.map_size, args.speed, args.difficulty),
                         (6, "Continents.lua", "MAPSIZE_SMALL", "GAMESPEED_ONLINE", "DIFFICULTY_PRINCE"))
        self.assertEqual(args.agents, ["holy", "tourist", "moonshot", "siege", "jack"])
        self.assertEqual((args.name, args.leader, args.max_turns, args.victories_off), ("dev", "LEADER_GILGAMESH", 250, []))
        self.assertEqual(hotseat.seat_lanes(args, hotseat.jack_seats(args.players)),
                         {1: "religious", 2: "culture", 3: "science", 4: "domination", 5: "civvis"})
        self.assertEqual(hotseat.person_name(args), "dev", "recorded for the people's Elo")
        self.assertEqual(args.resumed["started"], "2026-11-28T03:14:56Z")
        said = "\n".join(args.resume_notes)
        self.assertIn("the game of hotseat-20261128T031456Z", said)
        self.assertIn("seat 1 holy, seat 2 tourist, seat 3 moonshot, seat 4 siege, seat 5 jack", said)
        self.assertIn("dev as LEADER_GILGAMESH, recorded for the people's Elo", said)
        self.assertIn("not used, the save decides them: --players 2 (the game has 6); "
                      "--map-size MAPSIZE_DUEL (the game has MAPSIZE_SMALL)", said)

    def test_a_resumed_check_game_takes_the_stand_in_deals(self) -> None:
        # Live trade-live-2 (2026-11-28): `--resume` reads the command line again
        # through `typed_options`, where an `append` flag raised.
        self.a_run(LIVE_6P, 1000)
        fake_save(self.saves / "hotseat-20261128T031456Z-T010.Civ6Save", stamp=2000)
        args = self.resumed("--resume", "--auto-human", "gated", "--stand-in-deal",
                            "11:*:PROPOSE;give=GOLD=25;get= 13:2:PROPOSE;give=GOLD=5;get=",
                            "--stand-in-deal-answer", "ACCEPT", "--stand-in-deal-hold", "6")
        config = hotseat.hotseat_config(args, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual([row["turn"] for row in config["StandInDeals"]], [11, 13])
        self.assertEqual((config["StandInDealAnswer"], config["StandInDealHoldSeconds"]), ("ACCEPT", 6.0))

    def test_what_is_asked_again_wins_and_the_saves_own_table_does_not_change(self) -> None:
        self.a_run(LIVE_6P, 1000)
        fake_save(self.saves / "hotseat-20261128T031456Z-T010.Civ6Save", stamp=2000)
        args = self.resumed("--resume", "--agents", "jack,jack,jack,jack,jack", "--no-cover-timer",
                            "--duel", "--leader", "LEADER_SALADIN")
        self.assertEqual(args.agents, ["jack"] * 5)
        self.assertTrue(args.no_cover_timer)
        # The name, the cover and the save cadence come back as they were.
        self.assertEqual((args.name, args.no_cover, args.cover_sound, args.save_every), ("dev", False, "music", 10))
        # The leader and the table are the save's: --duel and --leader cannot change them.
        self.assertEqual((args.players, args.map_size, args.leader), (6, "MAPSIZE_SMALL", "LEADER_GILGAMESH"))
        said = "\n".join(args.resume_notes)
        self.assertIn("as asked now: --agents, --no-cover-timer", said)
        self.assertIn("--leader LEADER_SALADIN (the game has LEADER_GILGAMESH)", said)
        self.assertIn("--duel (the game has 6 players on MAPSIZE_SMALL)", said)

    def test_an_autosave_is_the_game_of_the_run_that_was_playing_when_it_was_written(self) -> None:
        person = self.a_run(LIVE_6P, 1000)
        # A rehearsal started before the person's run, one after the save, and
        # one between whose game never got going (no save names its seats).
        self.a_run(dict(SMOKE_6P, RunTag="smoke-before"), 500)
        self.a_run(dict(SMOKE_6P, RunTag="smoke-after"), 3000)
        self.a_run(dict(LIVE_6P, RunTag="failed-setup", HotseatNames={"1": "CIVVIS jack 1"},
                        HotseatSeatAgents={}), 1500)
        save = fake_save(self.saves / "auto" / "AutoSave_0016.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        self.assertEqual(hotseat.save_run(save), person)
        # A save the mod made says its run outright.
        tagged = fake_save(self.saves / "smoke-after-T010.Civ6Save", stamp=4000)
        self.assertEqual(hotseat.save_run(tagged), self.root / "smoke-after")

    def test_a_persons_resume_passes_over_a_rehearsals_newer_save(self) -> None:
        self.a_run(LIVE_6P, 1000)
        self.a_run(SMOKE_6P, 3000)
        fake_save(self.saves / "quick" / "quicksave.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        fake_save(self.saves / "smoke-6p-20261128T0244Zb-T010.Civ6Save", "Test stub", stamp=4000)
        fake_save(self.saves / "auto" / "AutoSave_0001.Civ6Save", "Test stub",
                  *self.PERSON_SAVE_NAMES[:3], *self.PERSON_SAVE_NAMES[4:], stamp=3500)
        args = self.resumed("--resume")
        self.assertEqual(args.resume_save.name, "quicksave.Civ6Save")
        self.assertEqual(args.name, "dev")
        said = "\n".join(args.resume_notes)
        self.assertIn("passed over smoke-6p-20261128T0244Zb-T010.Civ6Save", said)
        self.assertIn("passed over AutoSave_0001.Civ6Save", said)
        # A test's command takes the newest save, whoever's it is; so does a path.
        self.assertEqual(self.resumed("--resume", "--auto-human", "gated").resume_save.name,
                         "smoke-6p-20261128T0244Zb-T010.Civ6Save")
        given = str(self.saves / "smoke-6p-20261128T0244Zb-T010.Civ6Save")
        self.assertEqual(str(self.resumed("--resume", given).resume_save), given)

    def ended(self, run_dir: Path, stamp: float) -> None:
        import os
        (run_dir / "summary.json").write_text(json.dumps({"tag": run_dir.name}))
        os.utime(run_dir / "summary.json", (stamp, stamp))

    def test_a_check_games_first_autosave_is_not_the_persons(self) -> None:
        # Live 2026-11-28 23:17: the `diag-lose` check game's turn-1 autosave
        # held no seat names yet, so no run claimed it and the owner's bare
        # `--resume` would have loaded a test's turn 1.
        person = self.a_run(LIVE_6P, 1000)
        self.ended(person, 2100)
        fake_save(self.saves / "auto" / "prev" / "AutoSave_0031.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        fake_save(self.saves / "hotseat-20261128T031456Z-T030.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=1900)
        check = self.a_run(SMOKE_6P, 3000)
        nameless = fake_save(self.saves / "auto" / "AutoSave_0001.Civ6Save", stamp=3100)
        self.assertEqual(hotseat.save_run(nameless), check)
        args = self.resumed("--resume")
        self.assertEqual(args.resume_save.name, "hotseat-20261128T031456Z-T030.Civ6Save")
        self.assertIn("passed over AutoSave_0001.Civ6Save", "\n".join(args.resume_notes))
        # Once that check game has ended, a nameless save is no run's (a game
        # started by hand): a person's resume may take it, as before.
        self.ended(check, 3200)
        later = fake_save(self.saves / "auto" / "AutoSave_0002.Civ6Save", stamp=3600)
        self.assertIsNone(hotseat.save_run(later))
        self.assertEqual(self.resumed("--resume").resume_save.name, "AutoSave_0002.Civ6Save")

    def test_a_persons_first_autosave_is_their_own_game(self) -> None:
        person = self.a_run(LIVE_6P, 1000)
        nameless = fake_save(self.saves / "auto" / "AutoSave_0001.Civ6Save", stamp=1100)
        self.assertEqual(hotseat.save_run(nameless), person)
        self.assertEqual(self.resumed("--resume").resume_save.name, "AutoSave_0001.Civ6Save")
        # A run killed without a summary long ago does not claim a much later save.
        lost = fake_save(self.saves / "auto" / "AutoSave_0002.Civ6Save",
                         stamp=1000 + hotseat.NAMELESS_SAVE_RUN_SECONDS + 60)
        self.assertIsNone(hotseat.save_run(lost))

    def test_a_persons_game_keeps_its_last_autosave_under_its_tag(self) -> None:
        import os
        person = self.a_run(LIVE_6P, 1000)
        fake_save(self.saves / "auto" / "AutoSave_0030.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=1900)
        last = fake_save(self.saves / "auto" / "AutoSave_0031.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        fake_save(self.saves / "auto" / "AutoSave_0007.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=900)
        self.ended(person, 2100)
        kept = hotseat.keep_last_autosave(person, "hotseat-20261128T031456Z")
        self.assertEqual(kept, self.saves / "hotseat-20261128T031456Z-T031.Civ6Save")
        self.assertEqual(kept.read_bytes(), last.read_bytes())
        self.assertEqual(os.stat(kept).st_mtime, 2000)
        self.assertEqual(hotseat.save_run(kept), person)
        # Twice is once; and after Civ VI drops the autosaves, --resume goes on from the copy.
        self.assertIsNone(hotseat.keep_last_autosave(person, "hotseat-20261128T031456Z"))
        for path in (self.saves / "auto").glob("*.Civ6Save"):
            path.unlink()
        self.assertEqual(self.resumed("--resume").resume_save.name, "hotseat-20261128T031456Z-T031.Civ6Save")

    def test_a_check_game_keeps_no_autosave(self) -> None:
        check = self.a_run(SMOKE_6P, 1000)
        fake_save(self.saves / "auto" / "AutoSave_0012.Civ6Save", "Test stub",
                  *self.PERSON_SAVE_NAMES[:3], *self.PERSON_SAVE_NAMES[4:], stamp=2000)
        self.assertIsNone(hotseat.keep_last_autosave(check, "smoke-6p-20261128T0244Zb"))
        self.assertEqual(list(self.saves.glob("*.Civ6Save")), [])
        # Nor does a person's run whose game wrote no autosave of its own.
        person = self.a_run(LIVE_6P, 3000)
        self.assertIsNone(hotseat.keep_last_autosave(person, "hotseat-20261128T031456Z"))

    def test_a_save_no_run_recorded_is_played_as_typed_only_when_it_fits(self) -> None:
        fake_save(self.saves / "auto" / "AutoSave_0016.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        with patch.object(hotseat, "run") as run, patch.object(hotseat, "read_current", return_value=None), \
                contextlib.redirect_stderr(io.StringIO()) as err:
            self.assertEqual(hotseat.main(["--players", "2", "--map-size", "MAPSIZE_DUEL", "--resume"]), 2)
            run.assert_not_called()
        said = err.getvalue()
        self.assertIn("the save has 5 CIVVIS seats", said)
        self.assertIn("where this command plays 1", said)
        self.assertIn("--players 6 --agents holy,jack,siege,tourist,moonshot --name YOU", said)
        args = self.resumed("--resume", "--players", "6", "--name", "dev")
        self.assertEqual((args.players, args.name, args.agents), (6, "dev", None))
        self.assertIn("no run in", args.resume_notes[0])
        self.assertIn("played as this command says (6 players, agents jack, name dev)", args.resume_notes[0])

    def test_a_resumed_run_keeps_the_persons_leader_and_the_games_beginning(self) -> None:
        self.a_run(LIVE_6P, 1000)
        fake_save(self.saves / "auto" / "AutoSave_0016.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        args = self.resumed("--resume", "--tag", "resumed-1")
        installed = {}
        stage = self.saves / "civvis-hotseat-resume.Civ6Save"
        # `run` sets SIGTERM/SIGINT handlers and leaves them ignored: in this
        # process that would outlive the test (CI runs every tool test in one).
        with patch.object(hotseat.signal, "signal"), \
                patch.object(hotseat, "CURRENT", self.root / "current.json"), \
                patch.object(hotseat.env, "game_pids", return_value=[]), \
                patch.object(hotseat.gamelock, "acquire", return_value=True), \
                patch.object(hotseat.gamelock, "release"), \
                patch.object(hotseat.gamelock, "operator_halt_description", return_value=None), \
                patch.object(hotseat, "resolve_orders_bin", return_value=Path("/bin/sh")), \
                patch.object(hotseat, "freeze_binary", return_value=Path("/bin/sh")), \
                patch.object(hotseat, "checkout_revision", return_value="abcd1234"), \
                patch.object(hotseat, "reset_orders_db"), \
                patch.object(hotseat.modinstall, "install", side_effect=lambda c: installed.update(c) or "DLC"), \
                patch.object(hotseat.modinstall, "uninstall"), \
                patch.object(hotseat, "stage_save", return_value=stage), \
                patch.object(hotseat, "host_strain", return_value={}), \
                patch.object(hotseat, "apply_person_options"), \
                patch.object(hotseat.launcher, "clear_run_logs"), \
                patch.object(hotseat.launcher, "launch", side_effect=hotseat.Stop("test")), \
                contextlib.redirect_stdout(io.StringIO()):
            self.assertEqual(hotseat.run(args), 0)
        run_dir = self.root / "resumed-1"
        # The install names no leader (the save's staging room would refuse one)...
        self.assertIsNone(installed["Leader"])
        self.assertEqual(installed["HotseatSeatAgents"], LIVE_6P["HotseatSeatAgents"])
        self.assertEqual((installed["HotseatPersonName"], installed["HotseatPlayers"]), ("dev", 6))
        # ...and the game began when its first run did, not at the resume.
        self.assertEqual(installed["HotseatStarted"], "2026-11-28T03:14:56Z")
        table = json.loads((run_dir / "table.json").read_text())
        self.assertEqual((table["leader"], table["name"], table["resumed_from"], table["started"]),
                         ("LEADER_GILGAMESH", "dev", "hotseat-20261128T031456Z", "2026-11-28T03:14:56Z"))
        self.assertEqual(table["names"], {**LIVE_6P["HotseatNames"], "1": "CIVVIS LeapOfFaith",
                                          "2": "CIVVIS CultureShock",
                                          "3": "CIVVIS MoonshotFactory"})
        # The table has the new handle even if the saved game still carries the original.
        head = hotseat.save_head(args.resume_save)
        self.assertTrue(hotseat.save_is_of(head, table))
        self.assertTrue(hotseat.save_is_of(head.replace(b"HolyRoller", b"LeapOfFaith"), table))
        self.assertTrue(hotseat.save_is_of(head.replace(b"TouristTrap", b"CultureShock"), table))
        self.assertTrue(hotseat.save_is_of(head.replace(b"MoonshotMaven", b"MoonshotFactory"), table))
        self.assertFalse(hotseat.save_is_of(head.replace(b"TouristTrap", b"SwingVote"), table))
        self.assertFalse(hotseat.save_is_of(head.replace(b"HolyRoller", b"SwingVote"), table))
        # A save from before MoonshotFactory's rename, resumed by a table that says the new name.
        self.assertTrue(hotseat.save_is_of(b"CIVVIS MoonshotMaven", {"names": {"0": "CIVVIS MoonshotFactory"}}))
        self.assertFalse(hotseat.save_is_of(b"CIVVIS MoonshotMaven", {"names": {"0": "CIVVIS SwingVote"}}))
        self.assertFalse(hotseat.save_is_of(head, {**table, "name": "another person"}))
        self.assertIn("resuming AutoSave_0016.Civ6Save, the game of hotseat-20261128T031456Z",
                      (run_dir / "hotseat.log").read_text())
        # A resume of the resumed game reads its table.json: the leader is still there.
        fake_save(self.saves / "resumed-1-T020.Civ6Save", stamp=5000)
        again = self.resumed("--resume")
        self.assertEqual((again.resume_save.name, again.leader, again.name, again.resumed["started"]),
                         ("resumed-1-T020.Civ6Save", "LEADER_GILGAMESH", "dev", "2026-11-28T03:14:56Z"))
        # ...and so does a harness that re-attaches to it.
        with patch.object(hotseat.signal, "signal"), \
                patch.object(hotseat.modinstall, "installed_config", return_value=installed), \
                patch.object(hotseat.env, "game_pids", return_value=[4242]), \
                patch.object(hotseat.gamelock, "acquire", return_value=False), \
                patch.object(hotseat.gamelock, "foreign_run", return_value="another run"), \
                patch.object(hotseat, "CURRENT", self.root / "current.json"), \
                contextlib.redirect_stdout(io.StringIO()):
            attach = game_args(attach=True, leader="LEADER_SALADIN", name=None, tag=None)
            self.assertEqual(hotseat.run(attach), 6)
        self.assertEqual((attach.leader, attach.name, attach.agents), ("LEADER_GILGAMESH", "dev",
                                                                        ["holy", "tourist", "moonshot", "siege", "jack"]))


class LockTest(unittest.TestCase):
    def test_the_operators_own_game_is_not_held_by_the_lane_halt(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            halt = Path(tmp) / "halt.json"
            halt.write_text(json.dumps({"pid": 1, "since": "x", "reason": "lanes off"}))
            with patch.object(gamelock, "LOCK", Path(tmp) / "lock"), \
                    patch.object(gamelock, "OPERATOR_HALT", halt), \
                    patch.object(gamelock, "foreign_run", return_value=None):
                self.assertFalse(gamelock.acquire("lane"))
                self.assertTrue(gamelock.acquire("hotseat-x", honour_operator_halt=False))
                gamelock.release()


class PersonWithFiraxisSeatsTest(unittest.TestCase):
    """Operator 2026-11-30: "me, 2 civvis strategies and 1 firaxis deity ai"."""

    def test_civvis_plays_between_the_person_and_the_firaxis_seats(self) -> None:
        args = game_args(players=4, firaxis_seats=1, agents=["siege", "siege"],
                         difficulty="DIFFICULTY_DEITY", name="dev")
        config = hotseat.hotseat_config(args, Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(config["HotseatSeats"], [1, 2])
        self.assertEqual(config["HotseatHumanSeats"], [0])
        self.assertEqual(config["HumanPlayers"], 3)
        self.assertEqual(config["HotseatPlayers"], 4)
        self.assertEqual(config["HotseatSeatAgents"], {"1": "siege", "2": "siege"})
        self.assertEqual(config["PlayerDifficulty"], "DIFFICULTY_DEITY")
        self.assertTrue(config["HotseatCover"])
        self.assertEqual(hotseat.human_slots(args), 3)
        self.assertEqual(hotseat.wanted_slots(4, hotseat.human_slots(args)),
                         ["host", "player", "player", "computer"])
        self.assertEqual(hotseat.agent_seats(4, None, None, 1), [1, 2])
        self.assertEqual(hotseat.human_slots(game_args()), None, "every row human by default")
        self.assertEqual(hotseat.jack_seats(4), [1, 2, 3], "the operator's table is unchanged")

    def test_an_unattended_table_ignores_it(self) -> None:
        args = game_args(players=6, civvis_seats=2, firaxis_seats=3, leader=None)
        self.assertEqual(hotseat.firaxis_of(args), 0)
        self.assertEqual(hotseat.human_slots(args), 2)

    def test_attach_reads_the_firaxis_seats_back(self) -> None:
        args = game_args(players=4, firaxis_seats=1, agents=["siege", "siege"])
        config = hotseat.hotseat_config(args, Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        players, civvis = hotseat.attached_table(config)
        self.assertEqual((players, civvis), (4, None))

    def test_the_command_line_checks_it(self) -> None:
        for argv in (["--players", "4", "--firaxis-seats", "3"],
                     ["--players", "4", "--firaxis-seats", "1", "--civvis-seats", "2"]):
            with contextlib.redirect_stderr(io.StringIO()) as err, \
                    patch.object(hotseat, "run", side_effect=AssertionError("ran")):
                self.assertEqual(hotseat.main(argv), 2, argv)
            self.assertIn("--firaxis-seats", err.getvalue())


class UnattendedTableTest(unittest.TestCase):
    """Operator 2026-11-21: "2 civvis agents and 4 deity ais", unattended."""

    def test_civvis_plays_the_first_seats_and_no_seat_is_a_persons(self) -> None:
        args = game_args(players=6, civvis_seats=2, leader=None)
        config = hotseat.hotseat_config(args, Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(config["HotseatSeats"], [0, 1])
        self.assertEqual(config["HotseatHumanSeats"], [])
        self.assertEqual(config["HotseatStubSeats"], [])
        self.assertEqual(config["HumanPlayers"], 2)
        self.assertEqual(hotseat.agent_seats(6, None, 2), [0, 1])
        self.assertEqual(hotseat.jack_seats(4), [1, 2, 3], "the operator's table is unchanged")

    def test_free_for_all_keeps_all_controllers_but_no_teammate_protections(self) -> None:
        args = game_args(players=6, civvis_seats=3, leader=None, agents=["holy", "tourist", "moonshot"])
        root = Path("/tmp/run")
        normal = hotseat.hotseat_config(args, root, root / "o.sqlite")
        self.assertNotIn("HotseatFreeForAll", normal)
        args.free_for_all = True
        config = hotseat.hotseat_config(args, root, root / "o.sqlite")
        self.assertEqual(config["HotseatSeats"], [0, 1, 2])
        self.assertEqual(config["HotseatHumanSeats"], [])
        for i, lane in enumerate(("religious", "culture", "science")):
            seat = install.hotseat_seat_config(config, i)
            self.assertEqual(seat["VictoryLane"], lane)
            self.assertTrue(seat["HotseatFreeForAll"])
            for key in ("HotseatSeatsNeverWar", "HotseatFellowSeats", "HotseatSpiesSpareSeats",
                        "HotseatSparesSeatFaith", "HotseatBuysSeatFaith"):
                self.assertIs(seat[key], False)
                self.assertIs(normal[key], False)
        self.assertIn("free_for_all", hotseat.SAVE_OWN)
        self.assertTrue(hotseat.table_settings(args, {})["free_for_all"])
        self.assertTrue(hotseat.settings_from_config(config)["free_for_all"])
        self.assertFalse(hotseat.settings_from_config(normal)["free_for_all"])

    def test_rival_mod_does_not_select_a_congress_forecast(self) -> None:
        root = Path("/tmp/run")
        for mods in ([], ["rhai"], ["rhai-5"], ["rhai-5-fair"]):
            with self.subTest(mods=mods):
                args = game_args(players=6, civvis_seats=3, leader=None, rival_mods=mods,
                                 free_for_all=True)
                config = hotseat.hotseat_config(args, root, root / "o.sqlite")
                self.assertNotIn("HotseatForecastBallot", config)
                for i in range(3):
                    seat = install.hotseat_seat_config(config, i)
                    self.assertNotIn("HotseatForecastBallot", seat)

    def test_free_for_all_checks_the_loaded_rules_and_native_teams(self) -> None:
        for enabled, teams, ok in [(True, [0, 1, 2, 3], True), (None, [0, 1, 2, 3], False),
                                   (True, [0, 0, 1, 2], False), (True, [0, 1, 2, -1], False),
                                   (True, [0, 1, 2], False), (True, None, False)]:
            with self.subTest(enabled=enabled, teams=teams), tempfile.TemporaryDirectory() as tmp:
                args = game_args(players=4, civvis_seats=2, free_for_all=True)
                with contextlib.closing(hotseat.Monitor(Path(tmp), "hs", [0, 1], args, lambda text: None)) as m:
                    m.feed_seat(0, {"kind": "seat", "free_for_all": enabled, "free_for_all_teams": teams})
                    self.assertEqual(m.setup_fault is None, ok)

    def test_play_flags_reach_every_seats_settings(self) -> None:
        args = game_args(players=6, civvis_seats=2, leader=None,
                         play_flags="--wc-join-competitions --luxury-quote-proposals")
        config = hotseat.hotseat_config(args, Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        plain = hotseat.hotseat_config(game_args(players=6, civvis_seats=2, leader=None),
                                       Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        changed = {k for k in config if config[k] != plain.get(k)}
        self.assertTrue(changed, "the flags change the seats' settings")
        self.assertTrue(any("Wc" in k or "Luxury" in k for k in changed), changed)

    def test_the_staging_room_wants_two_humans_and_four_computers(self) -> None:
        want = hotseat.wanted_slots(6, 2)
        self.assertEqual(want, ["host", "player"] + ["computer"] * 4)
        default = [r["slot"] for r in hotseat.slot_rows(STAGING, BOUNDS)]
        self.assertFalse(hotseat.slots_match(default, want), "one AI seat short")
        self.assertTrue(hotseat.slots_match(default + ["computer"], want))
        self.assertEqual(hotseat.wanted_slots(4), ["host", "player", "player", "player"])

    def monitor(self, run_dir: Path) -> "hotseat.Monitor":
        monitor = hotseat.Monitor(run_dir, "hs", [0, 1], game_args(players=6, civvis_seats=2),
                                  lambda m: None)
        self.addCleanup(monitor.close)
        return monitor

    def seat_event(self, run_dir: Path, seat: int, **event) -> None:
        seat_dir = run_dir / f"hs-p{seat}"
        seat_dir.mkdir(exist_ok=True)
        with (seat_dir / "events.jsonl").open("a") as out:
            out.write(json.dumps(event) + "\n")

    def test_either_civvis_seat_winning_is_our_win(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.monitor(run_dir)
            self.seat_event(run_dir, 0, kind="seat", civ="CIVILIZATION_GAUL", team=0)
            self.seat_event(run_dir, 1, kind="seat", civ="CIVILIZATION_ROME", team=1)
            self.seat_event(run_dir, 1, kind="victory", team=1, victory=3, turn=180)
            monitor.poll()
            self.assertEqual(monitor.result["ours"], True)
            self.assertEqual(monitor.result["winner_seat"], 1)
            self.assertEqual(monitor.seat_info[0]["civ"], "CIVILIZATION_GAUL")

    def test_a_rival_victory_is_a_loss(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.monitor(run_dir)
            with (run_dir / "events.jsonl").open("a") as out:
                out.write(json.dumps({"kind": "victory", "team": 4, "victory": 0, "turn": 190}) + "\n")
            monitor.poll()
            self.assertEqual((monitor.result["ours"], monitor.result["team"]), (False, 4))

    def test_a_stalled_civvis_seat_presses_next_turn(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            monitor = self.monitor(Path(tmp))
            rows = [{"text": "NEXT TURN", "norm": "next turn", "x": 820, "y": 770}]
            clicks = []
            with patch.object(hotseat, "click", lambda _log, point: clicks.append(point)):
                monitor.active, monitor.active_human = 1, False
                self.assertTrue(hotseat.end_stalled_turn(monitor, lambda m: None, rows))
                self.assertEqual(clicks, [(820, 770)])
                monitor.active_human = True
                self.assertFalse(hotseat.end_stalled_turn(monitor, lambda m: None, rows),
                                 "never a person's turn")
                monitor.active, monitor.active_human = 4, False
                self.assertFalse(hotseat.end_stalled_turn(monitor, lambda m: None, rows),
                                 "never a Firaxis AI seat")
                monitor.active = 0
                self.assertFalse(hotseat.end_stalled_turn(monitor, lambda m: None, []),
                                 "no NEXT TURN on the map")
            self.assertEqual(len(clicks), 1)

    def test_one_civvis_seat_and_five_firaxis_ai(self) -> None:
        # Operator 2026-11-21 ~20:38Z: "for tournament 6 we should just have 1
        # of our civvis in the game. other 5 are ai."
        args = game_args(players=6, civvis_seats=1, leader=None)
        config = hotseat.hotseat_config(args, Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(config["HotseatSeats"], [0])
        self.assertEqual(config["HumanPlayers"], 1)
        self.assertEqual(config["HotseatHumanSeats"], [])
        self.assertEqual(hotseat.wanted_slots(6, 1), ["host"] + ["computer"] * 5)

    def test_victories_off_reaches_the_setup_defaults(self) -> None:
        # Operator 2026-11-21 ~20:40Z: "no diplo allowed for any level".
        args = game_args(players=6, civvis_seats=1, leader=None,
                         victories_off=["VICTORY_DIPLOMATIC"])
        config = hotseat.hotseat_config(args, Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(config["VictoriesOff"], ["VICTORY_DIPLOMATIC"])
        template = (install.MOD_SOURCE / "CivvisControlConfig.xml").read_text()
        rendered = install._frontend_defaults_xml(template, config)
        self.assertIn('<Where VictoryType="VICTORY_DIPLOMATIC"/>', rendered)
        self.assertIn("V.EnabledByDefault AS DefaultValue", rendered)
        plain = hotseat.hotseat_config(game_args(players=6, civvis_seats=1, leader=None),
                                       Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(plain["VictoriesOff"], [], "every victory as shipped unless asked")

    def test_an_unknown_victory_type_is_refused_before_anything_starts(self) -> None:
        with patch.object(hotseat, "run") as run:
            self.assertEqual(hotseat.main(["--civvis-seats", "1", "--players", "6",
                                           "--victories-off", "VICTORY_DIPLO"]), 2)
            run.assert_not_called()

    def victory_monitor(self, run_dir: Path) -> "hotseat.Monitor":
        lines: list[str] = []
        monitor = hotseat.Monitor(run_dir, "hs", [0],
                                  game_args(players=6, civvis_seats=1,
                                            victories_off=["VICTORY_DIPLOMATIC"]),
                                  lines.append)
        monitor.lines = lines
        self.addCleanup(monitor.close)
        return monitor

    def test_a_victory_asked_off_is_read_back_from_the_game(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.victory_monitor(run_dir)
            self.seat_event(run_dir, 0, kind="seat", civ="CIVILIZATION_GAUL",
                            victories={"diplomatic": False, "technology": True})
            monitor.poll()
            self.assertIsNone(monitor.setup_fault)
            self.assertEqual(monitor.victories, {"diplomatic": False, "technology": True})
            self.assertTrue(any("read back from the game: VICTORY_DIPLOMATIC" in line
                                for line in monitor.lines), monitor.lines)

    def test_a_victory_still_on_is_a_setup_fault(self) -> None:
        for switches in ({"diplomatic": True}, {"technology": True}, None):
            with tempfile.TemporaryDirectory() as tmp:
                run_dir = Path(tmp)
                monitor = self.victory_monitor(run_dir)
                self.seat_event(run_dir, 0, kind="seat", civ="CIVILIZATION_GAUL",
                                **({} if switches is None else {"victories": switches}))
                monitor.poll()
                self.assertIn("VICTORY_DIPLOMATIC", monitor.setup_fault or "", switches)
                self.assertTrue(any("victory switch not applied" in line
                                    for line in monitor.lines), monitor.lines)

    def test_a_table_that_asks_nothing_off_has_no_fault(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.monitor(run_dir)
            self.seat_event(run_dir, 0, kind="seat", civ="CIVILIZATION_GAUL",
                            victories={"diplomatic": True})
            monitor.poll()
            self.assertIsNone(monitor.setup_fault)
    def test_the_huds_seat_watch_is_told_in_the_log(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            lines: list[str] = []
            monitor = hotseat.Monitor(run_dir, "hs", [0, 1], game_args(players=6, civvis_seats=2),
                                      lines.append)
            self.addCleanup(monitor.close)
            with (run_dir / "events.jsonl").open("a") as out:
                for event in (
                    {"kind": "seat_quiet", "turn": 61, "player": 1, "quiet": 45, "paused": False,
                     "sent": False, "blocker": None, "handover_hidden": True, "controller_ran": True},
                    {"kind": "seat_quiet_end_turn", "turn": 61, "player": 1, "asked": True, "forces": 1},
                    {"kind": "hotseat_pause_released", "turn": 180, "player": 0, "waited": 6,
                     "still_paused": False},
                ):
                    out.write(json.dumps(event) + "\n")
            monitor.poll()
            self.assertEqual(monitor.seat_stalls, 1)
            text = "\n".join(lines)
            self.assertIn("seat 1 quiet for 45 s on its own turn", text)
            self.assertIn("the HUD ended seat 1's quiet turn (asked True, request 1)", text)
            self.assertIn("seat 0's hand-over pause stood 6 s with no Start Turn on screen", text)

    def test_a_stuck_seat_a_seat_between_turns_and_the_stand_in_are_said(self) -> None:
        # The records #6004 and #6007 added (CivvisControlHeartbeat.lua `CivvisSeatWatch`,
        # CivvisControlAgent.lua `CivvisSeat.standInStep`), in the fields their Lua
        # tests read (heartbeat_test.lua, stand_in_test.lua). Before 2026-11-28 they
        # reached only events.jsonl.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            lines: list[str] = []
            monitor = hotseat.Monitor(run_dir, "hs", [1, 2], game_args(players=3, auto_human="gated"),
                                      lines.append)
            self.addCleanup(monitor.close)
            base = {"ctx": "heartbeat", "run": "hs"}
            with (run_dir / "events.jsonl").open("a") as out:
                for event in (
                    {"kind": "seat_stuck", "turn": 5, "player": 0, "why": "stub_turn", "age": 30, "quiet": 0,
                     "blocker": "ENDTURN_BLOCKING_UNITS", "ready": "UNIT_SCOUT", "locks": 1, "sent": False,
                     "processing": False, "controller_ran": True, "forces": 0},
                    {"kind": "seat_stuck_end_turn", "turn": 5, "player": 0, "why": "stub_turn", "asked": True,
                     "how": "unready", "forces": 1},
                    {"kind": "seat_stuck", "turn": 9, "player": 2, "why": "long_turn", "age": 180, "quiet": 12,
                     "blocker": None, "sent": True, "processing": True, "controller_ran": False},
                    {"kind": "seat_between", "turn": 9, "player": 1, "between": 60, "sent": True, "busy": False,
                     "processing": True, "locks": 2},
                ):
                    out.write(json.dumps(dict(base, **event)) + "\n")
            (run_dir / "hs-p0").mkdir()
            with (run_dir / "hs-p0" / "events.jsonl").open("a") as out:
                for event in (
                    {"kind": "stand_in_stuck", "turn": 5, "seat": 0, "step": 1, "seconds": 4,
                     "blocker": "ENDTURN_BLOCKING_UNITS", "answered": "held:0+cancelled:1", "forced": 1,
                     "sent": False, "game_paused": False, "visible": ["HistoricMoments"],
                     "held_locks": [{"id": "7", "ctx": "HistoricMoments", "turn": 5}],
                     "refusing": [{"id": 196608, "kind": "UNIT_SCOUT", "activity": "operation", "moves": 3,
                                   "max": 3, "why": "text:LOC_UNIT_BUSY_WITH_OPERATION"}]},
                    {"kind": "stand_in_stuck", "turn": 5, "seat": 0, "step": 11, "seconds": 34,
                     "blocker": "ENDTURN_BLOCKING_UNITS", "answered": "held:0+cancelled:0", "forced": 11},
                    {"kind": "end_turn_wait", "turn": 5, "forced": 2},
                    {"kind": "end_turn_wait", "turn": 6, "forced": 0},
                    {"kind": "stand_in_stuck", "turn": 7, "seat": 0, "step": 1, "seconds": 4,
                     "blocker": "NO_ENDTURN_BLOCKING", "answered": None, "forced": 1},
                    {"kind": "turn", "turn": 7, "orders_applied": None, "orders_source": "none"},
                ):
                    out.write(json.dumps(dict(event, ctx="agent", run="hs-p0")) + "\n")
            monitor.poll()
            text = "\n".join(lines)
            self.assertEqual(monitor.seat_stalls, 3, "two stuck reports and one between turns")
            self.assertIn("⚠ turn 5: test stub (seat 0)'s turn has stood 30 s, past the 30 s a test stub's "
                          "turn may take, its controller quiet 0 s; the game waits on a unit waiting for orders, "
                          "first unit still waiting for orders UNIT_SCOUT, 1 event lock(s) held by a screen. "
                          "The HUD ends it", text)
            self.assertIn("look at the game for a screen waiting on a click", text)
            self.assertIn("turn 5: the HUD unreadied its end of turn, which the game had dropped, so it is "
                          "sent again for seat 0's stuck turn (asked True, request 1)", text)
            self.assertIn("CIVVIS jack 2 (seat 2)'s turn has stood 180 s, longer than any CIVVIS turn takes",
                          text)
            self.assertIn("its end of turn already sent, the game still processing messages", text)
            self.assertIn("No CIVVIS controller has run on this seat, so the HUD leaves the turn alone", text)
            self.assertIn("⚠ turn 9: CIVVIS jack 1 (seat 1) has been between turns 60 s and the next seat has "
                          "not begun (its end of turn sent, game core busy False, processing messages True, "
                          "2 event lock(s) held by a screen)", text)
            self.assertIn("resume the save (--resume)", text)
            self.assertIn("⚠ turn 5: the test stub's turn stands after 4 s (the stand-in's step 1): the game "
                          "waits on a unit waiting for orders, answered held:0+cancelled:1, refusing every hold: "
                          "UNIT_SCOUT 196608 (operation, moves 3/3, text:LOC_UNIT_BUSY_WITH_OPERATION), "
                          "screens up: HistoricMoments, event locks held by: HistoricMoments (turn 5), "
                          "end of turn forced 1 time(s), sent False", text)
            self.assertIn("the test stub's turn stands after 4 s (the stand-in's step 1): the game waits on "
                          "nothing the game names (no end-turn blocker)", text)
            self.assertIn("turn 7: test stub (seat 0) — 0 opening orders applied (none)", text)
            del lines[:]
            report = hotseat.smoke_report(monitor, lines.append)
            self.assertEqual(report["seats"]["0"]["stand_in_turns"], [5, 7], "once a turn")
            stub = next(line for line in lines if line.startswith("report: Test stub"))
            self.assertTrue(stub.endswith(", 1 turns ended by force, the stand-in stepped in on 2 turns (5, 7)"),
                            stub)
            jack = next(line for line in lines if line.startswith("report: CIVVIS jack 1"))
            self.assertNotIn("stand-in", jack)
            self.assertNotIn("by force", jack)

    def test_the_table_is_lost_only_when_both_seats_are_eliminated(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.monitor(run_dir)
            self.seat_event(run_dir, 0, kind="defeat", ours=True, player=0, turn=60)
            monitor.poll()
            self.assertIsNone(monitor.result)
            self.seat_event(run_dir, 1, kind="defeat", ours=True, player=1, turn=90)
            monitor.poll()
            self.assertEqual(monitor.result, {"kind": "defeat", "turn": 90, "ours": False})


class RivalModsTableTest(unittest.TestCase):
    """Operator 2026-12-06 (T13): "2 firaxis prince, 2 civvis, 2 of whatever mod
    we are testing. rotate each test". A mod is on for the whole game, so an
    unattended table names the AI mod its Firaxis AI seats play with."""

    REAL_STRATEGY = "99D9DDFE-85FB-2D92-1893-92A015B5899A"

    def table(self, **overrides) -> argparse.Namespace:
        return game_args(**{"players": 6, "civvis_seats": 2, "leader": None, "map": "Continents.lua",
                            "map_size": "MAPSIZE_SMALL", "difficulty": "DIFFICULTY_PRINCE", **overrides})

    def test_the_mods_reach_the_install(self) -> None:
        config = hotseat.hotseat_config(self.table(rival_mods=["real-strategy"]),
                                        Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(config["RivalMods"], ["real-strategy"])
        self.assertIn(self.REAL_STRATEGY, config["RivalModIds"])
        plain = hotseat.hotseat_config(self.table(), Path("/tmp/run"), Path("/tmp/run/o.sqlite"))
        self.assertEqual(plain["RivalMods"], [], "Firaxis' own AI unless asked")
        self.assertFalse(install.person_facing(config), "an unattended table's install takes it")

    def read(self, raw, **overrides) -> tuple[str | None, argparse.Namespace]:
        args = self.table(rival_mods=raw, **overrides)
        with patch.object(hotseat.rival_mods, "problem", lambda name: None):
            return hotseat.read_rival_mods(args), args

    def test_the_flag_is_read_as_registry_names(self) -> None:
        wrong, args = self.read("rhai, real-strategy")
        self.assertIsNone(wrong)
        self.assertEqual(args.rival_mods, ["real-strategy", "rhai"])
        wrong, args = self.read("")
        self.assertIsNone(wrong)
        self.assertEqual(args.rival_mods, [])
        wrong, _ = self.read("real-strategies")
        self.assertIn("unknown rival AI mod", wrong)

    def test_only_an_unattended_table_with_a_firaxis_seat_takes_one(self) -> None:
        wrong, _ = self.read("real-strategy", civvis_seats=None)
        self.assertIn("unattended table", wrong)
        wrong, _ = self.read("real-strategy", civvis_seats=6)
        self.assertIn("Firaxis AI seat", wrong)

    def test_a_mod_this_host_has_not_fetched_is_refused(self) -> None:
        args = self.table(rival_mods="ai-plus")
        with patch.object(hotseat.rival_mods, "problem", lambda name: f"{name} is not fetched"):
            self.assertEqual(hotseat.read_rival_mods(args), "ai-plus is not fetched")

    def test_main_refuses_before_anything_starts(self) -> None:
        with patch.object(hotseat, "run") as run:
            self.assertEqual(hotseat.main(["--players", "4", "--rival-mods", "real-strategy",
                                           "--leader", "random"]), 2)
            self.assertEqual(hotseat.main(["--civvis-seats", "2", "--players", "6",
                                           "--rival-mods", "no-such-mod"]), 2)
            run.assert_not_called()

    def monitor(self, run_dir: Path, mods: list[str]) -> "hotseat.Monitor":
        lines: list[str] = []
        monitor = hotseat.Monitor(run_dir, "hs", [0, 1], self.table(rival_mods=mods), lines.append)
        monitor.lines = lines
        self.addCleanup(monitor.close)
        return monitor

    def seat(self, run_dir: Path, **event) -> None:
        seat_dir = run_dir / "hs-p0"
        seat_dir.mkdir(exist_ok=True)
        with (seat_dir / "events.jsonl").open("a") as out:
            out.write(json.dumps({"kind": "seat", "civ": "CIVILIZATION_GAUL", **event}) + "\n")

    def test_the_mod_the_game_has_on_is_read_back_and_recorded(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.monitor(run_dir, ["real-strategy"])
            self.seat(run_dir, rival_mods=[self.REAL_STRATEGY])
            monitor.poll()
            self.assertIsNone(monitor.setup_fault)
            self.assertEqual(monitor.rival_mods_active, ["real-strategy"])
            self.assertTrue(any("rival AI mods on, read back" in line for line in monitor.lines))
            record = hotseat.table_record(monitor, self.table(rival_mods=["real-strategy"]),
                                          [0, 1], {})
            self.assertEqual((record["rival_mods"], record["rival_mods_active"]),
                             (["real-strategy"], ["real-strategy"]))

    def test_another_opponent_than_asked_is_a_setup_fault(self) -> None:
        for asked, reported in ((["real-strategy"], []), ([], [self.REAL_STRATEGY])):
            with tempfile.TemporaryDirectory() as tmp:
                run_dir = Path(tmp)
                monitor = self.monitor(run_dir, asked)
                self.seat(run_dir, rival_mods=reported)
                monitor.poll()
                self.assertIn("rival AI mods", monitor.setup_fault or "", (asked, reported))

    def test_a_seat_that_says_nothing_is_unverified_not_wrong(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = self.monitor(run_dir, ["real-strategy"])
            self.seat(run_dir)
            monitor.poll()
            self.assertIsNone(monitor.setup_fault)
            self.assertIsNone(monitor.rival_mods_active)

    def test_a_resumed_table_keeps_its_own_mods(self) -> None:
        self.assertIn("rival_mods", hotseat.SAVE_OWN)
        self.assertEqual(hotseat.normalised("rival_mods", "rhai,real-strategy"), ["real-strategy", "rhai"])
        self.assertEqual(hotseat.raw("rival_mods", ["real-strategy"]), "real-strategy")
        self.assertEqual(hotseat.settings_from_config({"RivalMods": ["rhai"]})["rival_mods"], ["rhai"])


class CoverTest(unittest.TestCase):
    """Operator 2026-11-26: a person's hotseat game plays like single player --
    a cover over every turn that is not theirs, and no hand-over screen."""

    def config(self, **overrides) -> dict:
        return hotseat.hotseat_config(game_args(**overrides), Path("/tmp/r"),
                                      Path("/tmp/r/o.sqlite"))

    def install(self, config: dict) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        with patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp.name), config)
        return Path(tmp.name)

    def test_a_persons_game_is_covered_and_starts_itself_by_default(self) -> None:
        cases = {
            "person": ({}, (True, True)),
            "no cover": ({"no_cover": True}, (False, True)),
            "keep the hand-over": ({"keep_handover": True}, (True, False)),
            "both old ways": ({"no_cover": True, "keep_handover": True}, (False, False)),
            # `gated` stands in for the person: their game, testable unattended.
            "gated stub": ({"auto_human": "gated"}, (True, True)),
            # A stub that is nobody, and the unattended tables: no person, no cover.
            "stub": ({"auto_human": "stub"}, (False, False)),
            "unattended": ({"players": 6, "civvis_seats": 2, "leader": None}, (False, False)),
        }
        for name, (overrides, want) in cases.items():
            with self.subTest(name):
                config = self.config(**overrides)
                self.assertEqual((config["HotseatCover"], config["HotseatAutoStart"]), want)
        # The diagnostic: the screens under the cover keep their shipped queueing.
        self.assertTrue(self.config()["HotseatCoverQueue"])
        self.assertFalse(self.config(no_cover_queue=True)["HotseatCoverQueue"])
        self.assertFalse(self.config(players=6, civvis_seats=2, leader=None)["HotseatCoverQueue"])

    def test_the_flags_reach_the_config(self) -> None:
        with patch.object(hotseat, "run", side_effect=lambda args: args) as ran, \
                patch.object(hotseat, "read_current", return_value=None):
            hotseat.main(["--no-cover", "--keep-handover", "--no-cover-queue"])
            args = ran.call_args.args[0]
        self.assertTrue(args.no_cover and args.keep_handover and args.no_cover_queue)
        config = hotseat.hotseat_config(args, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual((config["HotseatCover"], config["HotseatAutoStart"],
                          config["HotseatCoverQueue"]), (False, False, False))

    def test_fast_turns_is_off_unless_asked_and_reaches_every_context(self) -> None:
        # Off by default, and in every table that did not ask (the person's,
        # the stubs', the unattended ones): the shipped press and peek.
        for overrides in ({}, {"auto_human": "gated"}, {"auto_human": "stub"},
                          {"players": 6, "civvis_seats": 2, "leader": None}):
            with self.subTest(**overrides):
                self.assertIs(self.config(**overrides)["HotseatFastTurns"], False)
        with patch.object(hotseat, "run", side_effect=lambda args: args) as ran, \
                patch.object(hotseat, "read_current", return_value=None):
            hotseat.main([])
            self.assertFalse(ran.call_args.args[0].fast_turns)
            hotseat.main(["--fast-turns"])
            asked = ran.call_args.args[0]
        config = hotseat.hotseat_config(asked, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertIs(config["HotseatFastTurns"], True)
        # The contexts that read it: the hand-over (AutoClose), the peek pulse
        # (Heartbeat) and every seat's agent, from the settings each is given.
        out = self.install(config)
        for name in ("CivvisControlAutoClose.lua", "CivvisControlHeartbeat.lua",
                     "CivvisControlAgentSeat1.lua", "CivvisControlAgentSeat3.lua"):
            head = (out / name).read_text().split("}\n", 1)[0]
            self.assertIn("HotseatFastTurns = true,", head, name)
        head = (self.install(self.config()) / "CivvisControlAutoClose.lua").read_text()
        self.assertIn("HotseatFastTurns = false,", head.split("}\n", 1)[0])
        # A manual-lobby install carries the same key.
        lobby = hotseat.manual_lobby_config(asked, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertIs(lobby["HotseatFastTurns"], True)

    def test_a_stalled_order_queue_holds_a_civvis_seat_45_ticks_not_the_ladders_240(self) -> None:
        # confirm-deals-1210Z seat 1 turn 14: a queue held to the ladder's
        # 240-tick floor kept the person behind the cover 64.4 s. Every hot
        # seat table gets the short floor, whoever sits at seat 0.
        for overrides in ({}, {"auto_human": "gated"}, {"auto_human": "stub"},
                          {"fast_turns": True}, {"players": 6, "civvis_seats": 2, "leader": None}):
            with self.subTest(**overrides):
                self.assertEqual(self.config(**overrides)["OrderQueueMaxTicks"], 45)
        self.assertEqual(hotseat.HOTSEAT_ORDER_QUEUE_MAX_TICKS, 45)
        # Past the mod's 30-tick grace for one order, which bounds every single
        # wait (CivvisControlAgent.lua `CivvisQueue.drain`), so only a stall hits it.
        self.assertGreater(hotseat.HOTSEAT_ORDER_QUEUE_MAX_TICKS, 30)
        # The unattended ladder's floor is unchanged: civ6_play's own default.
        self.assertEqual(hotseat.play.build_parser().get_default("order_queue_max_ticks"), 240)
        # Every CIVVIS seat's agent context is given it, the manual lobby's too.
        out = self.install(self.config())
        for name in ("CivvisControlAgentSeat1.lua", "CivvisControlAgentSeat3.lua"):
            head = (out / name).read_text().split("}\n", 1)[0]
            self.assertIn("OrderQueueMaxTicks = 45,", head, name)
        lobby = hotseat.manual_lobby_config(game_args(), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual(lobby["OrderQueueMaxTicks"], 45)

    def test_a_silent_decider_holds_a_civvis_seat_seconds_not_the_ladders_minutes(self) -> None:
        # Every board of tonight's hot seat games was answered within 10 polls
        # (~5 s); the ladder's budgets are 300, 600 and 1800 polls (~2.5, 5, 15 min).
        want = {"CombatFramePolls": 40, "OrdersWaitPolls": 40, "OrdersFallbackPolls": 80}
        self.assertEqual(hotseat.HOTSEAT_ANSWER_POLLS, want)
        for overrides in ({}, {"auto_human": "gated"}, {"auto_human": "stub"},
                          {"players": 6, "civvis_seats": 2, "leader": None}):
            with self.subTest(**overrides):
                config = self.config(**overrides)
                self.assertEqual({key: config[key] for key in want}, want)
        # The earlier answer before the fallback, and both before the seat
        # watch's 180 s (at the mod's 2-tick poll, ~0.5 s a poll).
        self.assertLess(want["OrdersWaitPolls"], want["OrdersFallbackPolls"])
        self.assertLess(want["OrdersFallbackPolls"] * 0.5, 180)
        # The unattended ladder's budgets are civ6_play's own, unchanged.
        parser = hotseat.play.build_parser()
        self.assertEqual((parser.get_default("combat_frame_polls"), parser.get_default("orders_wait_polls"),
                          parser.get_default("orders_fallback_polls"), parser.get_default("orders_poll_ticks")),
                         (300, 600, 1800, 2))
        # Every CIVVIS seat's agent context is given them.
        out = self.install(self.config())
        head = (out / "CivvisControlAgentSeat2.lua").read_text().split("}\n", 1)[0]
        for key, value in want.items():
            self.assertIn(f"{key} = {value},", head)

    def test_fast_animations_is_off_unless_asked_and_only_over_a_covered_person(self) -> None:
        # Absent from every install that did not ask: not even a nil key.
        for overrides in ({}, {"auto_human": "gated"}, {"fast_turns": True}):
            with self.subTest(**overrides):
                config = self.config(**overrides)
                self.assertNotIn("HotseatFastAnimations", config)
                self.assertNotIn("HotseatFastRollover", config)
        with patch.object(hotseat, "run", side_effect=lambda args: args) as ran, \
                patch.object(hotseat, "read_current", return_value=None):
            hotseat.main([])
            self.assertIsNone(ran.call_args.args[0].fast_animations)
            hotseat.main(["--fast-animations"])
            plain = ran.call_args.args[0]
            hotseat.main(["--fast-animations", "2", "--fast-animations-rollover"])
            rolled = ran.call_args.args[0]
        config = hotseat.hotseat_config(plain, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual((config["HotseatFastAnimations"], config["HotseatFastRollover"]), (3.0, False),
                         "the ladder's timescale by default")
        self.assertEqual(hotseat.FAST_ANIMATIONS, 3.0)
        config = hotseat.hotseat_config(rolled, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual((config["HotseatFastAnimations"], config["HotseatFastRollover"]), (2.0, True))
        # The ladder's own timescale keys stay off: this is not that path.
        self.assertIsNone(config["DebugTimeScale"])
        # Never without the cover over a person: not with --no-cover, not for a
        # stub-only or unattended table.
        for overrides in ({"no_cover": True}, {"auto_human": "stub"},
                          {"players": 6, "civvis_seats": 2, "leader": None}):
            with self.subTest(**overrides):
                config = self.config(fast_animations=3.0, **overrides)
                self.assertNotIn("HotseatFastAnimations", config)
                self.assertIn("needs the cover", hotseat.fast_animations_note(
                    game_args(fast_animations=3.0, **overrides), config))
        on = self.config(fast_animations=3.0, auto_human="gated")
        self.assertEqual(on["HotseatFastAnimations"], 3.0, "the gated stand-in is the person")
        self.assertIn("timescale 3", hotseat.fast_animations_note(game_args(fast_animations=3.0), on))
        self.assertIsNone(hotseat.fast_animations_note(game_args(), self.config()))
        # Every context that reads it is given it: the agents, the cover, the
        # HUD, the hand-over.
        out = self.install(on)
        for name in ("CivvisControlAutoClose.lua", "CivvisControlHeartbeat.lua", "CivvisHotseatCover.lua",
                     "CivvisControlAgentSeat1.lua", "CivvisControlAgentSeat3.lua"):
            head = (out / name).read_text().split("}\n", 1)[0]
            self.assertIn("HotseatFastAnimations = 3.0,", head, name)
        head = (self.install(self.config()) / "CivvisControlAgentSeat1.lua").read_text()
        self.assertNotIn("HotseatFastAnimations", head.split("}\n", 1)[0])
        # A manual-lobby install carries it.
        lobby = hotseat.manual_lobby_config(plain, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual(lobby["HotseatFastAnimations"], 3.0)

    def test_fast_animations_refuses_a_scale_it_cannot_play(self) -> None:
        with patch.object(hotseat, "run") as ran, \
                patch.object(hotseat, "read_current", return_value=None), \
                contextlib.redirect_stderr(io.StringIO()) as err:
            for argv in (["--fast-animations", "1"], ["--fast-animations", "6"],
                         ["--fast-animations", "0.5"], ["--fast-animations-rollover"]):
                with self.subTest(argv=argv):
                    self.assertEqual(hotseat.main(argv), 2)
            self.assertFalse(ran.called, "refused before anything starts")
        self.assertIn("at most 4", err.getvalue())
        self.assertIn("goes with --fast-animations", err.getvalue())

    def test_the_help_says_what_fast_turns_adds_to_the_live_genome(self) -> None:
        # The 20 ms orders peek is already the default game's: the live mod arms'
        # `poll-20ms` (`deploy/live-mod-arms.txt`) sets `OrdersPeekSeconds`, which the
        # mod reads before `HotseatFastTurns` (CivvisControlHeartbeat.lua `peekEvery`,
        # CivvisControlAgent.lua `CivvisQueue.peekSeconds`).
        live = hotseat.hotseat_config(game_args(genome="live", treatments=[]), Path("/tmp/r"),
                                      Path("/tmp/r/o.sqlite"))
        stock = hotseat.hotseat_config(game_args(genome="stock", treatments=[]), Path("/tmp/r"),
                                       Path("/tmp/r/o.sqlite"))
        self.assertEqual((live["OrdersPeekSeconds"], live["HotseatFastTurns"]), (0.02, False))
        self.assertIsNone(stock["OrdersPeekSeconds"])
        with contextlib.redirect_stdout(io.StringIO()) as out, self.assertRaises(SystemExit):
            hotseat.main(["--help"])
        said = " ".join(out.getvalue().split())
        self.assertIn("which the default `--genome live` already does", said)
        self.assertIn("adds something only with `--genome stock`", said)
        self.assertNotIn("not yet checked in a live game", said)

    def test_the_cover_is_quiet_and_says_how_long_by_default(self) -> None:
        cases = {
            # A person's game: CIVVIS's sounds silenced, the soundtrack on; a wait bar.
            "person": ({}, ("music", True)),
            "gated stub": ({"auto_human": "gated"}, ("music", True)),
            "no music either": ({"cover_sound": "silent"}, ("silent", True)),
            "every sound, as before": ({"cover_sound": "all"}, ("all", True)),
            "no bar": ({"no_cover_timer": True}, ("music", False)),
            # They are the cover's own: without it nothing is quieted or timed.
            "no cover": ({"no_cover": True}, ("all", False)),
            "no cover, asked silent": ({"no_cover": True, "cover_sound": "silent"}, ("all", False)),
            "stub": ({"auto_human": "stub"}, ("all", False)),
            "unattended": ({"players": 6, "civvis_seats": 2, "leader": None}, ("all", False)),
        }
        for name, (overrides, want) in cases.items():
            with self.subTest(name):
                config = self.config(**overrides)
                self.assertEqual((config["HotseatCoverSound"], config["HotseatCoverTimer"]), want)
        # The modes are the ones the cover script knows (its BUSES table), plus `all`.
        script = (Path(install.__file__).parent / "mod" / "CivvisHotseatCover.lua").read_text()
        buses = script.split("CivvisHotseatCover.BUSES = {", 1)[1].split("};", 1)[0]
        for mode in hotseat_options.COVER_SOUNDS:
            self.assertEqual(f"\t{mode} = {{" in buses, mode != "all", mode)
        self.assertEqual(hotseat.COVER_SOUND, "music")

    def test_the_sound_and_timer_flags_reach_the_install(self) -> None:
        with patch.object(hotseat, "run", side_effect=lambda args: args) as ran, \
                patch.object(hotseat, "read_current", return_value=None):
            hotseat.main([])
            plain = ran.call_args.args[0]
            hotseat.main(["--cover-sound", "silent", "--no-cover-timer"])
            asked = ran.call_args.args[0]
            with self.assertRaises(SystemExit), patch("sys.stderr"):
                hotseat.main(["--cover-sound", "loud"])
        self.assertEqual((plain.cover_sound, plain.no_cover_timer), ("music", False))
        self.assertEqual((asked.cover_sound, asked.no_cover_timer), ("silent", True))
        config = hotseat.hotseat_config(asked, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual((config["HotseatCoverSound"], config["HotseatCoverTimer"]), ("silent", False))
        # In the cover context's own settings, as the script reads them.
        head = (self.install(self.config()) / "CivvisHotseatCover.lua").read_text().split("}\n", 1)[0]
        self.assertIn('HotseatCoverSound = "music",', head)
        self.assertIn("HotseatCoverTimer = true,", head)
        head = (self.install(config) / "CivvisHotseatCover.lua").read_text().split("}\n", 1)[0]
        self.assertIn('HotseatCoverSound = "silent",', head)
        self.assertIn("HotseatCoverTimer = false,", head)

    def test_the_see_through_wait_is_a_persons_default_and_nowhere_else(self) -> None:
        """The see-through wait (owner 2026-12-03: "default for playing against
        civvis should be me being able to see my map during the opps turns"):
        the cover's own key and one gameplay script, in every person's covered
        game unless `--no-see-through`, and in no other install."""
        observer = "CivvisHotseatObserver.lua"
        # ...and the map's own layers drawn for the person (CivvisHotseatView.lua,
        # owner 2026-12-07: "ensure we can see our own map during hotseat
        # playtesting"): one script in front of four shipped contexts.
        view = "CivvisHotseatView.lua"
        for name, config in {
            "--no-see-through": self.config(see_through=False),
            "single player": {"RunTag": "civvis-solo", "Play": True, "CivvisDecides": True},
            # No cover to see through: no key, no script, asked for or not.
            "with --no-cover": self.config(no_cover=True),
            "with --no-cover, asked for": self.config(see_through=True, no_cover=True),
            "a stub that is nobody": self.config(auto_human="stub"),
            "a stub, asked for": self.config(see_through=True, auto_human="stub"),
            "unattended": self.config(players=6, civvis_seats=2, leader=None),
            "unattended, asked for": self.config(see_through=True, players=6, civvis_seats=2,
                                                 leader=None),
            # Only the launcher's own `true` is the key.
            "a key that is not true": dict(self.config(), HotseatSeeThrough="yes"),
        }.items():
            with self.subTest(name):
                self.assertIsNot(config.get("HotseatSeeThrough"), True)
                out = self.install(config)
                self.assertFalse((out / observer).exists())
                self.assertFalse((out / view).exists())
                modinfo = (out / "CivvisControl.modinfo").read_text()
                self.assertNotIn("CivvisHotseatObserver", modinfo)
                self.assertNotIn("CivvisHotseatView", modinfo)
                self.assertNotIn("AddGameplayScripts", modinfo)
                cover = out / "CivvisHotseatCover.lua"
                if cover.exists():
                    self.assertNotIn("HotseatSeeThrough = true,", cover.read_text().split("}\n", 1)[0])
        for name, overrides in {"a person's game": {}, "asked for by name": {"see_through": True},
                                "the gated stand-in": {"auto_human": "gated"},
                                "with Civ VI's own AI seats": {"players": 5, "firaxis_seats": 2},
                                "pressing their own Start Turn": {"keep_handover": True}}.items():
            with self.subTest(name):
                config = self.config(**overrides)
                self.assertIs(config["HotseatSeeThrough"], True)
                out = self.install(config)
                tree = ET.parse(out / "CivvisControl.modinfo").getroot()
                files = {f.text for f in tree.find("./Files")}
                self.assertIn(observer, files)
                scripts = [f.text for f in tree.findall("./InGameActions/AddGameplayScripts/File")]
                self.assertEqual(scripts, [observer])
                self.assertIn(view, files)
                replaced = {a.findtext("./Properties/LuaContext"): a for a in
                            tree.findall("./InGameActions/ReplaceUIScript")
                            if a.findtext("./Properties/LuaReplace") == view}
                self.assertEqual(sorted(replaced), sorted(install.HOTSEAT_VIEW_CONTEXTS))
                self.assertEqual(sorted(replaced), ["CityBannerManager", "MapPinManager",
                                                    "UnitFlagManager", "WorldViewIconsManager"])
                # LoadOrder 100000 keeps CivvisHotseatView ahead of standard UI
                # mods (BBCT 666, Sukritact 10/201, DMT 12345), while
                # CivvisHotseatView.lua chains each mod's VFS script first.
                for action in replaced.values():
                    self.assertEqual(action.findtext("./Properties/LoadOrder"),
                                     str(install.HOTSEAT_LOAD_ORDER))
                self.assertEqual((out / view).read_text(),
                                 (Path(install.__file__).parent / "mod" / view).read_text())
                for action in tree.find("./InGameActions"):
                    for named in action.findall("File"):
                        self.assertIn(named.text, files)
                # The cover and the screens under it read the key; the gameplay
                # script reads no settings and is installed as it is written.
                for script in ("CivvisHotseatCover.lua", "CivvisControlAutoClose.lua"):
                    head = (out / script).read_text().split("}\n", 1)[0]
                    self.assertIn("HotseatSeeThrough = true,", head)
                self.assertEqual((out / observer).read_text(),
                                 (Path(install.__file__).parent / "mod" / observer).read_text())
        # On the command line: unset unless a flag names it, and unset is on.
        with patch.object(hotseat, "run", side_effect=lambda args: args) as ran, \
                patch.object(hotseat, "read_current", return_value=None):
            for argv, parsed in (([], None), (["--see-through"], True), (["--no-see-through"], False)):
                with self.subTest(argv=argv):
                    hotseat.main(argv)
                    self.assertIs(ran.call_args.args[0].see_through, parsed)
            hotseat.main([])
            self.assertIs(hotseat.hotseat_config(ran.call_args.args[0], Path("/tmp/r"),
                                                 Path("/tmp/r/o.sqlite"))["HotseatSeeThrough"], True)
        # The log says what it does, and why it is off when it was asked for by
        # name and cannot be on; off by default or by choice, it says nothing.
        self.assertIn("your own map", hotseat.see_through_note(game_args(), self.config()))
        self.assertIn("your own map", hotseat.see_through_note(game_args(see_through=True),
                                                               self.config(see_through=True)))
        off = game_args(see_through=True, no_cover=True)
        self.assertIn("needs the cover", hotseat.see_through_note(
            off, self.config(see_through=True, no_cover=True)))
        self.assertIsNone(hotseat.see_through_note(game_args(no_cover=True),
                                                   self.config(no_cover=True)))
        self.assertIsNone(hotseat.see_through_note(game_args(see_through=False),
                                                   self.config(see_through=False)))
        self.assertIsNone(hotseat.see_through_note(game_args(auto_human="stub"),
                                                   self.config(auto_human="stub")))

    def test_the_cover_context_is_installed_for_a_persons_game(self) -> None:
        out = self.install(self.config())
        tree = ET.fromstring((out / "CivvisControl.modinfo").read_text())
        contexts = [f.text for f in tree.findall(
            "./InGameActions/AddUserInterfaces[@id='CivvisHotseatCoverUI']/File")]
        self.assertEqual(contexts, ["CivvisHotseatCover.xml"])
        files = {f.text for f in tree.findall("./Files/File")}
        # Every file an action names is listed, or the game drops the action.
        for action in tree.find("./InGameActions"):
            for named in action.findall("File"):
                self.assertIn(named.text, files)
            replace = action.findtext("./Properties/LuaReplace")
            if replace:
                self.assertIn(replace, files)
        self.assertIn("CivvisHotseatCover.lua", files)
        script = (out / "CivvisHotseatCover.lua").read_text()
        head = script.split("}\n", 1)[0]
        self.assertIn("HotseatCover = true,", head)
        self.assertIn("HotseatAutoStart = true,", head)
        self.assertIn('RunTag = "hotseat-test",', head, "the cover reports under the run's own tag")
        self.assertIn("CivvisHotseatCover.arm();", script)
        self.assertTrue((out / "CivvisHotseatCover.xml").is_file())
        # The screens it keeps drawn under it carry the same switch.
        closer = (out / "CivvisControlAutoClose.lua").read_text().split("}\n", 1)[0]
        self.assertIn("HotseatCover = true,", closer)

    def test_no_other_install_carries_it(self) -> None:
        for name, config in {
            "single player": {"RunTag": "civvis-solo", "Play": True, "CivvisDecides": True},
            "unattended": self.config(players=6, civvis_seats=2, leader=None),
            "stub": self.config(auto_human="stub"),
            "both old ways": self.config(no_cover=True, keep_handover=True),
        }.items():
            with self.subTest(name):
                out = self.install(config)
                self.assertNotIn("CivvisHotseatCover", (out / "CivvisControl.modinfo").read_text())
                self.assertEqual(list(out.glob("CivvisHotseatCover*")), [])
        # `--no-cover` alone still keeps the person's view: the context comes, the cover stays off.
        out = self.install(self.config(no_cover=True))
        head = (out / "CivvisHotseatCover.lua").read_text().split("}\n", 1)[0]
        self.assertIn("HotseatCover = false,", head)

    def monitor(self, run_dir: Path, **overrides) -> tuple[hotseat.Monitor, list[str]]:
        lines: list[str] = []
        monitor = hotseat.Monitor(run_dir, "hs", [1], game_args(players=2, **overrides),
                                  lines.append)
        self.addCleanup(monitor.close)
        return monitor, lines

    def write(self, run_dir: Path, *events: dict) -> None:
        with (run_dir / "events.jsonl").open("a") as out:
            for event in events:
                out.write(json.dumps(dict(event, run="hs")) + "\n")

    def test_the_cover_is_followed_and_a_stand_aside_is_told(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir)
            self.write(run_dir, {"kind": "hotseat_cover", "up": True, "reason": "turn_end",
                                 "player": 0, "turn": 5})
            monitor.poll()
            self.assertTrue(monitor.covered())
            self.assertEqual(lines, [], "the cover's ordinary comings and goings are quiet")
            self.write(run_dir, {"kind": "hotseat_cover", "up": False, "reason": "yield_quiet",
                                 "player": 1, "turn": 5, "quiet": 90, "between": 0})
            monitor.poll()
            self.assertFalse(monitor.covered())
            self.assertEqual(monitor.cover_yields, 1)
            self.assertIn("the cover stood aside for seat 1 (yield_quiet", "\n".join(lines))

    def test_the_screen_rescue_does_not_read_the_cover(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, lines = self.monitor(run_dir)
            self.write(run_dir,
                       {"kind": "hotseat_turn", "phase": "begin", "player": 1, "turn": 5,
                        "human": False},
                       {"kind": "hotseat_cover", "up": True, "reason": "civvis_turn",
                        "player": 1, "turn": 5})
            with patch.object(hotseat.time, "monotonic", return_value=12.0) as clock, \
                    patch.object(hotseat, "read_screen", side_effect=AssertionError("read")), \
                    patch.object(hotseat.popup_clear, "frontmost", return_value="Civ6"), \
                    patch.object(hotseat.operator_presence, "operator_active", return_value=False):
                def rescue_notes() -> int:
                    return sum("under the cover" in line for line in lines)

                hotseat.rescue_popup(monitor, lines.append)
                self.assertEqual(rescue_notes(), 1, "first rescue has no cooldown")
                clock.return_value = 71.0
                hotseat.rescue_popup(monitor, lines.append)
                self.assertEqual(rescue_notes(), 1)
                clock.return_value = 72.0
                hotseat.rescue_popup(monitor, lines.append)
                self.assertEqual(rescue_notes(), 2, "rescue is allowed again after 60 seconds")
                # A cover believed up for too long no longer stops the rescue.
                clock.return_value = monitor.cover_since + hotseat.Monitor.COVER_TRUST_S + 1
                self.assertFalse(monitor.covered())

    def test_the_banner_says_where_the_person_is(self) -> None:
        for overrides, want in (({}, "Your map is on the screen."),
                                ({"keep_handover": True}, 'Press "Start Turn" in Civ VI.')):
            with tempfile.TemporaryDirectory() as tmp, patch("builtins.print") as printed:
                monitor, _ = self.monitor(Path(tmp), **overrides)
                monitor.your_turn(7)
                self.assertIn(want, printed.call_args.args[0])


class SeriesGameTest(unittest.TestCase):
    """`--series N --game M`: which series game this is, for Civ VI's top bar
    (`install.series_title`)."""

    PERSON_SAVE_NAMES = ResumeRestoresTheGameTest.PERSON_SAVE_NAMES
    setUp = ResumeRestoresTheGameTest.setUp
    a_run = ResumeRestoresTheGameTest.a_run
    resumed = ResumeRestoresTheGameTest.resumed

    def config(self, args: argparse.Namespace) -> dict:
        return hotseat.hotseat_config(args, self.root, self.root / "orders.sqlite")

    def test_the_numbers_reach_the_install(self) -> None:
        table = ("--players", "6", "--civvis-seats", "3")
        numbered = self.config(self.resumed(*table, "--series", "6", "--game", "2"))
        self.assertEqual(install.series_title(numbered), "S6 G2")
        plain = self.config(self.resumed(*table))
        self.assertNotIn("HotseatSeriesGame", plain)
        self.assertIsNone(install.series_title(plain))

    def test_a_resumed_game_keeps_its_numbers(self) -> None:
        self.a_run(dict(LIVE_6P, HotseatSeriesGame=[6, 2]), 1000)
        fake_save(self.saves / "auto" / "AutoSave_0016.Civ6Save", *self.PERSON_SAVE_NAMES, stamp=2000)
        self.assertEqual(install.series_title(self.config(self.resumed("--resume"))), "S6 G2")
        # As tools/ops/series5.sh resumes a dropped game: the same numbers, said again.
        again = self.resumed("--series", "6", "--game", "2", "--resume")
        self.assertEqual(install.series_title(self.config(again)), "S6 G2")
        self.assertEqual({key: hotseat.table_settings(again, {})[key] for key in ("series", "game")},
                         {"series": 6, "game": 2}, "and the next resume reads them from table.json")

    def test_one_number_without_the_other_is_refused(self) -> None:
        for flags in (("--series", "6"), ("--game", "2"), ("--series", "6", "--game", "0")):
            with self.subTest(flags), contextlib.redirect_stderr(io.StringIO()) as said, \
                    contextlib.redirect_stdout(said), patch.object(hotseat, "run") as run, \
                    patch.object(hotseat, "read_current", return_value=None):
                self.assertNotEqual(hotseat.main(["--players", "6", "--civvis-seats", "3", *flags]), 0)
                run.assert_not_called()
                self.assertIn("--series and --game", said.getvalue())


class WatchTest(unittest.TestCase):
    """`--watch [SECONDS]`: every CIVVIS seat's turn played one action at a
    time, the camera on each, every action named (CivvisWatch.lua, `CivvisPace`
    in CivvisControlAgent.lua; their behaviour is mod/hotseat_watch_test.lua's)."""

    WATCH_KEYS = ("HotseatWatch", "HotseatWatchPace", "HotseatWatchBudget", "HotseatWatchMinPace",
                  "HotseatWatchRound")

    def config(self, **overrides) -> dict:
        return hotseat.hotseat_config(game_args(**overrides), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))

    def install(self, config: dict) -> Path:
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        with patch.object(install, "check_syntax", return_value=None):
            install._write_mod(Path(tmp.name), config)
        return Path(tmp.name)

    def started_with(self, *flags: str) -> argparse.Namespace:
        with patch.object(hotseat, "run", return_value=0) as run, \
                patch.object(hotseat, "read_current", return_value=None), \
                patch.object(hotseat, "strongest_agent", return_value="holy"):
            self.assertEqual(hotseat.main(list(flags)), 0)
        return run.call_args.args[0]

    @staticmethod
    def head(path: Path) -> str:
        return path.read_text().split("}\n", 1)[0]

    def test_a_watched_table_keeps_the_display_awake_on_a_mac(self) -> None:
        said: list[str] = []
        with patch.object(hotseat.sys, "platform", "darwin"), \
                patch.object(hotseat.shutil, "which", return_value="/usr/bin/caffeinate"), \
                patch.object(hotseat.subprocess, "Popen") as popen:
            self.assertTrue(hotseat.keep_display_awake(game_args(watch=1.5), said.append))
            argv = popen.call_args.args[0]
            self.assertEqual(argv[:4], ["/usr/bin/caffeinate", "-d", "-i", "-w"])
            self.assertEqual(argv[4], str(os.getpid()))   # released when the harness exits
            popen.reset_mock()
            self.assertFalse(hotseat.keep_display_awake(game_args(watch=None), said.append))
            popen.assert_not_called()
        with patch.object(hotseat.sys, "platform", "win32"), \
                patch.object(hotseat.subprocess, "Popen") as popen:
            self.assertFalse(hotseat.keep_display_awake(game_args(watch=1.5), said.append))
            popen.assert_not_called()
        self.assertEqual(len(said), 1)

    def test_the_watch_is_off_unless_asked_for(self) -> None:
        # Not even a nil key in any game that did not ask.
        for name, overrides in {"a person's game": {}, "the gated stand-in": {"auto_human": "gated"},
                                "unattended": {"players": 6, "civvis_seats": 2, "leader": None},
                                "see-through": {"see_through": True},
                                "fast animations": {"fast_animations": 3.0}}.items():
            with self.subTest(name):
                config = self.config(**overrides)
                for key in self.WATCH_KEYS + ("SeatLongTurnSeconds",):
                    self.assertNotIn(key, config)
                out = self.install(config)
                self.assertEqual(list(out.glob("CivvisWatch*")), [])
                self.assertNotIn("CivvisWatch", (out / "CivvisControl.modinfo").read_text())
                self.assertNotIn("HotseatWatch", self.head(out / "CivvisControlAgentSeat1.lua"))
        self.assertIsNone(self.started_with().watch)
        self.assertFalse(self.started_with().no_watch_round)

    def test_the_watch_keys_are_the_ones_the_flag_asks_for(self) -> None:
        self.assertEqual(self.started_with("--watch").watch, hotseat.WATCH_PACE)
        self.assertEqual(hotseat.WATCH_PACE, 1.5)
        self.assertEqual(self.started_with("--watch", "3").watch, 3.0)
        config = self.config(watch=self.started_with("--watch", "2.5").watch)
        self.assertIs(config["HotseatWatch"], True)
        self.assertEqual((config["HotseatWatchPace"], config["HotseatWatchBudget"],
                          config["HotseatWatchMinPace"], config["HotseatWatchRound"]),
                         (2.5, hotseat.WATCH_BUDGET, hotseat.WATCH_MIN_PACE, True))
        self.assertEqual((hotseat.WATCH_BUDGET, hotseat.WATCH_MIN_PACE), (75.0, 0.35))
        # A watched CIVVIS turn is long on purpose: the seat watch's 180 s
        # (CivvisControlHeartbeat.lua `SeatLongTurnSeconds`) would end it.
        self.assertEqual(config["SeatLongTurnSeconds"], hotseat.WATCH_LONG_TURN)
        self.assertGreater(hotseat.WATCH_LONG_TURN, hotseat.WATCH_BUDGET + 180)
        heartbeat = (Path(install.__file__).parent / "mod" / "CivvisControlHeartbeat.lua").read_text()
        self.assertIn("tonumber(cfg.SeatLongTurnSeconds) or 180", heartbeat)

    def test_the_watch_hides_and_hurries_nothing(self) -> None:
        """No cover, no wait bar, no quieted sound, no see-through, no faster
        animations: each would hide or hurry the turns the watch is for. The
        person's own hand-over is still pressed for them."""
        plain = self.config()
        self.assertEqual((plain["HotseatCover"], plain["HotseatCoverTimer"], plain["HotseatCoverSound"]),
                         (True, True, "music"), "a person's game is covered by default")
        asked = self.config(watch=1.5, see_through=True, fast_animations=3.0, fast_animations_rollover=True)
        self.assertEqual((asked["HotseatCover"], asked["HotseatCoverTimer"], asked["HotseatCoverSound"],
                          asked["HotseatSeeThrough"]), (False, False, "all", False))
        self.assertNotIn("HotseatFastAnimations", asked)
        self.assertNotIn("HotseatFastRollover", asked)
        self.assertIs(asked["HotseatAutoStart"], True)
        # ...as every context reads them: the agents, the HUD, the hand-over.
        out = self.install(asked)
        for name in ("CivvisControlAgentSeat1.lua", "CivvisControlHeartbeat.lua", "CivvisControlAutoClose.lua"):
            head = self.head(out / name)
            self.assertIn("HotseatSeeThrough = false,", head, name)
            self.assertNotIn("HotseatFastAnimations", head, name)
        # The cover's context is installed with its switch off; the
        # see-through's gameplay script not at all.
        self.assertIn("HotseatCover = false,", self.head(out / "CivvisHotseatCover.lua"))
        self.assertFalse((out / "CivvisHotseatObserver.lua").exists())
        self.assertFalse((out / "CivvisHotseatView.lua").exists())
        self.assertIn("SeatLongTurnSeconds = 600,", self.head(out / "CivvisControlHeartbeat.lua"))

    def test_every_context_that_reads_the_watch_is_given_it(self) -> None:
        config = self.config(watch=1.5)
        out = self.install(config)
        # Every CIVVIS seat's agent paces its turn (`CivvisPace.on`)...
        for seat in config["HotseatSeats"]:
            head = self.head(out / f"CivvisControlAgentSeat{seat}.lua")
            for line in ("HotseatWatch = true,", "HotseatWatchPace = 1.5,", "HotseatWatchBudget = 75.0,",
                         "HotseatWatchMinPace = 0.35,", "Hotseat = true,", "CivvisDecides = true,"):
                self.assertIn(line, head, seat)
            self.assertNotIn("RequireHarness = true", head)
        # ...and the overlay reads the run's whole table: who sits where, by name.
        script = (out / "CivvisWatch.lua").read_text()
        self.assertTrue(script.startswith(install.prelude(config)))
        head = self.head(out / "CivvisWatch.lua")
        for line in ("HotseatWatch = true,", "HotseatWatchRound = true,",
                     f"HotseatSeats = {install.lua_value([1, 2, 3])},",
                     f"HotseatHumanSeats = {install.lua_value([0])},", '["1"] = "CIVVIS jack 1"'):
            self.assertIn(line, head)
        self.assertIn("CivvisWatch.arm();", script)
        tree = ET.parse(out / "CivvisControl.modinfo").getroot()
        files = {f.text for f in tree.find("./Files")}
        self.assertTrue({"CivvisWatch.lua", "CivvisWatch.xml"} <= files)
        contexts = [f.text for f in tree.findall("./InGameActions/AddUserInterfaces[@id='CivvisWatchUI']/File")]
        self.assertEqual(contexts, ["CivvisWatch.xml"])
        for action in tree.find("./InGameActions"):
            for named in action.findall("File"):
                self.assertIn(named.text, files)

    def test_the_watch_plays_an_unattended_table_too(self) -> None:
        args = self.started_with("--duel", "--self-play", "--watch")
        self.assertEqual((args.civvis_seats, args.watch), (2, 1.5))
        args = self.started_with("--players", "6", "--civvis-seats", "2", "--watch", "4")
        self.assertEqual((args.civvis_seats, args.watch), (2, 4.0))
        config = self.config(players=6, civvis_seats=2, leader=None, watch=4.0)
        self.assertEqual((config["HotseatSeats"], config["HotseatHumanSeats"]), ([0, 1], []))
        self.assertIs(config["HotseatWatch"], True)
        self.assertTrue(install.hotseat_watch_wanted(config))
        out = self.install(config)
        self.assertTrue((out / "CivvisWatch.lua").is_file())
        self.assertIn(f"HotseatHumanSeats = {install.lua_value([])},", self.head(out / "CivvisWatch.lua"))
        for seat in (0, 1):
            self.assertIn("HotseatWatchPace = 4.0,", self.head(out / f"CivvisControlAgentSeat{seat}.lua"))

    def test_the_pace_is_one_a_person_can_follow(self) -> None:
        for text, want in (("0.5", 0.5), ("1.5", 1.5), ("6", 6.0)):
            self.assertEqual(hotseat_options.watch_pace(text), want)
        for text in ("0.49", "6.01", "0", "-1", "nan", "inf"):
            with self.subTest(text), self.assertRaises(argparse.ArgumentTypeError):
                hotseat_options.watch_pace(text)
        with self.assertRaises(ValueError):
            hotseat_options.watch_pace("fast")
        with patch.object(hotseat, "run") as ran, \
                patch.object(hotseat, "read_current", return_value=None), \
                contextlib.redirect_stderr(io.StringIO()) as err:
            for argv in (["--watch", "0.3"], ["--watch", "10"], ["--watch", "slow"]):
                with self.subTest(argv=argv), self.assertRaises(SystemExit):
                    hotseat.main(argv)
            self.assertFalse(ran.called, "refused before anything starts")
        self.assertIn("--watch takes 0.5-6 seconds an action", err.getvalue())

    def test_no_watch_round_drops_the_side_by_side_panel(self) -> None:
        args = self.started_with("--watch", "--no-watch-round")
        self.assertTrue(args.no_watch_round)
        config = self.config(watch=args.watch, no_watch_round=True)
        self.assertIs(config["HotseatWatchRound"], False)
        self.assertIs(config["HotseatWatch"], True, "the watch itself stays")
        self.assertIn("HotseatWatchRound = false,", self.head(self.install(config) / "CivvisWatch.lua"))
        self.assertNotIn("side by side", hotseat.watch_note(game_args(watch=1.5, no_watch_round=True), config))

    def test_a_watched_table_shows_one_civvis_window_unless_asked_for_all(self) -> None:
        config = self.config(watch=self.started_with("--watch").watch)
        self.assertIs(config["HotseatWatchOneWindow"], True)
        self.assertIn("HotseatWatchOneWindow = true,", self.head(self.install(config) / "CivvisWatch.lua"))
        self.assertIn("in one CIVVIS window", hotseat.watch_note(game_args(watch=1.5), config))
        args = self.started_with("--watch", "--watch-all-panels")
        config = self.config(watch=args.watch, watch_all_panels=args.watch_all_panels)
        self.assertIs(config["HotseatWatchOneWindow"], False)
        said = hotseat.watch_note(game_args(watch=1.5, watch_all_panels=True), config)
        self.assertIn("policy changes show what was swapped", said)
        self.assertIn("side by side", said)

    def test_the_log_says_what_the_watch_does_and_when_it_is_off(self) -> None:
        self.assertIsNone(hotseat.watch_note(game_args(), self.config()))
        said = hotseat.watch_note(game_args(watch=2.0), self.config(watch=2.0))
        self.assertIn("one action at a time, about 2 s each", said)
        self.assertIn("near 75 s", said)
        self.assertIn("every action named in one CIVVIS window", said)
        self.assertNotIn("set aside", said)
        both = game_args(watch=1.5, fast_animations=3.0, see_through=True)
        self.assertIn("(--fast-animations, --see-through set aside: they hurry or hide those turns)",
                      hotseat.watch_note(both, self.config(watch=1.5, fast_animations=3.0, see_through=True)))
        lobby = hotseat.manual_lobby_config(game_args(watch=1.5), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual(hotseat.watch_note(game_args(watch=1.5), lobby),
                         "--watch needs a table this harness sets up (not --manual-lobby, whose "
                         "install a person keeps): off for this game")

    def test_a_manual_lobby_asked_for_the_watch_is_the_manual_lobby(self) -> None:
        """The person-facing install never carries the watch, and the log says
        it is off for this game: so nothing else may change either (the
        person's cover, its sound and wait bar, the seat watch's 180 s)."""
        paths = (Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        lobby = hotseat.manual_lobby_config(game_args(watch=1.5), *paths)
        self.assertFalse(install.hotseat_watch_wanted(lobby))
        plain = hotseat.manual_lobby_config(game_args(), *paths)
        self.assertEqual({key: (plain.get(key), lobby.get(key)) for key in set(plain) | set(lobby)
                          if plain.get(key) != lobby.get(key)}, {})

    def test_an_attach_watches_the_game_it_was_installed_for(self) -> None:
        def attached(installed: dict) -> argparse.Namespace:
            with tempfile.TemporaryDirectory() as tmp, \
                    patch.object(hotseat, "RUN_ROOT", Path(tmp)), \
                    patch.object(hotseat.modinstall, "installed_config", return_value=installed), \
                    patch.object(hotseat.env, "game_pids", return_value=[4242]), \
                    patch.object(hotseat.gamelock, "acquire", return_value=False), \
                    patch.object(hotseat.gamelock, "foreign_run", return_value="another run"), \
                    contextlib.redirect_stdout(io.StringIO()):
                args = game_args(attach=True, tag=None, name=None, watch=None, no_watch_round=False)
                self.assertEqual(hotseat.run(args), 6)
            return args

        watched = attached(self.config(watch=2.5, no_watch_round=True))
        self.assertEqual((watched.watch, watched.no_watch_round), (2.5, True))
        self.assertEqual(hotseat.hotseat_config(watched, Path("/tmp/r"), Path("/tmp/r/o.sqlite"))["HotseatWatchPace"],
                         2.5)
        plain = attached(self.config())
        self.assertEqual((plain.watch, plain.no_watch_round), (None, False))
        # An install from before the pace was written down watches at the default.
        old = self.config(watch=2.5)
        del old["HotseatWatchPace"]
        self.assertEqual(attached(old).watch, hotseat.WATCH_PACE)


class PersonBoardTest(unittest.TestCase):
    """`--person-board`: the person's own board is written and relayed beside
    the CIVVIS seats', under a run of its own, for a mirror of the game as
    their seat sees it (CivvisPersonBoard.lua; what it writes is
    mod/person_board_test.lua's)."""

    config = WatchTest.config
    started_with = WatchTest.started_with

    def test_it_is_off_unless_asked_for_and_only_a_person_has_one(self) -> None:
        for name, overrides in {"a person's game": {}, "see-through": {"see_through": True},
                                "watched": {"watch": 1.5}}.items():
            with self.subTest(name):
                self.assertNotIn("HotseatPersonBoard", self.config(**overrides))
        asked = self.config(person_board=True)
        self.assertIs(asked["HotseatPersonBoard"], True)
        self.assertTrue(install.hotseat_person_board_wanted(asked))
        # Nobody's seat has no board of a person's: asked for or not.
        for name, overrides in {"unattended": {"players": 6, "civvis_seats": 2, "leader": None},
                                "the test stub": {"auto_human": "stub"}}.items():
            with self.subTest(name):
                config = self.config(person_board=True, **overrides)
                self.assertNotIn("HotseatPersonBoard", config)
                self.assertFalse(install.hotseat_person_board_wanted(config))

    def test_the_flag_reaches_the_game_and_a_resume_keeps_it(self) -> None:
        self.assertIs(self.started_with("--duel", "--person-board").person_board, True)
        self.assertIs(self.started_with("--duel").person_board, False)
        self.assertIn("person_board", hotseat.CHOICES)
        self.assertEqual(hotseat.flag("person_board"), "--person-board")

    def test_the_board_is_relayed_to_a_folder_of_its_own(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "hs"
            log = Path(tmp) / "Automation.log"
            log.write_text("")
            asked = self.config(person_board=True)
            with patch.object(hotseat.watch, "EventLogBridge") as bridge:
                made = hotseat.person_board_bridges(asked, run_dir)
                self.assertEqual(len(made), 1)
                tag = install.hotseat_person_tag(asked["RunTag"], hotseat.HUMAN_SEAT)
                bridge.assert_called_once_with(run_dir / tag, tag=tag)
                bridge.reset_mock()
                self.assertEqual(hotseat.person_board_bridges(self.config(), run_dir), [])
                bridge.assert_not_called()
            # A real relay: the board's records and no other run's reach it.
            tag = install.hotseat_person_tag(asked["RunTag"], hotseat.HUMAN_SEAT)
            seat = install.hotseat_seat_tag(asked["RunTag"], 1)
            relay = hotseat.watch.EventLogBridge(run_dir / tag, tag=tag, log_path=log)
            with log.open("a") as out:
                for run, kind in ((tag, "seat"), (seat, "state"), (asked["RunTag"], "person_board_flush"),
                                  (tag, "state")):
                    out.write(f'CIVVISJSON {{"kind":"{kind}","ctx":"person","run":"{run}","turn":3}}\n')
            relay.pump()
            lines = [json.loads(line) for line in (run_dir / tag / "events.jsonl").read_text().splitlines()]
            self.assertEqual([(row["kind"], row["run"]) for row in lines], [("seat", tag), ("state", tag)])
            self.assertFalse((run_dir / seat).exists())

    def test_the_log_says_where_the_board_is_or_why_there_is_none(self) -> None:
        self.assertIsNone(hotseat.person_board_note(game_args(), self.config()))
        asked = self.config(person_board=True)
        note = hotseat.person_board_note(game_args(person_board=True), asked, Path("/tmp/r"))
        self.assertIn(str(Path("/tmp/r") / install.hotseat_person_tag(asked["RunTag"], 0)), note)
        unattended = {"players": 6, "civvis_seats": 2, "leader": None, "person_board": True}
        note = hotseat.person_board_note(game_args(**unattended), self.config(**unattended))
        self.assertIn("off for this game", note)


class DuelUnderYourNameTest(unittest.TestCase):
    """`--duel --name dev`: one against one with the strongest agent, the
    person's seat under their name, and the ending kept for their Elo."""

    def test_the_strongest_agent_is_the_roster_agent_the_published_fit_rates_highest(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            fit = Path(tmp) / "elo.json"
            # The game's own AI and an agent no live seat plays are not candidates.
            fit.write_text(json.dumps({"ratings": {
                "civ6:deity": {"elo": 1900}, "stock": {"elo": 1600}, "forward": {"elo": 1500},
                "holy": {"elo": 1400}, "tourist": {"elo": 1450}, "jack": {"elo": 1100}}}))
            self.assertEqual(hotseat.strongest_agent(fit), "forward")
            self.assertEqual(hotseat.strongest_agent(Path(tmp) / "no-fit.json"), "jack")
        # The repository's own published fit rates a roster agent.
        self.assertIn(hotseat.strongest_agent(), hotseat.AGENT_LANES)

    def started_with(self, *flags: str) -> argparse.Namespace:
        with patch.object(hotseat, "run", return_value=0) as run, \
                patch.object(hotseat, "read_current", return_value=None), \
                patch.object(hotseat, "strongest_agent", return_value="holy"):
            self.assertEqual(hotseat.main(list(flags)), 0)
        return run.call_args.args[0]

    # Not the agent the published fit of this setup happens to rate highest.
    @patch.object(hotseat, "PUBLISHED_ELO", Path("/no-published-fit/strategy_elo.json"))
    def test_a_duel_is_two_players_on_a_duel_map_against_the_strongest(self) -> None:
        args = self.started_with("--duel", "--name", "dev", "--leader", "LEADER_GILGAMESH")
        self.assertEqual((args.players, args.map_size, args.map), (2, "MAPSIZE_DUEL", "Pangaea.lua"))
        self.assertEqual((args.agents, args.name, args.leader), (["holy"], "dev", "LEADER_GILGAMESH"))
        # Another agent can be named, and `strongest` is a name anywhere in the list.
        self.assertEqual(self.started_with("--duel", "--agents", "tourist").agents, ["tourist"])
        self.assertEqual(self.started_with("--agents", "jack,strongest").agents, ["jack", "holy"])

    def test_strongest_uses_the_rating_for_the_exact_game_settings(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            general = Path(tmp) / "strategy_elo.json"
            profile = Path(tmp) / "strategy_elo_pangaea2_no_religion.json"
            fit = {"protocol": 1, "setup": "pangaea2-no-religion",
                   "map": "pangaea", "players": 2, "speed": "online", "turns": 250,
                   "victory_conditions": ["science", "culture", "diplomatic", "domination", "score"],
                   "ratings": {"swing": {"elo": 1400}, "holy": {"elo": 900},
                               "civ6:prince": {"elo": 1500}, "tally": {"elo": 1450}}}
            profile.write_text(json.dumps(fit))
            with patch.object(hotseat, "PUBLISHED_ELO", general):
                flags = ("--duel", "--victories-off", "VICTORY_RELIGIOUS")
                self.assertEqual(self.started_with(*flags).agents, ["tally"])
                self.assertEqual(self.started_with(*flags, "--agents", "holy").agents, ["holy"])
                for other in (("--map", "Continents.lua"), ("--max-turns", "249"),
                              ("--speed", "GAMESPEED_STANDARD"), ("--hold-start",),
                              ("--difficulty", "DIFFICULTY_DEITY")):
                    self.assertEqual(self.started_with(*flags, *other).agents, ["holy"], other)
                self.assertEqual(self.started_with("--duel").agents, ["holy"])
                profile.with_name("strategy_elo_duplicated_fit.json").write_text(json.dumps(fit))
                self.assertEqual(self.started_with(*flags).agents, ["holy"],
                                 "ambiguous matches cannot borrow a rating")

    def test_a_name_the_game_and_the_record_cannot_carry_is_refused(self) -> None:
        for bad in ("", " dev", "x" * 25, 'de"v', "dev\n", "<b>"):
            with patch.object(hotseat, "run") as run, \
                    patch.object(hotseat, "read_current", return_value=None):
                self.assertEqual(hotseat.main(["--name", bad]), 2, repr(bad))
                run.assert_not_called()

    def test_the_hand_over_screen_is_told_the_persons_name(self) -> None:
        config = hotseat.hotseat_config(game_args(players=2, name="dev", agents=["holy"]),
                                        Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual(config["HotseatPersonName"], "dev")
        self.assertEqual(config["HotseatHumanSeats"], [0])
        self.assertEqual(config["HotseatNames"], {"1": "CIVVIS LeapOfFaith"})
        self.assertEqual(config["HotseatSeatAgents"], {"1": "holy"})
        # The agent's lane reaches its seat's context in the mod, as it reaches
        # its decision worker: the seat plays one lane, not two.
        self.assertEqual(config["HotseatSeatLanes"], {"1": "religious"})
        self.assertEqual(install.hotseat_seat_config(config, 1)["VictoryLane"], "religious")
        self.assertNotIn("HotseatSeatLanes", install.hotseat_seat_config(config, 1))
        self.assertEqual(hotseat.seat_lanes(game_args(players=2, agents=["holy"]), [1]), {1: "religious"})
        mixed = hotseat.hotseat_config(game_args(agents=["tourist"]), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual([install.hotseat_seat_config(mixed, seat)["VictoryLane"] for seat in (1, 2, 3)],
                         ["culture", "civvis", "civvis"])
        # No `--agents`: every seat keeps the table's lane.
        plain = hotseat.hotseat_config(game_args(), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual((plain["HotseatSeatLanes"], install.hotseat_seat_config(plain, 2)["VictoryLane"]),
                         ({}, "civvis"))
        # A test stub's seat and an unattended table have no person to name.
        for nobody in (game_args(name="dev", auto_human="stub"),
                       game_args(name="dev", players=6, civvis_seats=1, leader=None)):
            self.assertEqual(hotseat.hotseat_config(nobody, Path("/tmp/r"),
                                                    Path("/tmp/r/o.sqlite"))["HotseatPersonName"], "")
        # Asked for no name, the seat stays the game's own "Player 1".
        self.assertEqual(hotseat.hotseat_config(game_args(), Path("/tmp/r"),
                                                Path("/tmp/r/o.sqlite"))["HotseatPersonName"], "")

    def duel(self, run_dir: Path, **more) -> tuple["hotseat.Monitor", argparse.Namespace, list]:
        args = game_args(players=2, map_size="MAPSIZE_DUEL", name="dev", agents=["holy"],
                         leader="LEADER_GILGAMESH", victories_off=[], **more)
        lines: list[str] = []
        monitor = hotseat.Monitor(run_dir, "hs", [1], args, lines.append)
        self.addCleanup(monitor.close)
        return monitor, args, lines

    @staticmethod
    def event(run_dir: Path, where: str, **event) -> None:
        target = run_dir / where
        target.parent.mkdir(exist_ok=True)
        with target.open("a") as out:
            out.write(json.dumps(event) + "\n")

    def test_a_persons_table_keeps_its_ending_and_who_played(self) -> None:
        import people_elo

        began = {"started": "2026-11-27T06:30:00Z", "revision": "945f056d"}
        for team, winner in ((1, "holy"), (0, "person")):
            with tempfile.TemporaryDirectory() as tmp:
                run_dir = Path(tmp)
                monitor, args, lines = self.duel(run_dir)
                self.event(run_dir, "events.jsonl", kind="hotseat_person", seat=0,
                           applied=True, shown="dev")
                self.event(run_dir, "hs-p1/events.jsonl", kind="seat",
                           civ="CIVILIZATION_ARABIA", team=1)
                self.event(run_dir, "hs-p1/events.jsonl", kind="victory", team=team, victory=4,
                           victory_type="VICTORY_RELIGIOUS", turn=143)
                monitor.poll()
                self.assertIn("seat 0 is named 'dev' in the game", lines)
                self.assertEqual(monitor.name(0), "dev (you, seat 0)")
                record = hotseat.table_record(monitor, args, [1], began)
                self.assertEqual(record["result"]["ours"], team == 1)
                self.assertEqual(record["result"]["victory_type"], "VICTORY_RELIGIOUS")
                self.assertEqual((record["person"], record["leader"], record["seat_agents"]),
                                 ("dev", "LEADER_GILGAMESH", {1: "holy"}))
                self.assertEqual((record["started"], record["revision"]),
                                 ("2026-11-27T06:30:00Z", "945f056d"))
                # ...and it is the line the people's record takes, through JSON
                # as summary.json carries it.
                summary = json.loads(json.dumps({"tag": "hs", "utc": "2026-11-27T09:00:00Z", **record}))
                row = people_elo.game_row(summary)
                self.assertEqual((row["person"], row["agents"], row["winner"], row["victory"],
                                  row["turn"], row["at"], row["diplomatic"]),
                                 ("dev", ["holy"], winner, "VICTORY_RELIGIOUS", 143,
                                  "2026-11-27T06:30:00Z", True))

    def test_a_test_stubs_game_keeps_no_ending_and_a_name_not_taken_is_said(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args, lines = self.duel(run_dir)
            self.event(run_dir, "events.jsonl", kind="hotseat_person", seat=0,
                       applied=False, shown="Player 1")
            monitor.poll()
            self.assertIn("seat 0 is named 'Player 1' in the game (the name was NOT taken)", lines)
        with tempfile.TemporaryDirectory() as tmp:
            monitor, args, _ = self.duel(Path(tmp), auto_human="stub")
            self.assertEqual(hotseat.table_record(monitor, args, [1], {}), {})

    def test_a_finished_game_under_a_name_is_put_on_the_peoples_record(self) -> None:
        lines: list[str] = []
        done = argparse.Namespace(returncode=2, stdout="", stderr="people_elo: not recorded: why\n")
        with patch.object(hotseat.subprocess, "run", return_value=done) as ran:
            hotseat.record_person_game(Path("/tmp/run"), lines.append)
        self.assertEqual(ran.call_args.args[0][1:], [str(hotseat.HERE / "people_elo.py"), "record", "/tmp/run"])
        self.assertEqual(lines[0], "[people] people_elo: not recorded: why")
        self.assertIn("NOT put on the people's record (exit 2)", lines[1])
        # A game given up is CIVVIS's, and says so.
        with patch.object(hotseat.subprocess, "run", return_value=done) as ran:
            hotseat.record_person_game(Path("/tmp/run"), lines.append, resigned=True)
        self.assertEqual(ran.call_args.args[0][2:],
                         ["record", "/tmp/run", "--winner", "civvis", "--victory", "resignation"])
        self.assertIn("`tools/people_elo.py record /tmp/run --winner civvis --victory resignation` "
                      "tries again", lines[-1])

    def test_resigning_is_a_stop_that_says_so(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            current = {"pid": 4242, "tag": "duel-dev", "run_dir": str(run_dir)}
            alive = iter([True, True, False, False])
            with patch.object(hotseat, "read_current", return_value=current), \
                    patch.object(hotseat, "harness_alive", side_effect=lambda pid: next(alive, False)), \
                    patch.object(hotseat.os, "kill") as kill, patch.object(hotseat.time, "sleep"), \
                    contextlib.redirect_stdout(io.StringIO()):
                self.assertEqual(hotseat.main(["--stop", "--quit-game", "--resign"]), 0)
            kill.assert_called_once()
            request = json.loads((run_dir / "stop.json").read_text())
            self.assertEqual((request["quit_game"], request["resign"]), (True, True))
            with patch.object(hotseat, "read_current", return_value=current), \
                    patch.object(hotseat, "harness_alive", side_effect=[True, False, False]), \
                    patch.object(hotseat.os, "kill"), patch.object(hotseat.time, "sleep"), \
                    contextlib.redirect_stdout(io.StringIO()):
                hotseat.main(["--stop"])
            self.assertIs(json.loads((run_dir / "stop.json").read_text())["resign"], False)

    def test_the_ending_carries_the_games_own_time_for_it(self) -> None:
        self.assertEqual(hotseat.ended_at({"t": 1795762751}), {"at": "2026-11-27T06:59:11Z"})
        self.assertEqual(hotseat.ended_at({"turn": 3}), {})
        self.assertEqual(hotseat.ended_at({"t": "soon"}), {})
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args, _ = self.duel(run_dir)
            self.event(run_dir, "hs-p1/events.jsonl", kind="victory", team=0, victory=1,
                       victory_type="VICTORY_CULTURE", turn=150, t=1795762751)
            monitor.poll()
            self.assertEqual(monitor.result["at"], "2026-11-27T06:59:11Z")
        # Every table's record says when it began and at which revision.
        with tempfile.TemporaryDirectory() as tmp:
            args = game_args(players=2, civvis_seats=2, agents=["jack", "holy"], victories_off=[])
            monitor = hotseat.Monitor(Path(tmp), "hs", [0, 1], args, lambda m: None)
            self.addCleanup(monitor.close)
            record = hotseat.table_record(monitor, args, [0, 1],
                                          {"started": "2026-11-27T06:54:17Z", "revision": "945f056d"})
            self.assertEqual((record["started"], record["revision"]), ("2026-11-27T06:54:17Z", "945f056d"))
            self.assertNotIn("person", record)


def people_elo_said(row: dict) -> str:
    import people_elo

    return people_elo.said(row)


class PersonsEndingTest(unittest.TestCase):
    """No person's game has finished yet (2026-11-28), so the path from a
    game's ending to the people's record has only tests. The table is the
    live game's (hotseat-20261128T031456Z): dev in seat 0 as Gilgamesh
    against holy, tourist, moonshot, siege and jack, 6 players on Continents
    Small. Each ending goes through the harness's record and the command it
    runs (`people_elo.py record`, here with --dry-run: nothing is pushed)."""

    AGENTS = ["holy", "tourist", "moonshot", "siege", "jack"]
    BEGAN = {"started": "2026-11-28T03:14:56Z", "revision": "0512deb6"}

    def table(self, run_dir: Path) -> tuple["hotseat.Monitor", argparse.Namespace]:
        args = game_args(players=6, map="Continents.lua", map_size="MAPSIZE_SMALL",
                         difficulty="DIFFICULTY_PRINCE", leader="LEADER_GILGAMESH", name="dev",
                         agents=list(self.AGENTS), victories_off=[])
        monitor = hotseat.Monitor(run_dir, "hs", [1, 2, 3, 4, 5], args, lambda m: None)
        self.addCleanup(monitor.close)
        for seat in (1, 2, 3, 4, 5):
            self.event(run_dir, f"hs-p{seat}/events.jsonl", kind="seat", team=seat, player=seat,
                       civ="CIVILIZATION_X")
        return monitor, args

    @staticmethod
    def event(run_dir: Path, where: str, **event) -> None:
        target = run_dir / where
        target.parent.mkdir(exist_ok=True)
        with target.open("a") as out:
            out.write(json.dumps(event) + "\n")

    def recorded(self, run_dir: Path, monitor, args, *, resigned: bool = False,
                 reason: str = "game over") -> tuple[dict, list[str]]:
        """The summary as `run` writes it, and the line `record_person_game`'s
        command makes of it."""
        import people_elo

        with contextlib.redirect_stdout(io.StringIO()):
            monitor.poll()
        summary = {"tag": "hs", "utc": "2026-11-28T09:00:00Z", "reason": reason,
                   **hotseat.table_record(monitor, args, [1, 2, 3, 4, 5], dict(self.BEGAN))}
        (run_dir / "summary.json").write_text(json.dumps(summary, indent=2))
        lines: list[str] = []
        documents: list[str] = []

        def run(command, **_):
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = people_elo.main([*command[2:], "--dry-run"])
            documents.append(out.getvalue())
            # The real harness echoes stderr too (Python 3.14 can emit
            # ResourceWarnings here). It is not part of the CLI's JSON.
            err.write("dry-run diagnostic\n")
            return argparse.Namespace(returncode=code, stdout=out.getvalue(), stderr=err.getvalue())

        with patch.object(hotseat.subprocess, "run", side_effect=run):
            hotseat.record_person_game(run_dir, lines.append, resigned=resigned)
        self.assertEqual(len(documents), 1)
        for line in documents[0].splitlines():
            self.assertIn(f"[people] {line}", lines)
        self.assertIn("[people] dry-run diagnostic", lines)
        return json.loads(documents[0]), lines

    def test_a_civvis_seat_wins(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "hs-p3/events.jsonl", kind="victory", team=3, victory=2,
                       victory_type="VICTORY_TECHNOLOGY", turn=180, t=1795800000)
            row, _ = self.recorded(run_dir, monitor, args)
            self.assertEqual((row["winner"], row["victory"], row["turn"]), ("moonshot", "VICTORY_TECHNOLOGY", 180))
            self.assertEqual((row["person"], row["leader"], row["agents"], row["players"]),
                             ("dev", "LEADER_GILGAMESH", self.AGENTS, 6))
            self.assertEqual((row["at"], row["ended"], row["map_size"], row["diplomatic"]),
                             ("2026-11-28T03:14:56Z", "2026-11-27T17:20:00Z", "MAPSIZE_SMALL", True))

    def test_the_person_wins(self) -> None:
        for where in ("hs-p2/events.jsonl", "events.jsonl"):
            # From a CIVVIS seat's context, or from the table's own log (where
            # an ending raised on the person's own turn would have to come from).
            with tempfile.TemporaryDirectory() as tmp, self.subTest(where):
                run_dir = Path(tmp)
                monitor, args = self.table(run_dir)
                self.event(run_dir, where, kind="victory", team=0, victory=3,
                           victory_type="VICTORY_CULTURE", turn=201, t=1795800000)
                row, _ = self.recorded(run_dir, monitor, args)
                self.assertEqual((row["winner"], row["victory"], row["turn"]), ("person", "VICTORY_CULTURE", 201))

    def test_the_turn_limit_ends_it_on_score(self) -> None:
        # Civ VI ends a game at its turn limit with a Score victory, a victory
        # row like any other (CivvisControlAgent.lua: "a victory row too"):
        # VICTORY_SCORE, index 0 on this install (the live game's own
        # `victory_types`; Victories.xml:553, the max turn reached). Written
        # by the seat that was local, or by the table whoever was.
        for where, team, winner in (("hs-p5/events.jsonl", 2, "tourist"), ("hs-p5/events.jsonl", 0, "person"),
                                    ("events.jsonl", 2, "tourist"), ("events.jsonl", 0, "person")):
            with tempfile.TemporaryDirectory() as tmp, self.subTest(where=where, winner=winner):
                run_dir = Path(tmp)
                monitor, args = self.table(run_dir)
                members = {"members": [team], "ctx": "heartbeat"} if where == "events.jsonl" else {}
                self.event(run_dir, where, kind="victory", team=team, victory=0,
                           victory_type="VICTORY_SCORE", turn=251, t=1795800000, **members)
                row, _ = self.recorded(run_dir, monitor, args)
                self.assertEqual((row["winner"], row["victory"], row["turn"]), (winner, "VICTORY_SCORE", 251))

    #: The table's own record of a victory, exactly as CivvisControlHeartbeat.lua
    #: writes it (`CivvisEnding.onVictory`, heartbeat_test.lua): a culture win
    #: raised on the person's own turn, when no seat's context is open.
    TABLE_VICTORY = {"ctx": "heartbeat", "kind": "victory", "run": "hs", "t": 1795850000, "turn": 201, "team": 0,
                     "victory": 3, "victory_type": "VICTORY_CULTURE", "members": [0], "source": "table",
                     "local_player": 0}

    def test_a_victory_on_the_persons_own_turn_is_read_from_the_tables_record(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "events.jsonl", **self.TABLE_VICTORY)
            row, _ = self.recorded(run_dir, monitor, args)
            self.assertEqual((row["winner"], row["victory"], row["turn"], row["ended"]),
                             ("person", "VICTORY_CULTURE", 201, "2026-11-28T07:13:20Z"))
            self.assertEqual((monitor.result["members"], monitor.result["person"], monitor.result["ours"]),
                             ([0], True, False))

    def test_the_tables_record_names_the_winner_where_a_team_number_does_not(self) -> None:
        # The seats' own `seat` records name no team (the live game's are all
        # null), so a seat's record of a team that is not a seat number read
        # as nobody's seat: the person's win. The table's players say whose.
        for where in ("events.jsonl", "hs-p4/events.jsonl"):
            with tempfile.TemporaryDirectory() as tmp, self.subTest(where):
                run_dir = Path(tmp)
                monitor, args = self.table(run_dir)
                self.event(run_dir, where, **{**self.TABLE_VICTORY, "team": 7, "members": [4],
                                              "victory_type": "VICTORY_CONQUEST", "victory": 2})
                row, _ = self.recorded(run_dir, monitor, args)
                self.assertEqual(row["winner"], "siege")
                self.assertEqual((monitor.result["winner_seat"], monitor.result["person"]), (4, False))
        # The seat's record first (team only), the table's after it: the
        # table's players decide, and the first record's clock stays.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "hs-p4/events.jsonl", kind="victory", team=7, victory=2,
                       victory_type="VICTORY_CONQUEST", turn=140, t=1795800000)
            with contextlib.redirect_stdout(io.StringIO()):
                monitor.poll()
            self.assertEqual((monitor.result["ours"], monitor.result.get("members")), (False, None))
            self.event(run_dir, "events.jsonl", **{**self.TABLE_VICTORY, "team": 7, "members": [4],
                                                   "turn": 140, "t": 1795800001})
            row, _ = self.recorded(run_dir, monitor, args)
            self.assertEqual((row["winner"], row["ended"]), ("siege", "2026-11-27T17:20:00Z"))

    def test_the_first_victory_stands_through_one_more_turn(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "events.jsonl", **self.TABLE_VICTORY)
            first, _ = self.recorded(run_dir, monitor, args)
            # Played on: a later victory of another team, from the table and
            # from a seat, and the seat's own word on the first one.
            self.event(run_dir, "events.jsonl", **{**self.TABLE_VICTORY, "team": 3, "members": [3],
                                                   "turn": 230, "t": 1795900000})
            self.event(run_dir, "hs-p3/events.jsonl", kind="victory", team=3, victory=5, turn=231, t=1795900100)
            self.event(run_dir, "hs-p2/events.jsonl", kind="victory", team=0, victory=3, turn=201, t=1795850001)
            last, _ = self.recorded(run_dir, monitor, args, reason="Civ VI closed")
            self.assertEqual(first, last)
            self.assertEqual(last["winner"], "person")
        # The first word a seat's (no players named), a later victory the
        # table's: the later one is another ending, not a better word on it.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "hs-p2/events.jsonl", kind="victory", team=0, victory=3,
                       victory_type="VICTORY_CULTURE", turn=201, t=1795850000)
            first, _ = self.recorded(run_dir, monitor, args)
            self.event(run_dir, "events.jsonl", **{**self.TABLE_VICTORY, "team": 3, "members": [3],
                                                   "turn": 230, "t": 1795900000})
            last, _ = self.recorded(run_dir, monitor, args, reason="Civ VI closed")
            self.assertEqual((first, last["winner"]), (last, "person"))

    #: The table's record of an elimination, exactly as CivvisControlHeartbeat.lua
    #: writes it (`CivvisEnding.defeat`, heartbeat_test.lua): the person's last
    #: city went to seat 3, on seat 3's turn.
    TABLE_DEFEAT = {"ctx": "heartbeat", "kind": "defeat", "run": "hs", "t": 1795850000, "turn": 88, "player": 0,
                    "defeat": 0, "defeat_type": "DEFEAT_DEFAULT", "by": 3, "how": "event", "source": "table",
                    "local_player": 3}

    def test_the_person_eliminated_is_their_loss_to_the_seat_that_took_their_last_city(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "events.jsonl", **self.TABLE_DEFEAT)
            row, _ = self.recorded(run_dir, monitor, args)
            self.assertEqual((row["winner"], row["victory"], row["turn"], row["ended"]),
                             ("moonshot", "elimination", 88, "2026-11-28T07:13:20Z"))
            self.assertEqual(monitor.defeated, set(), "the person's seat is not a CIVVIS seat")
            # The CIVVIS seats play on, and the first ending stands: a later
            # victory, or the rest eliminated, changes nothing.
            self.event(run_dir, "events.jsonl", **{**self.TABLE_VICTORY, "team": 2, "members": [2], "turn": 140})
            last, _ = self.recorded(run_dir, monitor, args, reason="Civ VI closed")
            self.assertEqual(row, last)
        # Won first, played on after "one more turn", and then eliminated: still won.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "events.jsonl", **self.TABLE_VICTORY)
            self.event(run_dir, "events.jsonl", **{**self.TABLE_DEFEAT, "turn": 230})
            row, _ = self.recorded(run_dir, monitor, args)
            self.assertEqual((row["winner"], row["victory"]), ("person", "VICTORY_CULTURE"))
        # Where the game did not say who (no city event, or gone with no
        # PlayerDefeat), the loss is to the table; at a duel, to its one agent.
        for by, how in ((None, "event"), (None, "not_alive"), (9, "event")):
            with tempfile.TemporaryDirectory() as tmp, self.subTest(by=by, how=how):
                run_dir = Path(tmp)
                monitor, args = self.table(run_dir)
                self.event(run_dir, "events.jsonl", **{**self.TABLE_DEFEAT, "by": by, "how": how})
                row, _ = self.recorded(run_dir, monitor, args)
                self.assertEqual((row["winner"], row["victory"]), ("civvis", "elimination"))
                self.assertIn("dev lost to holy, tourist, moonshot, siege, jack  (elimination, turn 88",
                              people_elo_said(row))

    def test_a_seats_record_of_another_players_defeat_is_left_to_the_table(self) -> None:
        # The context local at the time writes `defeat` for whoever fell, with
        # `ours` false; only its own (`ours`) is its word.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "hs-p3/events.jsonl", kind="defeat", player=0, defeat=0, local_player=3,
                       ours=False, turn=88, t=1795850000)
            self.event(run_dir, "hs-p3/events.jsonl", kind="defeat", player=2, defeat=0, local_player=3,
                       ours=False, turn=88, t=1795850000)
            with contextlib.redirect_stdout(io.StringIO()):
                monitor.poll()
            self.assertEqual((monitor.result, monitor.defeated), (None, set()))

    def test_every_civvis_seat_eliminated_from_the_tables_record_or_their_own(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            for seat in (1, 2, 3, 4):
                self.event(run_dir, "events.jsonl", **{**self.TABLE_DEFEAT, "player": seat, "by": 0,
                                                       "turn": 150 + seat, "local_player": 0})
            # The last one in its own context's words ("no cities remain").
            self.event(run_dir, "hs-p5/events.jsonl", kind="defeat", turn=160, ours=True,
                       reason="no cities remain", local_player=5, t=1795860000)
            row, _ = self.recorded(run_dir, monitor, args)
            self.assertEqual((row["winner"], row["victory"], row["turn"]), ("person", "VICTORY_CONQUEST", 160))
            self.assertEqual(monitor.defeated, {1, 2, 3, 4, 5})
            # Said twice (the table and the seat), counted once.
            self.event(run_dir, "events.jsonl", **{**self.TABLE_DEFEAT, "player": 5, "turn": 160})
            with contextlib.redirect_stdout(io.StringIO()):
                monitor.poll()
            self.assertEqual(monitor.defeated, {1, 2, 3, 4, 5})

    def test_the_turn_limit_with_the_score_victory_off_is_nobodys(self) -> None:
        # Victories.xml:31: DEFEAT_TIME is every player's at once (`Global`).
        for where in ("events.jsonl", "hs-p5/events.jsonl"):
            with tempfile.TemporaryDirectory() as tmp, self.subTest(where):
                run_dir = Path(tmp)
                monitor, args = self.table(run_dir)
                args.victories_off = ["VICTORY_SCORE"]
                monitor.victories_off = ["VICTORY_SCORE"]
                if where == "events.jsonl":
                    for seat in (0, 1, 2, 3, 4, 5):
                        self.event(run_dir, where, **{**self.TABLE_DEFEAT, "player": seat, "defeat": 1,
                                                      "defeat_type": "DEFEAT_TIME", "by": None, "turn": 250})
                else:
                    # A seat's own record names no type: on the turn limit,
                    # with the Score victory off, it is the time defeat.
                    self.event(run_dir, where, kind="defeat", player=5, defeat=1, ours=True, turn=250,
                               local_player=5, t=1795850000)
                row, lines = self.recorded_or_refused(run_dir, monitor, args)
                self.assertIsNone(row)
                self.assertEqual(monitor.result["kind"], "time")
                self.assertTrue(any("nobody won it" in line for line in lines), lines)
                self.assertTrue(any("NOT put on the people's record (exit 2)" in line for line in lines), lines)
        # With the Score victory on, a seat's elimination on the last turn is one.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "hs-p5/events.jsonl", kind="defeat", player=5, defeat=0, ours=True, turn=250,
                       local_player=5, t=1795850000)
            with contextlib.redirect_stdout(io.StringIO()):
                monitor.poll()
            self.assertEqual((monitor.result, monitor.defeated), (None, {5}))

    def recorded_or_refused(self, run_dir: Path, monitor, args) -> tuple[dict | None, list[str]]:
        try:
            return self.recorded(run_dir, monitor, args)
        except json.JSONDecodeError:
            pass
        lines: list[str] = []
        import people_elo

        def run(command, **_):
            out, err = io.StringIO(), io.StringIO()
            with contextlib.redirect_stdout(out), contextlib.redirect_stderr(err):
                code = people_elo.main([*command[2:], "--dry-run"])
            return argparse.Namespace(returncode=code, stdout=out.getvalue(), stderr=err.getvalue())

        with patch.object(hotseat.subprocess, "run", side_effect=run):
            hotseat.record_person_game(run_dir, lines.append)
        return None, lines

    def test_an_unattended_tables_victory_is_read_from_the_tables_record_too(self) -> None:
        # selfplay-duel-20261127T0808Z's ending, as the table would have said it.
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            args = game_args(players=2, civvis_seats=2, agents=["jack", "holy"], victories_off=[])
            monitor = hotseat.Monitor(run_dir, "sp", [0, 1], args, lambda m: None)
            self.addCleanup(monitor.close)
            self.event(run_dir, "events.jsonl", ctx="heartbeat", kind="victory", run="sp", t=1795767707,
                       turn=119, team=1, victory=4, victory_type="VICTORY_RELIGIOUS", members=[1],
                       source="table", local_player=0)
            monitor.poll()
            self.assertEqual({k: monitor.result[k] for k in ("ours", "winner_seat", "members", "at")},
                             {"ours": True, "winner_seat": 1, "members": [1], "at": "2026-11-27T08:21:47Z"})
            self.assertNotIn("person", monitor.result, "nobody's seat is a person's at an unattended table")

    def test_the_person_resigns(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "events.jsonl", kind="hotseat_turn", phase="begin", player=0, turn=57,
                       human=True)
            row, lines = self.recorded(run_dir, monitor, args, resigned=True, reason="stopped (signal 15)")
            # A table of five agents: lost to no one agent in particular.
            self.assertEqual((row["winner"], row["victory"], row["turn"]), ("civvis", "resignation", 57))
            self.assertEqual(row["agents"], self.AGENTS)
            self.assertFalse([line for line in lines if "NOT put" in line], lines)

    def test_the_line_posted_at_the_decision_is_the_line_posted_at_the_end(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor, args = self.table(run_dir)
            self.event(run_dir, "hs-p1/events.jsonl", kind="victory", team=1, victory=4,
                       victory_type="VICTORY_RELIGIOUS", turn=143, t=1795800000)
            first, _ = self.recorded(run_dir, monitor, args)
            last, _ = self.recorded(run_dir, monitor, args, reason="Civ VI closed")
            self.assertEqual(first, last, "the second post finds the line already there")

    def drive(self, run_dir: Path, *, name: str | None, resign: bool) -> tuple[list, str]:
        """`run` attached to a person's six-player game, stopped by `--stop`
        (`--resign` or not) two passes in: what it asked to record."""
        config = hotseat.hotseat_config(game_args(players=6, agents=list(self.AGENTS), name=name),
                                        run_dir, run_dir / "orders.sqlite")
        config["RunTag"] = run_dir.name
        clock, passes, recorded = [1000.0], [0], []

        def sleep(seconds: float) -> None:
            clock[0] += seconds
            if clock[0] >= 1001.0 and not (run_dir / "stop.json").exists():
                (run_dir / "stop.json").write_text(json.dumps({"quit_game": False, "resign": resign}))
                raise hotseat.Stop("signal 15")

        class Brains:
            def __init__(self, *a, **k): pass
            def start_all(self): pass
            def keep_alive(self): pass
            def stop(self): pass
            def retire(self, seat): pass

        class Bridge:
            def __init__(self, *a, **k): pass
            def pump(self): return 0

        class Liveness:
            def alive(self) -> bool:
                return True

        with contextlib.ExitStack() as stack:
            for target, attr, value in (
                    (hotseat.signal, "signal", None), (hotseat, "RUN_ROOT", run_dir.parent),
                    (hotseat, "CURRENT", run_dir.parent / "current.json"), (hotseat.gamelock, "release", None),
                    (hotseat.watch, "EventLogBridge", Bridge), (hotseat.watch, "GameLiveness", Liveness),
                    (hotseat, "Brains", Brains)):
                stack.enter_context(patch.object(target, attr) if value is None
                                    else patch.object(target, attr, value))
            for target, attr, returned in (
                    (hotseat.modinstall, "installed_config", config), (hotseat.env, "game_pids", [4242]),
                    (hotseat.gamelock, "acquire", True), (hotseat.gamelock, "operator_halt_description", None),
                    (hotseat, "resolve_orders_bin", Path("/bin/sh"))):
                stack.enter_context(patch.object(target, attr, return_value=returned))
            stack.enter_context(patch.object(hotseat, "record_person_game",
                                             side_effect=lambda d, log, resigned=False: recorded.append(resigned)))
            stack.enter_context(patch.object(hotseat.time, "monotonic", side_effect=lambda: clock[0]))
            stack.enter_context(patch.object(hotseat.time, "sleep", side_effect=sleep))
            stack.enter_context(contextlib.redirect_stdout(io.StringIO()))
            self.assertEqual(hotseat.run(game_args(attach=True, tag=None, orders_bin=None, stall_seconds=180.0,
                                                   turns=None, name=None)), 0)
        return recorded, (run_dir / "hotseat.log").read_text()

    def test_stop_resign_records_the_game_as_civvis_and_says_when_it_cannot(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            recorded, _ = self.drive(Path(tmp) / "hs", name="dev", resign=True)
            self.assertEqual(recorded, [True])
            summary = json.loads((Path(tmp) / "hs" / "summary.json").read_text())
            self.assertEqual((summary["person"], summary["seat_agents"]),
                             ("dev", {"1": "holy", "2": "tourist", "3": "moonshot", "4": "siege", "5": "jack"}))
        with tempfile.TemporaryDirectory() as tmp:
            recorded, _ = self.drive(Path(tmp) / "hs", name="dev", resign=False)
            self.assertEqual(recorded, [], "a plain --stop records nothing")
        with tempfile.TemporaryDirectory() as tmp:
            recorded, log = self.drive(Path(tmp) / "hs", name=None, resign=True)
            self.assertEqual(recorded, [])
            self.assertIn("played under no --name, so the resignation is not put on the people's record", log)


class OneShotCommandTest(unittest.TestCase):
    """`--status`, `--stop`, `--resign`: what they say and do for the table a
    person plays (six seats, five agents), a --manual-lobby run, and a
    harness that is gone."""

    def test_resign_or_quit_game_alone_start_nothing(self) -> None:
        # `civ6-hotseat.sh --resign` would have launched a new duel.
        for flags in (["--resign"], ["--quit-game"], ["--resign", "--quit-game"]):
            with patch.object(hotseat, "run") as run, patch.object(hotseat, "stop_command") as stop, \
                    contextlib.redirect_stderr(io.StringIO()) as err:
                self.assertEqual(hotseat.main(flags), 2, flags)
            run.assert_not_called()
            stop.assert_not_called()
            self.assertIn("with --stop", err.getvalue())

    def test_a_resignation_with_no_harness_running_is_still_recorded(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "hs"
            run_dir.mkdir()
            said: list[str] = []
            stale = {"pid": 4242, "tag": "hs", "run_dir": str(run_dir)}
            # The harness stopped earlier (`--stop`) and wrote its summary.
            (run_dir / "summary.json").write_text(json.dumps({"person": "dev", "result": None}))
            with patch.object(hotseat, "record_person_game") as record:
                self.assertEqual(hotseat.resign_unattended(stale, said.append), 0)
            record.assert_called_once()
            self.assertIs(record.call_args.kwargs["resigned"], True)
            # No summary (a harness that died): the command to type.
            (run_dir / "summary.json").unlink()
            with patch.object(hotseat, "record_person_game") as record:
                self.assertEqual(hotseat.resign_unattended(stale, said.append), 2)
            record.assert_not_called()
            self.assertIn(f"tools/people_elo.py record {run_dir} --winner civvis --victory resignation", said[-1])
            # Found through the installed game when no harness was ever on record.
            (run_dir / "summary.json").write_text(json.dumps({"person": None}))
            with patch.object(hotseat, "RUN_ROOT", Path(tmp)), \
                    patch.object(hotseat.modinstall, "installed_config",
                                 return_value={"Hotseat": True, "RunTag": "hs"}):
                self.assertEqual(hotseat.resign_unattended(None, said.append), 0)
            self.assertIn("played under no --name", said[-1])
            with patch.object(hotseat, "read_current", return_value=None), \
                    patch.object(hotseat, "resign_unattended", return_value=0) as resign, \
                    contextlib.redirect_stdout(io.StringIO()):
                hotseat.main(["--stop", "--resign"])
            resign.assert_called_once()

    def test_stop_waits_out_a_quit_and_says_what_became_of_the_record(self) -> None:
        self.assertGreaterEqual(hotseat.stop_wait(True), hotseat.QUIT_SECONDS + hotseat.QUIT_OVERTIME_SECONDS
                                + hotseat.QUIT_STOP_SECONDS)
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            (run_dir / "hotseat.log").write_text("[21:00:00] an old line about the people's record\n")
            current = {"pid": 4242, "tag": "hs", "run_dir": str(run_dir)}
            alive = iter([True, True, False])

            def finishing(pid):
                live = next(alive, False)
                if not live:
                    with (run_dir / "hotseat.log").open("a") as out:
                        out.write("[21:05:00] [people] people_elo: published: dev lost to civvis\n"
                                  "[21:05:01] closing Civ VI\n[21:05:02] turn 57: unrelated\n")
                return live

            with patch.object(hotseat, "read_current", return_value=current), \
                    patch.object(hotseat, "harness_alive", side_effect=finishing), \
                    patch.object(hotseat.os, "kill"), patch.object(hotseat.time, "sleep"), \
                    contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(hotseat.main(["--stop", "--quit-game", "--resign"]), 0)
            said = out.getvalue()
            self.assertIn("[people] people_elo: published: dev lost to civvis", said)
            self.assertIn("closing Civ VI", said)
            self.assertNotIn("an old line", said)
            self.assertNotIn("unrelated", said)

    def status(self, current, *, civ=True, alive=True, installed=None) -> str:
        with patch.object(hotseat, "read_current", return_value=current), \
                patch.object(hotseat.env, "game_pids", return_value=[4242] if civ else []), \
                patch.object(hotseat, "harness_alive", return_value=alive), \
                patch.object(hotseat.modinstall, "installed_config", return_value=installed), \
                contextlib.redirect_stdout(io.StringIO()) as out:
            self.assertEqual(hotseat.status_command(), 0)
        return out.getvalue()

    def test_status_says_the_game_and_what_to_do_when_the_harness_is_gone(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp) / "hotseat-20261128T031456Z"
            run_dir.mkdir()
            (run_dir / "config.json").write_text(json.dumps(LIVE_6P))
            current = {"pid": 80982, "tag": run_dir.name, "run_dir": str(run_dir), "players": 6}
            said = self.status(current)
            self.assertIn('"harness_running": true', said, "the JSON scripts read is kept")
            self.assertIn("the game: 6 players on Continents.lua MAPSIZE_SMALL: dev (seat 0, LEADER_GILGAMESH); "
                          "seat 1 holy, seat 2 tourist, seat 3 moonshot, seat 4 siege, seat 5 jack", said)
            self.assertIn("`civ6-hotseat.sh --attach` picks the game up", self.status(current, alive=False))
            # A --manual-lobby run says the game the person set up.
            manual = {"pid": 1, "tag": "manual", "run_dir": str(run_dir), "manual_lobby": True}
            self.assertIn("waiting for the Hot Seat game you set up", self.status(manual))
            (run_dir / "events.jsonl").write_text(json.dumps(
                {"kind": "hotseat_lobby", "hotseat": True, "map": "Pangaea.lua", "size": "MAPSIZE_TINY",
                 "speed": "GAMESPEED_ONLINE", "max_turns": 250,
                 "players": [{"id": 0, "slot": "human"}, {"id": 1, "slot": "human"},
                             {"id": 2, "slot": "computer"}]}) + "\n")
            said = self.status(manual)
            self.assertIn("a --manual-lobby run: the game: Hot Seat, 3 players on Pangaea.lua", said)
            self.assertIn("row 2 CIVVIS jack 1", said)
            # The person and the agents, as the run's own record names them.
            said = self.status(dict(manual, name="dev", agents={"1": "holy"}))
            self.assertIn("row 1 dev (you) (human)", said)
            self.assertIn("row 2 CIVVIS LeapOfFaith (human)", said)
        # No harness on record, but Civ VI up with a hotseat game installed.
        said = self.status(None, installed={"Hotseat": True, "RunTag": "hotseat-x"})
        self.assertIn("Civ VI is up with the hotseat game hotseat-x installed", said)
        self.assertIn("`civ6-hotseat.sh --attach` picks it up", said)
        self.assertIn("Run the same `--manual-lobby` command again",
                      self.status(None, installed={"Hotseat": True, "RunTag": "m", "RequireHarness": True}))
        self.assertEqual(self.status(None, civ=False, installed=None).strip(), "no hotseat game on record")

    def test_status_stop_and_resign_answer_where_civ_vi_is_not_installed(self) -> None:
        # The bundle check's step "--status and --stop with nothing running" on a
        # runner with no Civ VI: `installed_config` exits as `civ6_env.install_dir`
        # does there. Red from #6015 (runs 46110252483, 46111136386).
        missing = SystemExit("Civilization VI install not found; set $CIV6_INSTALL or $CIV6_DIR")
        for civ in (False, True):  # True: a game up in a place no search looks
            with patch.object(hotseat, "read_current", return_value=None), \
                    patch.object(hotseat.env, "game_pids", return_value=[4242] if civ else []), \
                    patch.object(hotseat.modinstall, "installed_config", side_effect=missing), \
                    contextlib.redirect_stdout(io.StringIO()) as out:
                self.assertEqual(hotseat.main(["--status"]), 0, civ)
                self.assertEqual(hotseat.main(["--stop"]), 0, civ)
                self.assertEqual(hotseat.main(["--stop", "--resign"]), 2, civ)
            said = out.getvalue()
            self.assertIn("no hotseat game on record", said)
            self.assertIn("no hotseat harness is running", said)
            self.assertIn("no hotseat game to resign: no harness is running", said)


def text(*labels: str) -> list[dict]:
    """A read screen: one row per label."""
    return [{"text": label, "x": 855, "y": 1040, "norm": hotseat._norm(label)} for label in labels]


class StartGameTest(unittest.TestCase):
    """Live 2026-11-27 (duel-dev-20261127T0643Z): the window query went
    unanswered, the screen read came back empty, and the empty read was taken
    for a staging room that had gone. START GAME was never pressed."""

    BOUNDS = (0, 33, 1710, 1074)

    def start(self, screens: list, **more) -> tuple[bool, list, list]:
        """`start_game` over these screen reads in turn: its answer, its
        clicks, and what it logged."""
        reads = iter(screens)
        clicks, lines, asked = [], [], []

        def read(run_dir, name, fallback=None):
            asked.append(fallback)
            return self.BOUNDS, next(reads, [])

        with patch.object(hotseat, "read_screen", side_effect=read), \
                patch.object(hotseat, "click", side_effect=lambda log, point: clicks.append(point)), \
                patch.object(hotseat, "wait_for_hands_off"), \
                patch.object(hotseat.play, "ensure_game_frontmost") as front, \
                patch.object(hotseat.time, "sleep"):
            answer = hotseat.start_game(Path("/tmp/r"), self.BOUNDS, lines.append, **more)
        self.assertTrue(front.called, "the game is brought forward before it is read")
        self.assertEqual(set(asked), {self.BOUNDS}, "a read falls back on the window it was given")
        return answer, clicks, lines

    def test_a_screen_that_cannot_be_read_is_not_a_staging_room_that_has_gone(self) -> None:
        answer, clicks, lines = self.start([[], [], []], attempts=3)
        self.assertFalse(answer)
        self.assertEqual(clicks, [])
        self.assertEqual(len([line for line in lines if "could not be read" in line]), 3)

    def test_it_presses_then_sees_the_room_go(self) -> None:
        staging, loading = text("STAGING ROOM", "START GAME"), text("Loading, Please Wait...")
        answer, clicks, _ = self.start([[], staging, loading])
        self.assertTrue(answer)
        # The orb above the label, once; the unreadable first frame pressed nothing.
        self.assertEqual(clicks, [(855, 1040 - int(0.02 * 1074))])

    def test_a_loaded_save_is_given_time_before_the_room_is_read_again(self) -> None:
        staging, loading = text("STAGING ROOM", "START GAME"), text("Loading, Please Wait...")
        slept = []
        reads = iter([staging, loading])
        with patch.object(hotseat, "read_screen", side_effect=lambda *a, **k: (self.BOUNDS, next(reads))), \
                patch.object(hotseat, "click") as click, patch.object(hotseat, "wait_for_hands_off"), \
                patch.object(hotseat.play, "ensure_game_frontmost"), \
                patch.object(hotseat.time, "sleep", side_effect=slept.append):
            self.assertTrue(hotseat.start_game(Path("/tmp/r"), self.BOUNDS, lambda line: None,
                                               wait=hotseat.SAVE_START_WAIT))
        self.assertEqual(click.call_count, 1)
        self.assertIn(hotseat.SAVE_START_WAIT, slept)

    def test_a_press_that_did_not_take_is_made_again_on_the_label_itself(self) -> None:
        staging = text("STAGING ROOM", "START GAME")
        answer, clicks, _ = self.start([staging, staging, [], text("Gilgamesh")])
        self.assertTrue(answer)
        self.assertEqual(clicks, [(855, 1019), (855, 1040)])

    def test_another_page_is_not_a_started_game_until_start_game_was_pressed(self) -> None:
        # A Terminal in front of the staging room reads as that Terminal.
        answer, clicks, _ = self.start([text("ada@air ~ %")] * 4, attempts=3)
        self.assertFalse(answer)
        self.assertEqual(clicks, [])
        # ...and a room still up after every press is not started either.
        answer, clicks, _ = self.start([text("STAGING ROOM", "START GAME")] * 4, attempts=3)
        self.assertFalse(answer)
        self.assertEqual(len(clicks), 3)

    def again(self, rows: list, *, active: bool = False, bounds=BOUNDS) -> tuple[bool, list, list]:
        clicks, lines = [], []
        with patch.object(hotseat, "read_screen", return_value=(bounds, rows)), \
                patch.object(hotseat, "click", side_effect=lambda log, point: clicks.append(point)), \
                patch.object(hotseat.play, "ensure_game_frontmost"), \
                patch.object(hotseat.operator_presence, "operator_active", return_value=active):
            pressed = hotseat.press_start_again(Path("/tmp/r"), lines.append, 61.0)
        return pressed, clicks, lines

    def test_a_staging_room_still_up_a_minute_on_is_pressed_again(self) -> None:
        pressed, clicks, lines = self.again(text("STAGING ROOM", "START GAME"))
        self.assertTrue(pressed)
        self.assertEqual(clicks, [(855, 1019)])
        self.assertIn("still up 61s after START GAME", lines[0])
        # A game that is loading, an unreadable screen, and a person at the
        # keyboard are all left alone.
        for rows, more in ((text("Loading, Please Wait..."), {}), ([], {"bounds": None}),
                           (text("START GAME"), {"active": True})):
            pressed, clicks, _ = self.again(rows, **more)
            self.assertEqual((pressed, clicks), (False, []))

    def test_the_game_has_started_once_the_mod_says_it_is_armed(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            monitor = hotseat.Monitor(run_dir, "hs", [1], game_args(players=2), lambda m: None)
            self.addCleanup(monitor.close)
            self.assertFalse(monitor.started)
            with (run_dir / "events.jsonl").open("a") as out:
                out.write(json.dumps({"kind": "hotseat_armed"}) + "\n")
            monitor.poll()
            self.assertTrue(monitor.started, "an armed hand-over screen is a game that is up")


class SelfPlayTableTest(unittest.TestCase):
    """Operator 2026-11-27: "practice self playing both side this time
    (normally you will just play 1 side)"."""

    def started_with(self, *flags: str) -> argparse.Namespace:
        with patch.object(hotseat, "run", return_value=0) as run, \
                patch.object(hotseat, "read_current", return_value=None), \
                patch.object(hotseat, "strongest_agent", return_value="holy"):
            self.assertEqual(hotseat.main(list(flags)), 0)
        return run.call_args.args[0]

    # Not the agent the published fit of this setup happens to rate highest.
    @patch.object(hotseat, "PUBLISHED_ELO", Path("/no-published-fit/strategy_elo.json"))
    def test_self_play_seats_civvis_on_every_seat(self) -> None:
        args = self.started_with("--duel", "--self-play", "--leader", "LEADER_GILGAMESH")
        self.assertEqual((args.players, args.civvis_seats, args.map_size), (2, 2, "MAPSIZE_DUEL"))
        # The strongest agent across the table, the flagship in the person's seat.
        self.assertEqual(args.agents, ["jack", "holy"])
        self.assertEqual(hotseat.jack_seats(args.players, args.civvis_seats), [0, 1])
        config = hotseat.hotseat_config(game_args(players=2, civvis_seats=2, agents=["jack", "holy"],
                                                  leader="LEADER_GILGAMESH"),
                                        Path("/tmp/r"), Path("/tmp/r/o.sqlite"))
        self.assertEqual((config["HotseatSeats"], config["HotseatHumanSeats"], config["HumanPlayers"]),
                         ([0, 1], [], 2))
        self.assertEqual(config["HotseatNames"], {"0": "CIVVIS JackOfAllTrades", "1": "CIVVIS LeapOfFaith"})
        self.assertEqual([install.hotseat_seat_config(config, seat)["VictoryLane"] for seat in (0, 1)],
                         ["civvis", "religious"])
        # Every seat a hotseat human's row in the staging room, no Firaxis AI.
        self.assertEqual(hotseat.wanted_slots(2, 2), ["host", "player"])
        self.assertEqual(self.started_with("--players", "4", "--self-play").civvis_seats, 4)
        self.assertEqual(self.started_with("--duel", "--self-play", "--agents", "holy,holy").agents,
                         ["holy", "holy"])

    def test_a_table_nobody_is_at_takes_no_persons_name(self) -> None:
        for flags in (["--duel", "--self-play", "--name", "dev"],
                      ["--players", "6", "--civvis-seats", "2", "--name", "dev"],
                      ["--players", "4", "--self-play", "--civvis-seats", "2"],
                      ["--players", "4", "--civvis-seats", "5"]):
            with patch.object(hotseat, "run") as run, patch.object(hotseat, "read_current", return_value=None), \
                    contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(hotseat.main(flags), 2, flags)
                run.assert_not_called()

    def test_attach_picks_a_table_back_up_as_the_table_it_is(self) -> None:
        def installed(**flags) -> dict:
            return hotseat.hotseat_config(game_args(**flags), Path("/tmp/r"), Path("/tmp/r/o.sqlite"))

        self.assertEqual(hotseat.attached_table(installed(players=2, agents=["holy"])), (2, None))
        self.assertEqual(hotseat.attached_table(installed(players=4, auto_human="stub")), (4, None))
        self.assertEqual(hotseat.attached_table(installed(players=2, civvis_seats=2, leader=None)), (2, 2))
        self.assertEqual(hotseat.attached_table(installed(players=6, civvis_seats=2, leader=None)), (6, 2))
        # An install from before the table's size was written down.
        old = installed(players=4)
        del old["HotseatPlayers"]
        self.assertEqual(hotseat.attached_table(old), (4, None))


class HostStrainTest(unittest.TestCase):
    """Live 2026-11-27: macOS ran out of application memory with Civ VI at
    6.87 GB, and at a load average of 40 System Events stopped answering.
    Neither failure looked like what it was, so the harness says what the Mac
    has to spare before it starts a game on it."""

    @staticmethod
    def host(free: str, swap: str = "total = 4096.00M  used = 3178.94M  free = 917.06M  (encrypted)"):
        answers = {"memory_pressure": f"...\nSystem-wide memory free percentage: {free}\n",
                   "hw.memsize": "17179869184\n", "vm.swapusage": swap}

        def run(command, **_):
            return argparse.Namespace(stdout=answers[command[-1]])
        return run

    def test_the_reading_is_macos_own(self) -> None:
        with patch.object(hotseat.play, "host_load", return_value=[8.2, 18.9, 23.7]), \
                patch.object(hotseat.os, "cpu_count", return_value=10):
            strain = hotseat.host_strain(self.host("62%"))
        self.assertEqual(strain, {"memory_free": 0.62, "memory_free_gb": 9.9, "swap_used_mb": 3179,
                                  "swap_total_mb": 4096, "load": [8.2, 18.9, 23.7], "cores": 10})
        self.assertEqual(hotseat.strain_warnings(strain), [])
        self.assertEqual(hotseat.strain_line(strain),
                         "host: 9.9 GB memory free (62%), swap 3179 of 4096 MB, load 8 on 10 cores")

    def test_too_little_memory_or_too_much_load_is_said_before_the_game_starts(self) -> None:
        with patch.object(hotseat.play, "host_load", return_value=[41.0, 60.0, 66.0]), \
                patch.object(hotseat.os, "cpu_count", return_value=10):
            strain = hotseat.host_strain(self.host("30%"))
        memory, load = hotseat.strain_warnings(strain)
        self.assertIn("only 4.8 GB of memory is free (30%)", memory)
        self.assertIn("load average is 41 on 10 cores", load)

    def test_a_host_that_does_not_say_is_not_a_host_under_strain(self) -> None:
        def nothing(command, **_):
            raise OSError("no such tool")
        with patch.object(hotseat.play, "host_load", return_value=None):
            strain = hotseat.host_strain(nothing)
        self.assertIsNone(strain["memory_free"])
        self.assertEqual(hotseat.strain_warnings(strain), [])
        self.assertEqual(hotseat.strain_line(strain), "host: memory unread")


class ClosingCivTest(unittest.TestCase):
    """Live 2026-11-27 (selfplay-duel-20261127T0654Z): a re-attached harness
    left Civ VI on the Victory screen, the supervisor re-attached to the
    finished game every 25 s, and the quit's sixty seconds ran out on a
    loaded host as ARE YOU SURE? came up."""

    def test_a_reattached_harness_owns_the_civ_its_run_launched(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            self.assertFalse(hotseat.launched_here(run_dir, [27184]), "no launch on record")
            hotseat.note_launched(run_dir, 27184)
            self.assertTrue(hotseat.launched_here(run_dir, [27184]))
            # A Civ VI the person opened since is not this run's to close.
            self.assertFalse(hotseat.launched_here(run_dir, [31337]))
            self.assertFalse(hotseat.launched_here(run_dir, []))
            (run_dir / hotseat.LAUNCHED).write_text("not json")
            self.assertFalse(hotseat.launched_here(run_dir, [27184]))

    def quit(self, screens: list, *, pids_after: int, seconds_a_look: float = 10.0,
             stop_closes: bool = False) -> tuple[bool, list, int, list]:
        """`quit_civ` against these screens in turn, a look taking
        `seconds_a_look`; Civ VI exits once `pids_after` clicks have landed."""
        clock = [0.0]
        clicks, lines = [], []
        reads = iter(screens)
        asked = []

        def read(run_dir, name, fallback=None):
            clock[0] += seconds_a_look
            return (0, 0, 1710, 1107), next(reads, [])

        def running():
            return [] if len(clicks) >= pids_after else [27184]

        def stop(timeout_s):
            asked.append(timeout_s)
            if stop_closes:
                clicks.extend([None] * pids_after)

        with patch.object(hotseat, "read_screen", side_effect=read), \
                patch.object(hotseat.play, "click_at", side_effect=lambda x, y: clicks.append((x, y))), \
                patch.object(hotseat.env, "game_pids", side_effect=running), \
                patch.object(hotseat.env, "request_macos_quit") as menu_quit, \
                patch.object(hotseat.launcher, "stop", side_effect=stop), \
                patch.object(hotseat.time, "monotonic", side_effect=lambda: clock[0]), \
                patch.object(hotseat.time, "sleep", side_effect=lambda s: clock.__setitem__(0, clock[0] + s)):
            closed = hotseat.quit_civ(Path("/tmp/r"), lines.append)
        return closed, [c for c in clicks if c], menu_quit.call_count, asked

    def test_the_question_that_comes_up_late_is_still_answered(self) -> None:
        victory = text("VICTORY", "Just One More Turn...")
        question = text("ARE YOU SURE?", "YES", "NO")
        # As measured: five looks at the Victory screen, then the question.
        closed, clicks, asked_menu, stops = self.quit([victory] * 5 + [question], pids_after=1)
        self.assertTrue(closed)
        self.assertEqual(clicks, [(855, 1040)])
        self.assertEqual(asked_menu, 2, "asked again after three looks with no menu")
        self.assertEqual(stops, [], "the launcher's stop is not needed")

    def test_a_question_up_at_the_deadline_is_given_its_time(self) -> None:
        victory, question = text("VICTORY"), text("ARE YOU SURE?", "YES", "NO")
        looks = int(hotseat.QUIT_SECONDS // 12)
        # The question is read as the clock runs out (a look is twelve seconds
        # here), and its first press does not take: the clock gives a question
        # that is up its time, so it is pressed again rather than given up on.
        closed, clicks, _, stops = self.quit([victory] * looks + [question, question],
                                             pids_after=2)
        self.assertTrue(closed)
        self.assertEqual(len(clicks), 2)
        self.assertEqual(stops, [])

    @staticmethod
    def question(*, yes: bool) -> list[dict]:
        """The pause menu with its inline question, as read on 2026-11-27."""
        rows = [("MENU", 855, 333), ("RETURN TO GAME", 855, 397), ("ARE YOU SURE?", 856, 502),
                ("Are you sure you wish to quit your game?", 856, 536), ("No", 953, 588),
                ("EXIT TO DESKTOP", 853, 641)]
        if yes:
            rows.append(("YES", 759, 588))
        return [{"text": label, "x": x, "y": y, "norm": hotseat._norm(label)} for label, x, y in rows]

    def test_a_yes_the_screen_reader_misses_is_pressed_where_it_stands(self) -> None:
        # duel-dev-smoke-20261127T0845Z: nine looks, never the white-on-red YES.
        unread = self.question(yes=False)
        self.assertEqual([(row["x"], row["y"]) for row in
                          hotseat.mirrored_yes(unread, hotseat.find(unread, "ARE YOU SURE", exact=False))],
                         [(759, 588)], "NO mirrored about the heading")
        closed, clicks, _, stops = self.quit([unread], pids_after=1)
        self.assertTrue(closed)
        self.assertEqual((clicks, stops), ([(759, 588)], []))
        # A YES that is read is pressed where it was read.
        closed, clicks, _, _ = self.quit([self.question(yes=True)], pids_after=1)
        self.assertEqual(clicks, [(759, 588)])
        # No question, or no NO under it: nothing is made up.
        self.assertEqual(hotseat.mirrored_yes(unread, []), [])
        above = [row for row in unread if row["text"] != "No"] + text("NO")[:0]
        self.assertEqual(hotseat.mirrored_yes(above, hotseat.find(above, "ARE YOU SURE", exact=False)), [])

    def test_the_quits_clock_has_an_end_whatever_is_read(self) -> None:
        # A menu that never goes away renews the answer window every look; the
        # clock still runs out, and the launcher's stop gets its turn.
        menu = [row for row in self.question(yes=False) if row["text"] not in
                ("ARE YOU SURE?", "Are you sure you wish to quit your game?", "No")]
        closed, clicks, _, stops = self.quit([menu] * 500, pids_after=10 ** 6, stop_closes=False)
        self.assertFalse(closed)
        self.assertEqual(stops, [hotseat.QUIT_STOP_SECONDS])
        looks = len(clicks)
        self.assertLessEqual(looks * 12, hotseat.QUIT_SECONDS + hotseat.QUIT_OVERTIME_SECONDS + 12)
        self.assertGreater(looks * 12, hotseat.QUIT_SECONDS, "past the clock, as far as it may go")

    def test_a_civ_that_shows_no_menu_gets_the_launchers_stop_and_a_longer_one(self) -> None:
        closed, clicks, asked_menu, stops = self.quit([], pids_after=1, stop_closes=True)
        self.assertTrue(closed)
        self.assertEqual((clicks, stops), ([], [hotseat.QUIT_STOP_SECONDS]))
        self.assertGreaterEqual(asked_menu, 3)
        self.assertGreaterEqual(hotseat.QUIT_SECONDS, 120)
        closed, _, _, _ = self.quit([], pids_after=1, stop_closes=False)
        self.assertFalse(closed, "a Civ VI that will not go is reported, not assumed gone")

    def test_a_read_the_host_does_not_answer_uses_the_window_last_read(self) -> None:
        window = (0, 0, 1710, 1107)
        observation = {"text": "START GAME"}
        asked = []

        def recognize(shot, bounds):
            asked.append(bounds)
            return [observation]

        answers = iter([window, None, None])
        with tempfile.TemporaryDirectory() as tmp, \
                patch.dict(hotseat.LAST_WINDOW, {"bounds": None}), \
                patch.object(hotseat.play, "game_window", side_effect=lambda: next(answers)), \
                patch.object(hotseat.play, "screenshot", return_value=True), \
                patch.object(hotseat.play, "desktop_size", return_value=(1710, 1107)), \
                patch.object(hotseat.play, "recognize_once", side_effect=recognize), \
                patch.object(hotseat.play, "_observation_point", return_value=(0.5, 0.94)):
            run_dir = Path(tmp)
            first = hotseat.read_screen(run_dir, "a")
            again = hotseat.read_screen(run_dir, "b")
            given = hotseat.read_screen(run_dir, "c", (10, 10, 800, 600))
        self.assertEqual(first[0], window)
        self.assertEqual(again[0], window, "System Events did not answer: the window as last read")
        self.assertEqual([row["text"] for row in again[1]], ["START GAME"])
        self.assertEqual(given[0], (10, 10, 800, 600), "a step's own window comes first")
        with patch.dict(hotseat.LAST_WINDOW, {"bounds": None}), \
                patch.object(hotseat.play, "game_window", return_value=None):
            self.assertEqual(hotseat.read_screen(Path("/tmp/r"), "never"), (None, []))


class HarnessAliveTest(unittest.TestCase):
    """Whether current.json's harness runs: by its command line, which on
    Windows starts PowerShell, so only for a pid that still exists."""

    def test_a_gone_pid_is_not_a_harness_and_its_command_line_is_not_read(self) -> None:
        with patch.object(hotseat.env, "pid_alive", return_value=False), \
                patch.object(hotseat.env, "process_command",
                             side_effect=AssertionError("read a gone pid's command line")):
            self.assertFalse(hotseat.harness_alive(4242))
            self.assertFalse(hotseat.harness_alive(-1), "current.json without a pid")

    def test_a_live_pid_is_still_told_from_a_reused_one_by_its_command_line(self) -> None:
        for command, expected in ((r'"C:\b\civvis-hotseat.exe" --manual-lobby --tag t', True),
                                  ("python3 tools/civ6_hotseat.py --manual-lobby", True),
                                  (r"C:\Windows\notepad.exe", False)):
            with self.subTest(command=command), \
                    patch.object(hotseat.env, "pid_alive", return_value=True), \
                    patch.object(hotseat.env, "process_command", return_value=command):
                self.assertIs(hotseat.harness_alive(4242), expected)


class FreezeBinaryTest(unittest.TestCase):
    """Each run decides with its own copy of the decider, and on Windows that
    copy is started once, off the harness's thread, while the game loads."""

    def _freeze(self, *, same: bool = False):
        tmp = tempfile.TemporaryDirectory()
        self.addCleanup(tmp.cleanup)
        root = Path(tmp.name)
        run_dir = root / "run"
        run_dir.mkdir()
        source = (run_dir if same else root) / hotseat.ORDERS_NAME
        source.write_bytes(b"decider")
        with patch.object(hotseat, "warm_binary") as warm:
            frozen = hotseat.freeze_binary(source, run_dir)
        return frozen, run_dir, warm

    def test_a_new_copy_is_warmed(self) -> None:
        frozen, run_dir, warm = self._freeze()
        self.assertEqual(frozen, run_dir / hotseat.ORDERS_NAME)
        self.assertEqual(frozen.read_bytes(), b"decider")
        warm.assert_called_once_with(frozen)

    def test_the_run_folders_own_binary_is_neither_copied_nor_warmed(self) -> None:
        frozen, run_dir, warm = self._freeze(same=True)
        self.assertEqual(frozen, run_dir / hotseat.ORDERS_NAME)
        warm.assert_not_called()

    def test_frozen_bundled_binary_is_hard_linked_and_falls_back_across_devices(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            bundled = root / hotseat.ORDERS_NAME
            bundled.write_bytes(b"bundled-decider")
            run1 = root / "run1"
            run1.mkdir()
            with patch.object(hotseat, "FROZEN", True), \
                    patch.object(hotseat, "BUNDLED_BIN", bundled), \
                    patch.object(hotseat, "warm_binary") as warm:
                linked = hotseat.freeze_binary(bundled, run1)
            self.assertEqual(linked, run1 / hotseat.ORDERS_NAME)
            self.assertEqual(linked.stat().st_ino, bundled.stat().st_ino)
            warm.assert_not_called()
            prov = json.loads((run1 / f"{hotseat.ORDERS_NAME}.provenance.json").read_text())
            self.assertTrue(prov["linked"])

            run2 = root / "run2"
            run2.mkdir()
            with patch.object(hotseat, "FROZEN", True), \
                    patch.object(hotseat, "BUNDLED_BIN", bundled), \
                    patch.object(hotseat.os, "link", side_effect=OSError("EXDEV")), \
                    patch.object(hotseat, "warm_binary") as warm2:
                copied = hotseat.freeze_binary(bundled, run2)
            self.assertEqual(copied.read_bytes(), b"bundled-decider")
            warm2.assert_called_once_with(copied)
            prov2 = json.loads((run2 / f"{hotseat.ORDERS_NAME}.provenance.json").read_text())
            self.assertFalse(prov2["linked"])

    def test_live_genome_caches_verified_probes_and_invalidates_when_binary_changes(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            binary = root / hotseat.ORDERS_NAME
            binary.write_bytes(b"decider-v1")
            lanes_dir = root / "lanes"
            lanes_dir.mkdir()
            (lanes_dir / "science.txt").write_text("research-tier-premium\n")
            run1, run2, run3 = root / "run1", root / "run2", root / "run3"
            for d in (run1, run2, run3):
                d.mkdir()
            frozen1 = hotseat.freeze_binary(binary, run1)
            frozen2 = hotseat.freeze_binary(binary, run2)
            calls: list[list[str]] = []

            def fake_run(command, **_kw):
                calls.append(list(command))
                return argparse.Namespace(returncode=0, stderr="", stdout="")

            args1, args2, args3 = game_args(genome="live"), game_args(genome="live"), game_args(genome="live")
            logs1, logs2 = [], []
            with patch.object(hotseat, "LANE_FORCE_DIR", lanes_dir), \
                    patch.object(hotseat, "live_treatments",
                                 return_value=(["recon-replacement"], "deploy/live-force-on.txt")), \
                    patch.object(hotseat, "hotseat_treatments", return_value=[]), \
                    patch.object(hotseat.subprocess, "run", side_effect=fake_run):
                rec1 = hotseat.live_genome(args1, frozen1, run1, logs1.append)
                first_calls = len(calls)
                self.assertGreaterEqual(first_calls, 2, "initial run probes main + lane")
                rec2 = hotseat.live_genome(args2, frozen2, run2, logs2.append)
                self.assertEqual(len(calls), first_calls, "repeat run hits verified probe cache")
                self.assertEqual(rec2["with"], rec1["with"])
                self.assertEqual(rec2["lane_forced"], rec1["lane_forced"])
                self.assertTrue(any("(cached)" in line for line in logs2))
                # Updating the binary invalidates the cache.
                binary.write_bytes(b"decider-v2-updated")
                frozen3 = hotseat.freeze_binary(binary, run3)
                hotseat.live_genome(args3, frozen3, run3, lambda _m: None)
                self.assertGreater(len(calls), first_calls, "updated binary re-probes")

    def test_the_warm_up_is_one_bare_start_on_windows_only(self) -> None:
        ran = []
        binary = Path("C:/runs/t/civvis_orders.exe")
        with patch.object(hotseat.subprocess, "run",
                          side_effect=lambda command, **options: ran.append((command, options))):
            thread = hotseat.warm_binary(binary)
            if thread is not None:
                thread.join(5)
        if os.name != "nt":
            self.assertIsNone(thread)
            self.assertEqual(ran, [], "macOS and Linux run as before")
            return
        self.assertEqual(thread.name, "decider-warm-up")
        self.assertTrue(thread.daemon, "never holds the harness open")
        self.assertEqual(len(ran), 1)
        command, options = ran[0]
        self.assertEqual(command, [str(binary)], "no arguments: it prints its usage and exits")
        self.assertEqual(options.get("creationflags"), hotseat.subprocess.CREATE_NO_WINDOW)
        self.assertEqual(options.get("stdin"), hotseat.subprocess.DEVNULL)
        self.assertEqual(options.get("timeout"), hotseat.WARM_TIMEOUT_S)

    def test_a_copy_that_cannot_start_is_not_an_error(self) -> None:
        def refused(*_a, **_k):
            raise OSError("not a program")

        with patch.object(hotseat.subprocess, "run", side_effect=refused):
            thread = hotseat.warm_binary(Path("C:/runs/t/civvis_orders.exe"))
            if thread is not None:
                thread.join(5)
                self.assertFalse(thread.is_alive())


class HotseatTestingLedgerWiringTest(unittest.TestCase):
    """Finished unattended hotseat tables record themselves on the automated
    hotseat testing ledger without blocking cleanup on push failure."""

    def test_record_hotseat_testing_game_invokes_tool_and_logs_errors(self) -> None:
        lines: list[str] = []
        done = argparse.Namespace(returncode=0, stdout="hotseat_testing_ledger: published\n", stderr="")
        with patch.object(hotseat.subprocess, "run", return_value=done) as ran:
            hotseat.record_hotseat_testing_game(Path("/tmp/hotseat-run"), lines.append)
        command = ran.call_args.args[0]
        self.assertEqual(command[1:], [str(hotseat.HERE / "hotseat_testing_ledger.py"),
                                       "record", "/tmp/hotseat-run"])
        self.assertIn("[hotseat-testing] hotseat_testing_ledger: published", lines)

        failed_lines: list[str] = []
        failed = argparse.Namespace(returncode=2, stdout="", stderr="network error\n")
        with patch.object(hotseat.subprocess, "run", return_value=failed):
            hotseat.record_hotseat_testing_game(Path("/tmp/hotseat-run"), failed_lines.append)
        self.assertTrue(any("NOT put on the hotseat testing record" in line for line in failed_lines))


class HarnessSpeedAndReloadHardeningTest(unittest.TestCase):
    """PR 2: HarnessBeat persistence, Monitor progress clock, and in-place reload storage reset."""

    def test_harness_beat_retries_immediately_after_transient_sqlite_error(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = Path(tmp) / "orders.sqlite"
            now = [100.0]
            beat = hotseat.HarnessBeat(db, "run1", every_s=5.0, clock=lambda: now[0])
            try:
                with patch.object(beat, "_connect", side_effect=hotseat.sqlite3.OperationalError("locked")):
                    self.assertFalse(beat.beat())
                self.assertIsNone(beat.last, "failed beat must not silence the next retry")
                self.assertTrue(beat.beat())
                self.assertEqual(beat.last, 100.0)
                first_conn = beat._conn
                now[0] = 106.0
                self.assertTrue(beat.beat())
                self.assertIs(beat._conn, first_conn, "reuses the persistent connection")
            finally:
                beat.close()

    def test_monitor_stalled_ignores_diagnostic_events_and_handles_sparse_seats(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            args = argparse.Namespace(auto_human=False, no_notify=True, victory="domination",
                                      agents=None, civvis_seats=None, name=None)
            log = hotseat.Log(run_dir / "hotseat.log")
            monitor = hotseat.Monitor(run_dir, "hs", [2, 5], args, log)
            try:
                self.assertIn(2, monitor.names)
                self.assertIn(5, monitor.names)
                monitor.active = 2
                monitor.active_human = False
                monitor.last_progress = hotseat.time.monotonic() - 200.0
                monitor.feed_base({"kind": "seat_quiet", "player": 2, "turn": 3})
                self.assertTrue(monitor.stalled(60.0), "diagnostic heartbeats must not hide a stall")
                monitor.note_progress()
                self.assertFalse(monitor.stalled(60.0), "real progress resets the stall clock")
            finally:
                monitor.close()

    def test_ai_phase_stall_reports_do_not_restart_the_congress_wait(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            log = hotseat.Log(run_dir / "hotseat.log")
            with contextlib.closing(hotseat.Monitor(run_dir, "hs", [0, 1, 2], game_args(), log)) as monitor:
                monitor.active = 2
                with patch.object(hotseat.time, "monotonic", return_value=100.0) as clock:
                    monitor.feed_seat(2, {"kind": "wc_vote", "turn": 121, "cast": 2})
                    clock.return_value = 124.0
                    monitor.feed_seat(2, {"kind": "ai_phase_stall", "turn": 121, "active_players": [2]})
                    self.assertEqual(monitor.last_event, 124.0)
                    self.assertEqual(monitor.last_progress, 100.0)
                    clock.return_value = 125.0
                    monitor.feed_seat(2, {"kind": "ai_phase_stall_flush", "turn": 121})
                    self.assertEqual(monitor.last_event, 125.0)
                    self.assertFalse(monitor.stalled(90.0))
                    clock.return_value = 191.0
                    self.assertTrue(monitor.stalled(90.0))
                    monitor.active_human = True
                    self.assertFalse(monitor.stalled(90.0))
                    monitor.active_human = False
                    monitor.feed_seat(2, {"kind": "wc_vote", "turn": 121, "cast": 1})
                    self.assertFalse(monitor.stalled(90.0))

    def test_reload_splits_at_the_last_load_and_preserves_both_journals_in_bytes(self) -> None:
        import civ6_brain
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            db = root / "orders.sqlite"
            civ6_brain.connect(db).close()
            seat = root / "hs-p1"
            seat.mkdir()
            events = seat / "events.jsonl"
            # A Unicode line separator is part of the city's name. Only the
            # physical record terminator ends a line, even on Windows.
            old = b'{"kind":"loaded"}\r\n' + ('{"kind":"state","name":"A\u2028B"}\r\n' * 2048).encode()
            new = b'{"kind": "loaded"}\r\n{"kind":"state","turn":7,"unit":{"kind":"loaded"}}\r\n'
            events.write_bytes(old + new)
            hotseat._reset_session_storage(db, root, "hs", [1], 2, fresh_loads={1})
            self.assertEqual((seat / "events.session-2.jsonl").read_bytes(), old)
            self.assertEqual(events.read_bytes(), new)

    def test_refused_reload_copy_leaves_the_complete_journal_for_retry(self) -> None:
        import civ6_brain
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            db = root / "orders.sqlite"
            civ6_brain.connect(db).close()
            seat = root / "hs-p1"
            seat.mkdir()
            events = seat / "events.jsonl"
            old, new = b'{"kind":"state","turn":80}\n', b'{"kind":"loaded"}\n{"kind":"state","turn":6}\n'
            events.write_bytes(old + new)
            with patch.object(hotseat.shutil, "copyfileobj", side_effect=OSError("busy")):
                with self.assertRaisesRegex(OSError, "busy"):
                    hotseat._reset_session_storage(db, root, "hs", [1], 2, fresh_loads={1})
            self.assertEqual(events.read_bytes(), old + new)
            hotseat._reset_session_storage(db, root, "hs", [1], 2, fresh_loads={1})
            self.assertEqual(events.read_bytes(), new)
            self.assertEqual((seat / "events.session-2.jsonl").read_bytes(), old)

    def test_reload_handles_a_windows_sharing_violation_at_handoff(self) -> None:
        for persistent in (False, True):
            with self.subTest(persistent=persistent), tempfile.TemporaryDirectory() as tmp:
                events = Path(tmp) / "events.jsonl"
                archive = Path(tmp) / "events.session-2.jsonl"
                old, new = b'{"kind":"state","turn":31}\n', b'{"kind":"loaded"}\n'
                events.write_bytes(old + new)
                replace = Path.replace
                refused = []

                def handoff(source, destination):
                    if destination == events and source != archive and (persistent or not refused):
                        refused.append(source)
                        error = PermissionError("sharing violation")
                        error.winerror = 32
                        raise error
                    return replace(source, destination)

                with patch.object(Path, "replace", handoff), patch.object(hotseat.time, "sleep"):
                    if persistent:
                        with self.assertRaises(PermissionError):
                            hotseat._archive_seat_journal(events, archive, True)
                        self.assertEqual(events.read_bytes(), old + new)
                    else:
                        hotseat._archive_seat_journal(events, archive, True)
                        self.assertEqual(events.read_bytes(), new)
                        self.assertEqual(archive.read_bytes(), old)
                self.assertTrue(refused)

    def test_reset_session_storage_archives_old_game_and_preserves_new_loaded(self) -> None:
        import civ6_brain
        with tempfile.TemporaryDirectory() as tmp:
            run_dir = Path(tmp)
            db = run_dir / "orders.sqlite"
            conn = civ6_brain.connect(db)
            try:
                civ6_brain.write_turn(conn, "hs-p1", 5, [("unit", 1, "MOVE_TO", 1, 2)], frame=0)
                with conn:
                    conn.execute(
                        "INSERT INTO orders (run, turn, seq, kind, subject, verb, x, y, frame)"
                        " VALUES ('hs-p1', 5, 999999, 'pace', 0, 'ms', 100, 0, 998)"
                    )
            finally:
                conn.close()
            # Seat 1: game 2's loaded already arrived; Seat 2: only game 1's loaded exists.
            p1 = run_dir / "hs-p1"
            p2 = run_dir / "hs-p2"
            p1.mkdir()
            p2.mkdir()
            (p1 / "events.jsonl").write_text(
                '{"kind":"loaded","run":"hs-p1"}\n{"kind":"state","turn":1}\n'
                '{"kind":"loaded","run":"hs-p1"}\n{"kind":"state","turn":10}\n',
                encoding="utf-8",
            )
            (p2 / "events.jsonl").write_text(
                '{"kind":"loaded","run":"hs-p2"}\n{"kind":"state","turn":1}\n',
                encoding="utf-8",
            )
            hotseat._reset_session_storage(db, run_dir, "hs", [1, 2], 1)
            self.assertEqual(
                (p1 / "events.jsonl").read_text(encoding="utf-8").splitlines(),
                ['{"kind":"loaded","run":"hs-p1"}', '{"kind":"state","turn":10}'],
            )
            self.assertEqual((p2 / "events.jsonl").read_text(encoding="utf-8"), "")
            self.assertTrue((p1 / "events.session-1.jsonl").is_file())
            self.assertTrue((p2 / "events.session-1.jsonl").is_file())
            with hotseat.closing(hotseat.sqlite3.connect(str(db))) as check:
                self.assertEqual(check.execute("SELECT COUNT(*) FROM ready").fetchone()[0], 0)
                self.assertEqual(check.execute("SELECT frame FROM orders").fetchall(), [(998,)])


class WindowsPathAndLogParityTest(unittest.TestCase):
    def test_mod_path_forward_slashes_and_sqlite_attach_with_spaces(self) -> None:
        win_spaced = r"C:\Temp\civvis runs\hotseat-1\orders.sqlite"
        self.assertEqual(
            hotseat.mod_path(win_spaced, windows=True),
            "C:/Temp/civvis runs/hotseat-1/orders.sqlite",
        )
        self.assertIsNone(hotseat.orders_db_path_error(win_spaced, windows=True))

        # Real SQLite ATTACH with a space in the path and single-quote SQL framing
        # exactly as `CivvisControlAgent.lua` issues it.
        with tempfile.TemporaryDirectory(prefix="civvis runs ") as tmp:
            db_path = Path(tmp) / "orders.sqlite"
            with hotseat.closing(hotseat.sqlite3.connect(str(db_path))) as seed:
                seed.execute("CREATE TABLE ready (run TEXT)")
                seed.execute("INSERT INTO ready VALUES ('hs-p1')")
                seed.commit()
            sql_path = hotseat.mod_path(db_path, windows=True)
            self.assertNotIn("\\", sql_path)
            self.assertIn("civvis runs ", sql_path)
            with hotseat.closing(hotseat.sqlite3.connect(":memory:")) as conn:
                conn.execute(f"ATTACH DATABASE '{sql_path}' AS civvis")
                self.assertEqual(conn.execute("SELECT run FROM civvis.ready").fetchall(), [("hs-p1",)])

    def test_orders_db_path_error_warns_explicitly_on_apostrophes(self) -> None:
        win_err = hotseat.orders_db_path_error(r"C:\Temp\O'Connor\orders.sqlite", windows=True)
        self.assertIsNotNone(win_err)
        self.assertIn("apostrophe", win_err)
        self.assertIn("CIVVIS_HOTSEAT_RUNS", win_err)
        self.assertIn(r"C:\Temp\civvis-runs", win_err)

        mac_err = hotseat.orders_db_path_error("/tmp/O'Connor/orders.sqlite", windows=False)
        self.assertIsNotNone(mac_err)
        self.assertIn("apostrophe", mac_err)
        self.assertIn("CIVVIS_HOTSEAT_RUNS", mac_err)

    def test_journal_and_modding_log_parse_windows_crlf(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            events = root / "events.jsonl"
            events.write_bytes(
                b'{"kind":"hotseat_turn","turn":1,"player":0,"human":true}\r\n'
                b'{"kind":"hotseat_turn","turn":1,"player":1,"human":false}\r\n'
            )
            journal = hotseat.Journal(events)
            read = journal.read()
            self.assertEqual([e["player"] for e in read], [0, 1])
            self.assertEqual(journal.read(), [])

            modlog = root / "Modding.log"
            modlog.write_bytes(b"")
            reader = hotseat.ModdingLog(modlog)
            modlog.write_bytes(
                b"[1.0] Stage: Configure Content\r\n"
                b"[1.1] Game Mode: HOTSEAT\r\n"
                b"[1.2] Applying Component - CivvisControlAgentUI (AddUserInterfaces)\r\n"
                b"[1.3] Stage: Initializing a new game\r\n"
            )
            blocks = reader.poll()
            self.assertEqual(len(blocks), 1)
            self.assertEqual(blocks[0]["mode"], "HOTSEAT")
            self.assertTrue(blocks[0]["civvis"])


class FlexibleStagingRoom(StagingRoom):
    """StagingRoom whose lists read as the live ones do, AI, Closed, Human
    (seatorder-20261226T1928, `setup/slot-11-open.png`): a row set to AI then
    reads "Computer", and no list ever offers that word. Row 0 may become AI
    only when at least one other row is already Human
    (`g_hotseatNumHumanPlayers >= 1`)."""

    def __init__(self, kinds: list[str], **kw):
        super().__init__(kinds, **kw)
        self.row_changes: list[tuple[int, str]] = []

    def read(self, _run_dir, name: str, _fallback=None):
        bounds, rows = super().read(_run_dir, name, _fallback)
        if self.open_list is not None:
            base = self.type_y(self.open_list)
            rows = [*rows, *ocr(("AI", 508, base + 23))]
        return bounds, rows

    def click(self, _log, point) -> None:
        if self.open_list is not None:
            x, y = point
            base, index = self.type_y(self.open_list), self.open_list
            if abs(y - (base + 23)) <= 8:
                self.clicks.append((x, y))
                self.open_list = None
                other_humans = sum(1 for i, kind in enumerate(self.kinds)
                                   if i != index and kind in ("host", "player"))
                if other_humans == 0:
                    raise AssertionError("switched the last Human row to Computer")
                self.kinds[index] = "computer"
                self.row_changes.append((index, "computer"))
                return
            if abs(y - (base + 69)) <= 8:
                self.row_changes.append((index, "player"))
        super().click(_log, point)


class CivvisSlotsAndRandomizeSeatsTest(unittest.TestCase):
    PRINCE = "DIFFICULTY_PRINCE"
    EMPEROR = "DIFFICULTY_EMPEROR"

    def parse(self, *argv: str) -> argparse.Namespace:
        with patch.object(hotseat, "run", return_value=0) as run, \
                patch.object(hotseat, "refuse_a_second_harness"):
            code = hotseat.main(list(argv))
            self.assertEqual(code, 0)
            return run.call_args.args[0]

    def test_civvis_slots_maps_agents_lanes_difficulties_and_resume_in_slot_order(self) -> None:
        args = self.parse(
            "--free-for-all", "--players", "6", "--civvis-seats", "3",
            "--civvis-slots", "4,0,3", "--agents", "holy,tourist,moonshot",
            "--difficulty", self.PRINCE, "--rival-difficulty", self.EMPEROR,
            "--tag", "hs-slots",
        )
        self.assertEqual(args.civvis_slots, [4, 0, 3])
        self.assertEqual(hotseat.firaxis_rows(args), [1, 2, 5])
        self.assertEqual(
            hotseat.row_difficulties(args),
            [self.PRINCE if i in (4, 0, 3) else self.EMPEROR for i in range(6)],
        )
        config = hotseat.hotseat_config(args, Path("/tmp/hs"), Path("/tmp/hs/o.sqlite"))
        self.assertEqual(config["HotseatSeats"], [0, 3, 4])
        self.assertEqual(config["HotseatCivvisSlots"], [4, 0, 3])
        self.assertEqual(config["HotseatSeatAgents"], {"4": "holy", "0": "tourist", "3": "moonshot"})
        self.assertEqual(config["HotseatSeatLanes"], {"4": "religious", "0": "culture", "3": "science"})
        self.assertEqual(
            config["HotseatNames"],
            {"4": "CIVVIS LeapOfFaith", "0": "CIVVIS CultureShock", "3": "CIVVIS MoonshotFactory"},
        )
        # Every seat with a player of ours has its log relayed. Live
        # (seatorder-20261226T1933) seats 3 and 4 were not, and got no order.
        table_run = hotseat.ScriptedTable.__new__(hotseat.ScriptedTable)
        table_run.args, table_run.config, table_run.run_dir = args, config, Path("/tmp/hs")
        with patch.object(hotseat.watch, "EventLogBridge", side_effect=lambda _dir, tag: tag):
            table_run.open_bridges()
        self.assertEqual(sorted(table_run.bridges), ["hs-slots", "hs-slots-p0", "hs-slots-p3", "hs-slots-p4"])
        table = hotseat.table_settings(args, {"started": "2026-12-26T00:00:00Z"})
        self.assertEqual(table["civvis_slots"], [4, 0, 3])
        self.assertIn("civvis_slots", hotseat.SAVE_OWN)
        rebuilt = hotseat.settings_from_config(config)
        self.assertEqual(rebuilt["civvis_slots"], [4, 0, 3])
        self.assertEqual(rebuilt["agents"], ["holy", "tourist", "moonshot"])

        attached = game_args(players=2, name=None)
        hotseat.follow_installed_game(attached, config)
        self.assertEqual(attached.civvis_slots, [4, 0, 3])
        self.assertEqual(attached.agents, ["holy", "tourist", "moonshot"])

    def test_row_zero_can_become_computer_after_other_human_rows_are_seated(self) -> None:
        want = hotseat.wanted_slots(6, [1, 3, 5])
        self.assertEqual(want, ["computer", "player", "computer", "player", "computer", "player"])
        for host_unread in (False, True):
            with self.subTest(host_unread=host_unread):
                room = FlexibleStagingRoom(["host"] + ["computer"] * 5, host_unread=host_unread)
                said: list[str] = []
                with patch.object(hotseat, "read_screen", side_effect=room.read), \
                        patch.object(hotseat, "click", side_effect=room.click), \
                        patch.object(hotseat.time, "sleep"), \
                        patch.object(hotseat.play, "ensure_game_frontmost", return_value=True), \
                        patch.object(hotseat.play, "park_setup_pointer"), \
                        patch.object(hotseat.play.macos_input, "press_key"):
                    done = hotseat.seat_the_players(
                        Path("/tmp/r"), room.BOUNDS, 6, said.append, humans=[1, 3, 5],
                    )
                self.assertTrue(done, said)
                self.assertEqual(room.kinds, want)
                self.assertEqual(
                    room.row_changes,
                    [(1, "player"), (3, "player"), (5, "player"), (0, "computer")],
                )
                self.assertIn("staging room: 3 hotseat seats and 3 Firaxis AI, verified", said[-1])

    def test_monitor_verifies_seats_when_row_zero_is_computer(self) -> None:
        args = self.parse(
            "--free-for-all", "--players", "6", "--civvis-seats", "3",
            "--civvis-slots", "1,3,5", "--agents", "holy,tourist,moonshot",
        )
        with tempfile.TemporaryDirectory() as tmp:
            lines: list[str] = []
            monitor = hotseat.Monitor(Path(tmp), "hs", [1, 3, 5], args, lines.append)
            for seat in (1, 3, 5):
                monitor.note_turn(seat, 1)
            self.assertFalse(monitor.seats_checked)
            monitor.note_turn(1, 2)
            self.assertTrue(monitor.seats_checked)
            self.assertEqual(monitor.take_unseated(), [])
            self.assertTrue(any("seats verified" in line for line in lines), lines)
            monitor.close()

    def test_seat_fixes_handles_row_zero_computer(self) -> None:
        want = hotseat.wanted_slots(6, [1, 3, 5])
        fixes = hotseat.seat_fixes(["host", "computer", "computer", "player", "computer", "computer"], want)
        self.assertIn("row 1 (Host): open its list and choose Computer", fixes)
        self.assertIn("row 2 (Computer): open its list and choose Human", fixes)
        self.assertIn("row 6 (Computer): open its list and choose Human", fixes)
        blank = hotseat.seat_fixes(None, want)
        self.assertIn("rows 2, 4, 6: open each row's list and choose Human", blank)
        self.assertIn("rows 1, 3, 5: choose Computer", blank)

    def test_randomize_seats_and_validation(self) -> None:
        args = self.parse(
            "--players", "6", "--civvis-seats", "3", "--randomize-seats",
            "--agents", "holy,tourist,moonshot",
        )
        self.assertEqual(len(args.civvis_slots), 3)
        self.assertEqual(len(set(args.civvis_slots)), 3)
        self.assertTrue(all(0 <= s < 6 for s in args.civvis_slots))
        with patch.object(hotseat.cpl, "problem", return_value=None):  # the mods are not on every host
            drawn = [self.parse("--players", "10", "--civvis-seats", "5", "--randomize-seats",
                                "--league", "ffa").civvis_slots for _ in range(40)]
        self.assertTrue(all(0 in slots and len(set(slots)) == 5 for slots in drawn))
        self.assertGreater(len({slots.index(0) for slots in drawn}), 1, "any strategy can host")
        for bad in (
            ["--players", "6", "--civvis-seats", "3", "--civvis-slots", "1,2,3", "--league", "ffa"],
            ["--players", "6", "--civvis-slots", "0,1,2"],
            ["--players", "6", "--randomize-seats"],
            ["--players", "6", "--civvis-seats", "3", "--civvis-slots", "0,1,2", "--randomize-seats"],
            ["--players", "6", "--civvis-seats", "3", "--civvis-slots", "0,1"],
            ["--players", "6", "--civvis-seats", "3", "--civvis-slots", "0,1,1"],
            ["--players", "6", "--civvis-seats", "3", "--civvis-slots", "0,1,6"],
            ["--players", "6", "--civvis-seats", "3", "--civvis-slots", "a,b,c"],
        ):
            with self.subTest(bad=bad), patch.object(hotseat, "run") as run, \
                    patch.object(hotseat, "refuse_a_second_harness"), \
                    patch("sys.stderr", new_callable=io.StringIO):
                code = hotseat.main(bad)
                self.assertNotEqual(code, 0)
                run.assert_not_called()


if __name__ == "__main__":
    unittest.main()
