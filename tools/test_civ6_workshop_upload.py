#!/usr/bin/env python3
"""The Workshop upload (`civ6_control/workshop_upload.py`), with a stand-in for Steam.

Every upload reaches players within minutes, so what must hold is what stops one:
other files than the tested build, an item of another account, a second sending.
"""

from __future__ import annotations

import contextlib
import hashlib
import io
import json
import os
import shutil
import subprocess
import sys
import tempfile
import unittest
from pathlib import Path
from types import SimpleNamespace
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))

from civ6_control import rivals, workshop, workshop_upload as up  # noqa: E402


def setUpModule() -> None:
    """A build's day comes from git. The tests below stand in for every command
    the upload runs, and git would get their answers."""
    day = mock.patch.object(rivals, "version_date", return_value="20261226")
    day.start()
    unittest.addModuleCleanup(day.stop)


class FakeSteam:
    me = 7

    def __init__(self, live: dict[str, str]) -> None:
        self.live, self.sent, self.downloads = live, [], 0
        self.text, self.copy = "the old page", None
        self.gallery_count = 0
        self.answer = SimpleNamespace(item=up.ITEM, agreement=False)
        self.row = {"owner": 7, "visibility": 0, "banned": False, "title": rivals.NAME.encode(),
                    "item": up.ITEM, "app": up.APP, "updated": 1,
                    "preview": 2 ** 64 - 1, "preview_bytes": 0}

    def details(self):
        return SimpleNamespace(**self.row, description=self.text.replace("\n", "\r\n").encode(),
                               bytes=sum(len(body.encode()) for body in self.live.values()))

    def state(self) -> int:
        return 5

    def update(self, content, description, note):
        self.sent.append(note)
        self.live, self.text = up.contents(content), description
        return self.answer

    def cover(self, picture):
        self.sent.append(picture)
        self.row["preview"] = 99
        return self.answer

    def additional_previews(self) -> int:
        return self.gallery_count

    def add_gallery(self, pictures):
        self.sent.append(tuple(pictures))
        self.gallery_count += len(pictures)
        return self.answer

    def download(self) -> None:
        self.downloads += 1

    def until(self, done, seconds, message) -> None:
        for name, body in self.live.items():
            (self.copy / name).write_bytes(body.encode("utf-8"))
        up.require(done(), message)


class UploadTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls) -> None:
        pages = {"CivvisPlanner.lua": 'include("CivvisPlanner0000")', "CivvisPlanner0000.lua": "-- page"}
        compiler = mock.patch("workshop_planner.certified", return_value=(pages, {}))
        compiler.start()
        cls.addClassCleanup(compiler.stop)
        cls.build = rivals.release()
        cls.number = up.version(cls.build)
        manifest = cls.build[rivals.MANIFEST]
        cls.old = {**cls.build, rivals.MANIFEST: manifest.replace(f'version="{cls.number}"', 'version="1"', 1)}

    def setUp(self) -> None:
        folder = tempfile.TemporaryDirectory()
        self.addCleanup(folder.cleanup)
        self.tmp = Path(folder.name).resolve()
        self.stage, self.copy = self.tmp / "stage", self.tmp / "copy"
        self.copy.mkdir()
        for name, body in self.old.items():
            # The staged build and Steam agree byte for byte, also on Windows.
            (self.copy / name).write_bytes(body.encode("utf-8"))
        self.package(f"Version {self.number}. Better.")
        self.steam = FakeSteam(dict(self.old))
        self.steam.copy = self.copy

    def package(self, note: str) -> None:
        with contextlib.redirect_stdout(io.StringIO()):
            workshop.main(["vdf", str(self.stage), "--item", rivals.PUBLIC_ITEM, "--public-beta", "--note", note])

    def candidate(self, build: str | None = None) -> dict:
        return up.candidate(self.stage, build)

    def refused(self, words: str, function, *args, **kwargs) -> None:
        with self.assertRaises(up.Refused) as caught:
            function(*args, **kwargs)
        self.assertIn(words, str(caught.exception))

    def browser_result(self, **changes):
        data = dict(agents=[{"name": "foundry"}], deals=1, site_commit="1" * 40, shared_source_match=True,
                    wasm_sha256=hashlib.sha256(b"site").hexdigest(), shared_sha256="2" * 64, planner_sha256="3" * 64,
                    setup_sha256=hashlib.sha256(self.build["CivvisSetup.sql"].encode()).hexdigest(),
                    rivals_sha256=hashlib.sha256(self.build["CivvisRivals.lua"].encode()).hexdigest())
        return SimpleNamespace(stdout=json.dumps({**data, **changes}).encode())

    def with_browser(self, new):
        path = self.tmp / "site file.wasm"
        path.write_bytes(b"site")
        with mock.patch.object(up.subprocess, "run", return_value=self.browser_result()) as run:
            new["parity"] = up.site_parity(new, path)
        self.assertEqual(run.call_args.args[0], ["node", up.PARITY, "--release", path, self.stage / "content"])

    def test_site_command_downloads_release_and_never_opens_steam(self) -> None:
        def compare(command, **kwargs):
            self.assertTrue(kwargs["check"])
            if command[0] == "curl":
                self.assertEqual(command[-1], up.SITE)
                command[-2].write_bytes(b"site")
            else:
                self.assertEqual(command[:3], ["node", up.PARITY, "--release"])
                self.assertEqual(command[3].read_bytes(), b"site")
                return self.browser_result()

        with mock.patch.object(up.subprocess, "run", side_effect=compare), mock.patch.object(up, "session") as steam, \
                contextlib.redirect_stdout(io.StringIO()) as printed:
            self.assertEqual(up.main(["site", str(self.stage)]), 0)
        proof = json.loads(printed.getvalue())
        self.assertEqual((proof["site"], proof["build"]), (up.SITE, self.candidate()["build"]))
        steam.assert_not_called()

    def test_failed_comparison_stops_upload_before_steam_and_writes_no_receipt(self) -> None:
        new = self.candidate()
        path = self.tmp / "browser.wasm"
        path.write_bytes(b"site")
        for result in (subprocess.CalledProcessError(1, "node"), self.browser_result(shared_source_match=False),
                       self.browser_result(site_commit=None), self.browser_result(wasm_sha256="4" * 64),
                       self.browser_result(rivals_sha256="5" * 64), self.browser_result(agents=[])):
            with mock.patch.object(up.subprocess, "run", side_effect=[result]), \
                    mock.patch.object(up, "session") as steam, contextlib.redirect_stderr(io.StringIO()):
                self.assertEqual(up.main(["upload", str(self.stage), "--build", new["build"],
                                          "--site-wasm", str(path)]), 1)
            steam.assert_not_called()
            self.assertFalse(up.receipt(new).exists())

    def test_upload_requires_this_build_and_rechecks_content_after_comparison(self) -> None:
        new = self.candidate()
        self.refused("site comparison", up.upload, self.steam, new, live_copy=self.copy)
        self.with_browser(new)
        with mock.patch.dict(new["parity"], build="wrong"):
            self.refused("site comparison", up.upload, self.steam, new, live_copy=self.copy)
        (self.stage / "content" / "CivvisPlanner0000.lua").write_bytes(b"-- replaced")
        self.refused("changed on the way", up.upload, self.steam, new, live_copy=self.copy)
        self.assertFalse(up.receipt(new).exists())
        self.assertEqual(self.steam.sent, [])

    def write_trial(self, new):
        hashes = {k: hashlib.sha256(v.encode()).hexdigest() for k, v in new["files"].items()}
        digest = hashlib.sha256(json.dumps(hashes, sort_keys=True, separators=(",", ":")).encode()).hexdigest()
        def game(enabled):
            return dict(tested=dict(package_sha256=digest), seats=[1], turns=1, reported_applied=2,
                        handoffs=dict(seats=[1], restored=1, without_switch=0, same_frame=True, yields=enabled))
        mixer = game(True)
        mixer["tested"]["mixer_trace"] = True
        mixer["handoffs"].update(checked_frames=17, mixer_writes=0, production_closes=0, normal_playback=True)
        data = dict(game(True), resume=game(False), mixer=mixer)
        path = self.stage / "handoffs.json"
        path.write_text(json.dumps(data))
        self.write_saves(new)
        return path, data

    def write_saves(self, new, **played):
        """What `workshop.py verify --play --after` prints, for the build that players have here."""
        found = dict(games=9, older_build=rivals.build_id(self.old), older_saves=4, restored_strategies=7)
        path = self.stage / "games.json"
        path.write_text(json.dumps(dict(payload_sha256=up.file_hashes(new), played={**found, **played})))
        return path

    @mock.patch.object(up, "check_handoffs", new=lambda new: None)
    def test_saves_of_the_version_players_have_must_go_on_with_these_files(self):
        new = self.candidate()
        self.with_browser(new)
        self.write_trial(new)
        path = self.stage / "games.json"
        good = json.loads(path.read_text())
        for changed, words in [
                (None, "need games.json"), ({}, "need games.json"), (dict(good, played=None), "need games.json"),
                # `verify` without --play, and --play without --after, name no older build.
                (dict(payload_sha256=good["payload_sha256"]), "need games.json"),
                (dict(good, played=dict(games=9)), "need games.json"),
                (dict(good, payload_sha256=dict(good["payload_sha256"], **{rivals.MANIFEST: "0" * 64})), "other files"),
                (dict(good, played=dict(good["played"], older_build="0" * 12)), "players have"),
                (dict(good, played=dict(good["played"], older_saves=0)), "no save of the live version"),
                (dict(good, played=dict(good["played"], restored_strategies=True)), "no save of the live version")]:
            path.write_text(json.dumps(changed))
            with self.subTest(words=words):
                self.refused(words, up.upload, self.steam, new, live_copy=self.copy)
        path.unlink()
        self.refused("need games.json", up.upload, self.steam, new, live_copy=self.copy)
        self.assertFalse(up.receipt(new).exists())
        self.assertEqual(self.steam.sent, [])

    @mock.patch.object(up, "check_handoffs", new=lambda new: None)
    def test_only_live_handoffs_of_this_package_can_ship(self):
        new = self.candidate()
        self.with_browser(new)
        self.refused("handoffs.json", up.upload, self.steam, new, live_copy=self.copy)
        path, data = self.write_trial(new)
        probe = data["mixer"]
        def altered(**fields):
            return dict(data, mixer=dict(probe, handoffs=dict(probe["handoffs"], **fields)))

        for changed in [None, {}, dict(data, tested={}), dict(data, resume=None), dict(data, mixer=None),
                        dict(data, mixer=data["resume"]), dict(data, mixer=dict(data["mixer"], tested={})),
                        dict(data, mixer=dict(data["mixer"], handoffs=dict(seats=[1], restored=1, quiet_switches=0))),
                        dict(data, mixer=dict(data["mixer"], handoffs=dict(seats=[1], restored=0, quiet_switches=1))),
                        altered(checked_frames=0), altered(mixer_writes=1), altered(mixer_writes=False),
                        altered(production_closes=1), altered(production_closes=False), altered(production_closes=None),
                        altered(normal_playback=False), altered(normal_playback=1), altered(normal_playback=None),
                        dict(data, turns=2, handoffs=dict(data["handoffs"], restored=2)),
                        altered(same_frame=False), altered(yields=False), altered(restored=2),
                        dict(data, turns=2), dict(data, resume=dict(data["resume"], turns=True)),
                        dict(data, handoffs=dict(data["handoffs"], same_frame=False)),
                        dict(data, resume=data["mixer"]),
                        dict(data, seats=[2]), dict(data, resume=dict(data, resume=None)),
                        altered(without_switch=1), altered(without_switch=None), altered(without_switch=False),
                        altered(restored=0), altered(restored=2, without_switch=-1),
                        dict(data, handoffs=dict(seats=[1], restored=0, yields=True))]:
            path.write_text(json.dumps(changed))
            self.refused("handoff", up.upload, self.steam, new, live_copy=self.copy)
        self.assertFalse(up.receipt(new).exists())
        self.assertEqual(self.steam.sent, [])

    def test_a_missing_panel_or_failed_handoff_cannot_ship(self) -> None:
        new = self.candidate()
        self.with_browser(new)
        self.assertIn("ToolTipLoader_CivvisProduction.lua", up.solo.PANELS)
        self.assertIn("ToolTipLoader_CivvisMap.lua", up.solo.PANELS)
        for name in (*up.solo.PANELS, "CivvisSoloAdapter.lua", "CivvisSoloBody.lua"):
            manifest = new["files"][rivals.MANIFEST].replace(f"<File>{name}</File>", "", 1)
            with mock.patch.dict(new["files"], {rivals.MANIFEST: manifest}):
                self.refused("registration", up.check_handoffs, new)
        lua = str(self.tmp / "Lua runtime" / "lua5.1.exe")
        script = Path(up.__file__).resolve().parent / "mod" / "solo_seat_test.lua"
        for outcome in [FileNotFoundError(), subprocess.TimeoutExpired("lua5.1", 30),
                        subprocess.CalledProcessError(1, "lua5.1", stderr=b"leak"), SimpleNamespace(stdout=b"")]:
            with (mock.patch.object(shutil, "which", return_value=lua),
                  mock.patch.object(up.subprocess, "run", side_effect=[outcome]) as run):
                self.refused("handoff", up.upload, self.steam, new, live_copy=self.copy)
                self.assertEqual(run.call_args.args[0], [
                    lua, script.as_posix(), "--handoff", (self.stage / "content").as_posix()])
        self.assertEqual(self.steam.sent, [])
        self.assertFalse(up.receipt(new).exists())

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_staged_opponent_regressions_are_detected(self) -> None:
        # Keep the checkout intact. Only the exact scripts a subscriber
        # would get have lost their friendship, trade, policy or camp protection.
        new = self.candidate()
        for name, broken, reason in (
            ("CivvisSoloAdapter.lua", lambda s: s + "\nCivvisSolo.befriend = function() return true end\n",
             "friendship after only four turns"),
            ("CivvisSoloAdapter.lua", lambda s: s + "\nCivvisSolo.dropAsk = function(to) CivvisSolo.asking[to] = nil end\n",
             "unsent gift left after close"),
            ("CivvisSoloBody.lua", lambda s: s + "\nCivvisPolicy.carried = function() return false end\n",
             "matching hand after an obsolete card"),
            ("CivvisSolo.lua", lambda s: s.replace("UNIT_SPEARMAN", "UNIT_SCOUT"), "unexpected clan unit stopped"),
        ):
            with self.subTest(reason=reason):
                original = new["files"][name]
                body = broken(original)
                self.assertNotEqual(original, body)
                path = self.stage / "content" / name
                path.write_bytes(body.encode())
                try:
                    with mock.patch.dict(new["files"], {name: body}):
                        self.refused(reason, up.check_handoffs, new)
                finally:
                    path.write_bytes(original.encode())

    @unittest.skipUnless(shutil.which("lua5.1"), "requires Lua 5.1")
    def test_packaged_layer_regression_is_detected(self) -> None:
        new = self.candidate()
        self.with_browser(new)
        up.check_handoffs(new)
        name = "CivvisSoloMark.lua"
        body = new["files"][name].replace("Yield_Icons", "Wrong_Layer")
        self.assertNotEqual(body, new["files"][name])
        (self.stage / "content" / name).write_bytes(body.encode())
        new["files"][name] = body
        self.refused("handoff test failed", up.upload, self.steam, new, live_copy=self.copy)
        self.assertEqual(self.steam.sent, [])
        self.assertFalse(up.receipt(new).exists())

    @mock.patch.object(up, "check_handoffs", new=lambda new: None)
    def test_a_tested_build_goes_up_once(self) -> None:
        new = self.candidate(rivals.build_id(self.build))
        self.with_browser(new)
        path, _ = self.write_trial(new)
        result = up.upload(self.steam, new, live_copy=self.copy)
        self.assertEqual(self.steam.sent, [f"Version {self.number}. Better."])
        self.assertTrue(result["live"]["size_is_new"] and result["live"]["text_is_new"])
        kept = json.loads(up.receipt(new).read_text())
        self.assertEqual((kept["replaces"], kept["version"]), (rivals.build_id(self.old), self.number))
        self.assertIn("finished", kept)
        self.assertEqual(kept["handoffs_sha256"], hashlib.sha256(path.read_bytes()).hexdigest())
        self.assertEqual(kept["games_sha256"], hashlib.sha256((self.stage / "games.json").read_bytes()).hexdigest())
        self.assertEqual(kept["parity"], new["parity"])

        (self.copy / rivals.MANIFEST).write_bytes(self.old[rivals.MANIFEST].encode("utf-8"))
        self.steam.live = dict(self.old)
        self.refused("sent already", up.upload, self.steam, new, live_copy=self.copy)
        self.assertEqual(len(self.steam.sent), 1)

    @mock.patch.object(up, "check_handoffs", new=lambda new: None)
    def test_a_session_that_ends_without_an_answer_still_counts_as_sent(self) -> None:
        new = self.candidate()
        self.with_browser(new)
        self.write_trial(new)
        with mock.patch.object(self.steam, "update", side_effect=up.Refused("no answer")):
            self.refused("no answer", up.upload, self.steam, new, live_copy=self.copy)
        self.refused("sent already", up.upload, self.steam, new, live_copy=self.copy)

    def test_only_the_tested_files_of_this_item_are_taken(self) -> None:
        self.refused("not the tested", self.candidate, "0" * 12)
        self.package("Better.")
        self.refused("must begin with", self.candidate)
        self.package(f"Version {self.number}. See {Path.home()}/notes")
        self.refused("names a folder of this computer", self.candidate)
        self.package(f"Version {self.number}. " + "x" * 8000)
        self.refused("longer than Steam takes", self.candidate)
        page = self.stage / "workshop_item.vdf"
        page.write_text(page.read_text().replace(rivals.PUBLIC_ITEM, "12345"))
        self.refused("is not for item", self.candidate)

    def test_a_rehashed_item_cannot_lose_or_change_a_planner_page(self) -> None:
        page = self.stage / "content/CivvisPlanner0000.lua"
        page.write_bytes(b"-- stale")
        self.refused("tested planner", self.candidate, rivals.build_id(up.contents(page.parent)))
        page.unlink()
        self.refused("tested planner", self.candidate)

    def test_check_distinguishes_guide_edits_from_release_notes(self) -> None:
        new = self.candidate()
        self.steam.text = ("[b]Start here[/b] → [url=https://civvis.ai/]Guide[/url]\n\n"
                           "[h2]What changed in version 1[/h2]\nOlder notes.\n\nPublic beta.")
        new["description"] = self.steam.text.replace("version 1", "version 2")
        live = up.check(self.steam, new)["live"]
        self.assertFalse(live["text_is_new"])
        review = live["page_review"]
        self.assertEqual((review["live_words"], review["staged_words"]), (12, 12))
        self.assertFalse(review["guide_changed"])
        self.assertFalse(review["summary_changed"])

        new["description"] = new["description"].replace("Older notes.", "Rivals defend cities.")
        review = up.check(self.steam, new)["live"]["page_review"]
        self.assertFalse(review["guide_changed"])
        self.assertTrue(review["summary_changed"])
        self.assertEqual(review["staged_words"], 13)
        new["description"] = new["description"].replace("Public beta.", "Keep the mod enabled.")
        self.assertTrue(up.check(self.steam, new)["live"]["page_review"]["guide_changed"])
        self.steam.text = new["description"]
        self.assertNotIn("page_review", up.check(self.steam, new)["live"])
        self.assertEqual(self.steam.sent, [])

    def test_the_item_must_be_ours_and_public(self) -> None:
        new = self.candidate()
        for field, value, words in (("owner", 8, "does not own"), ("visibility", 2, "not public"),
                                    ("banned", True, "not public"), ("title", b"Other", "another title")):
            with self.subTest(field), mock.patch.dict(self.steam.row, {field: value}):
                self.refused(words, up.upload, self.steam, new, live_copy=self.copy)
        self.assertEqual(self.steam.sent, [])

    def test_only_a_newer_version_over_the_live_one(self) -> None:
        new = self.candidate()
        self.steam.live["extra"] = "changed on Steam since"
        self.refused("not the live one", up.upload, self.steam, new, live_copy=self.copy)
        (self.copy / rivals.MANIFEST).write_bytes(self.build[rivals.MANIFEST].encode("utf-8"))
        self.refused("is not newer", up.upload, self.steam, new, live_copy=self.copy)
        (self.stage / "content" / rivals.MANIFEST).write_bytes((self.build[rivals.MANIFEST] + "\n").encode("utf-8"))
        (self.copy / rivals.MANIFEST).write_bytes(self.old[rivals.MANIFEST].encode("utf-8"))
        self.steam.live = dict(self.old)
        self.refused("changed on the way", up.upload, self.steam, new, live_copy=self.copy)
        self.assertEqual(self.steam.sent, [])

    def test_steams_copy_is_compared_file_by_file(self) -> None:
        new = self.candidate()
        self.refused("does not have this version", up.fetch, self.steam, new, copy=self.copy)
        self.steam.live, self.steam.text = dict(self.build), new["description"]
        self.assertTrue(up.fetch(self.steam, new, copy=self.copy)["delivered"])
        self.assertTrue(up.fetch(self.steam, new, copy=self.copy)["delivered"])
        self.assertEqual(self.steam.downloads, 1)

    def test_no_session_while_somebody_plays(self) -> None:
        def never(_library):
            self.fail("Steam was asked")

        with self.assertRaises(up.Refused), up.session(self.tmp, steam=never, game_pids=lambda: [1]):
            pass
        with mock.patch.object(up.gamelock, "acquire", return_value=False), \
                self.assertRaises(up.Refused), up.session(self.tmp, steam=never, game_pids=lambda: []):
            pass

    def test_a_session_names_the_game_and_gives_everything_back(self) -> None:
        seen, here = [], os.getcwd()

        class Client:
            def __init__(self, library) -> None:
                seen.append(Path("steam_appid.txt").read_text().strip())

            def close(self) -> None:
                seen.append("closed")

        with mock.patch.object(up.gamelock, "acquire", return_value=True), \
                mock.patch.object(up.gamelock, "release", lambda: seen.append("released")):
            with self.assertRaises(ValueError), up.session(self.tmp, steam=Client, game_pids=lambda: []):
                raise ValueError
        self.assertEqual(seen, [str(up.APP), "closed", "released"])
        self.assertEqual(os.getcwd(), here)

    def test_a_page_without_a_picture_gets_ours_and_nothing_else_changes(self) -> None:
        self.assertFalse(up.check(self.steam, self.candidate())["live"]["picture"])
        with mock.patch.object(self.steam, "until", lambda done, seconds, message: up.require(done(), message)):
            self.assertTrue(up.cover(self.steam)["uploaded"])
        self.assertEqual(self.steam.sent, [up.COVER.resolve()])
        self.assertEqual((self.steam.live, self.steam.text), (self.old, "the old page"))
        self.assertTrue(up.check(self.steam, self.candidate())["live"]["picture"])

    def test_a_picture_that_is_there_stays(self) -> None:
        self.steam.row["preview"] = 5
        self.assertFalse(up.cover(self.steam)["uploaded"])
        self.steam.row.update(preview=0, preview_bytes=900)
        self.assertFalse(up.cover(self.steam)["uploaded"])
        self.assertEqual(self.steam.sent, [])

    def test_only_a_picture_steam_takes_goes_to_our_own_item(self) -> None:
        large = self.tmp / "large.jpg"
        large.write_bytes(b"x" * up.COVER_BYTES)
        for picture in (large, self.tmp / "none.jpg"):
            self.refused("less than 1 MiB", up.cover, self.steam, picture)
        self.steam.row["owner"] = 8
        self.refused("does not own", up.cover, self.steam)
        self.assertEqual(self.steam.sent, [])

    def test_the_cover_command_takes_no_build(self) -> None:
        for words, args in (("takes no build", ["cover", str(self.stage)]),
                            ("takes no build", ["gallery", str(self.stage)]),
                            ("needs OUT", ["check"])):
            with contextlib.redirect_stderr(io.StringIO()) as said, self.assertRaises(SystemExit):
                up.main(args)
            self.assertIn(words, said.getvalue())

    def test_a_page_without_gallery_cards_gets_all_five_and_nothing_else_changes(self) -> None:
        expected = up.default_gallery()
        self.assertEqual([p.name for p in expected], [
            "01-how-civvis-works.jpg",
            "02-three-step-setup.jpg",
            "03-eight-strategies.jpg",
            "04-real-civ6-and-simulator.jpg",
            "05-in-game-tools-and-alerts.jpg",
            "06-independent-ai-bonuses.jpg",
        ])
        self.assertEqual(up.check(self.steam, self.candidate())["live"]["gallery_count"], 0)
        with mock.patch.object(self.steam, "until", lambda done, seconds, message: up.require(done(), message)):
            result = up.gallery(self.steam)
        self.assertTrue(result["uploaded"])
        self.assertEqual(result["gallery_count"], 6)
        self.assertEqual(result["files"], [p.name for p in expected])
        self.assertEqual(self.steam.sent, [tuple(p.resolve() for p in expected)])
        self.assertEqual((self.steam.live, self.steam.text), (self.old, "the old page"))
        self.assertEqual(up.check(self.steam, self.candidate())["live"]["gallery_count"], 6)

    def test_existing_gallery_cards_are_not_duplicated(self) -> None:
        self.steam.gallery_count = 6
        result = up.gallery(self.steam)
        self.assertFalse(result["uploaded"])
        self.assertEqual(result["gallery_count"], 6)
        self.assertEqual(self.steam.sent, [])

    def test_only_valid_gallery_images_go_to_our_own_item(self) -> None:
        large = self.tmp / "large.jpg"
        large.write_bytes(b"x" * up.COVER_BYTES)
        tiny = self.tmp / "ok.jpg"
        tiny.write_bytes(b"ok")
        self.refused("no gallery images", up.gallery, self.steam, [])
        for bad in ([large], [self.tmp / "missing.jpg"]):
            self.refused("less than 1 MiB", up.gallery, self.steam, bad)
        self.steam.row["owner"] = 8
        self.refused("does not own", up.gallery, self.steam, [tiny])
        self.assertEqual(self.steam.sent, [])

    def test_gallery_refuses_a_link_to_an_image(self) -> None:
        image, link = self.tmp / "ok.jpg", self.tmp / "link.jpg"
        image.write_bytes(b"ok")
        try:
            link.symlink_to(image)
        except OSError as error:
            if getattr(error, "winerror", None) != 1314:
                raise
            self.skipTest("Windows has not granted permission to create a symbolic link")
        self.refused("less than 1 MiB", up.gallery, self.steam, [link])
        self.assertEqual(self.steam.sent, [])

    def test_an_upload_must_name_the_tested_build(self) -> None:
        with contextlib.redirect_stderr(io.StringIO()) as said, self.assertRaises(SystemExit):
            up.main(["upload", str(self.stage)])
        self.assertIn("needs --build", said.getvalue())


if __name__ == "__main__":
    unittest.main()
