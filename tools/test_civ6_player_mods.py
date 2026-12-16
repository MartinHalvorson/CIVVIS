#!/usr/bin/env python3
"""Tests for `civ6_control/player_mods.py`: the 7 standard UI mods and BBS."""

from __future__ import annotations

import io
import sqlite3
import sys
import tempfile
import unittest
import zipfile
from contextlib import redirect_stdout
from pathlib import Path
from unittest import mock

HERE = Path(__file__).resolve().parent
sys.path.insert(0, str(HERE))
sys.path.insert(0, str(HERE / "civ6_control"))

from civ6_control import install as modinstall  # noqa: E402
from civ6_control import player_mods  # noqa: E402


def write_fake_mod(folder: Path, mod_id: str, title: str = "Sample Mod",
                   *, enabled: str | None = None) -> Path:
    folder.mkdir(parents=True, exist_ok=True)
    flag = f"\n\t\t<EnabledByDefault>{enabled}</EnabledByDefault>" if enabled is not None else ""
    modinfo = (
        '<?xml version="1.0" encoding="utf-8"?>\n'
        f'<Mod id="{mod_id}" version="1">\n'
        f'\t<Properties>\n\t\t<Name>{title}</Name>{flag}\n\t</Properties>\n'
        '\t<Files><File>sample.lua</File></Files>\n'
        '</Mod>\n'
    )
    (folder / f"{folder.name}.modinfo").write_text(modinfo, encoding="utf-8")
    (folder / "sample.lua").write_text("-- sample\n", encoding="utf-8")
    return folder


def make_mods_sqlite(path: Path, entries: list[tuple[str, str, int | None]]) -> Path:
    """Create a minimal Civ VI Mods.sqlite with (ModId, ScannedPath, Disabled).

    `disabled=0` inserts an active ModGroupItems row (matching real Civ VI),
    `disabled=1` inserts a disabled row, and `disabled=None` omits the
    ModGroupItems row altogether (ungrouped / unloaded in Civ VI).
    """
    con = sqlite3.connect(str(path))
    try:
        con.executescript("""
            CREATE TABLE ModGroups (ModGroupRowId INTEGER PRIMARY KEY, SortIndex INTEGER, Selected INTEGER);
            CREATE TABLE ScannedFiles (ScannedFileRowId INTEGER PRIMARY KEY, Path TEXT);
            CREATE TABLE Mods (ModRowId INTEGER PRIMARY KEY, ModId TEXT, ScannedFileRowId INTEGER);
            CREATE TABLE ModGroupItems (ModGroupRowId INTEGER, ModRowId INTEGER, Disabled INTEGER);
            INSERT INTO ModGroups VALUES (1, 0, 1);
        """)
        for idx, (mod_id, scanned_path, disabled) in enumerate(entries, start=1):
            con.execute("INSERT INTO ScannedFiles VALUES (?, ?)", (idx, scanned_path))
            con.execute("INSERT INTO Mods VALUES (?, ?, ?)", (idx, mod_id, idx))
            if disabled is not None:
                con.execute("INSERT INTO ModGroupItems VALUES (1, ?, ?)", (idx, disabled))
        con.commit()
    finally:
        con.close()
    return path


class RegistryAndParsingTest(unittest.TestCase):
    def test_registry_has_seven_standard_ui_mods_plus_bbs(self) -> None:
        self.assertEqual(len(player_mods.STANDARD_UI_MODS), 7)
        self.assertEqual(len(player_mods.STANDARD_UI_NAMES), 7)
        self.assertEqual(player_mods.BBS_NAME, "bbs")
        self.assertEqual(len(player_mods.ALL_MODS), 8)
        ids = [mod.workshop_id for mod in player_mods.ALL_MODS]
        self.assertEqual(len(ids), len(set(ids)), "distinct Steam Workshop item ids")
        for mod in player_mods.STANDARD_UI_MODS:
            self.assertEqual(mod.kind, "ui")
            self.assertTrue(mod.workshop_url.endswith(str(mod.workshop_id)))
        self.assertEqual(player_mods.BBS_MOD.kind, "map")
        self.assertEqual(player_mods.BBS_MOD.workshop_id, 2749991372)

    def test_parse_names_validates_deduplicates_and_preserves_order(self) -> None:
        self.assertEqual(player_mods.parse_names(None), [])
        self.assertEqual(player_mods.parse_names(""), [])
        self.assertEqual(
            player_mods.parse_names("quick-deals, bbs, QUICK-DEALS, detailed-map-tacks"),
            ["quick-deals", "bbs", "detailed-map-tacks"],
        )
        with self.assertRaisesRegex(ValueError, "unknown player mod bogus-mod"):
            player_mods.parse_names("quick-deals,bogus-mod")

    def test_enabled_by_default_sets_flag_once_in_properties(self) -> None:
        raw = '<Mod id="x"><Properties><Name>Test</Name><EnabledByDefault>0</EnabledByDefault></Properties></Mod>'
        updated = player_mods.enabled_by_default(raw)
        self.assertIn("<EnabledByDefault>1</EnabledByDefault>", updated)
        self.assertNotIn("<EnabledByDefault>0</EnabledByDefault>", updated)
        with self.assertRaises(ValueError):
            player_mods.enabled_by_default("<Mod id='x'/>")

    def test_all_registered_mods_have_verified_guids_and_sukritact_exports_vfs(self) -> None:
        for mod in player_mods.ALL_MODS:
            self.assertTrue(mod.mod_id, f"{mod.name} missing verified ModId")
        suk_raw = (
            '<Mod id="805cc499-c534-4e0a-bdce-32fb3c53ba38" version="1">\n'
            '  <Properties><Name>Sukritact</Name></Properties>\n'
            '  <InGameActions>\n'
            '    <ReplaceUIScript id="Replace_CityBannerManager"/>\n'
            '  </InGameActions>\n'
            '</Mod>\n'
        )
        prepared = player_mods.prepare_modinfo("sukritact-simple-ui", suk_raw)
        self.assertIn("<EnabledByDefault>1</EnabledByDefault>", prepared)
        self.assertIn('id="Civvis_Suk_ImportFiles"', prepared)
        self.assertIn(f"<File>{player_mods.SUKRITACT_BANNER_EXPORT}</File>", prepared)
        # The shipped CityBannerManager.lua loads every exported file whose name
        # begins "CityBannerManager_" by itself: one we also load by name would
        # load twice and recurse without end.
        for path in player_mods.SUKRITACT_VFS_FILES:
            self.assertFalse(path.rsplit("/", 1)[-1].lower().startswith("citybannermanager_"), path)
        self.assertIn("<File>UI/Common/Suk_WonderBuiltPopup.lua</File>", prepared)
        # Idempotent if applied twice, and untouched for other mods.
        self.assertEqual(prepared.count("Civvis_Suk_ImportFiles"), 1)
        self.assertNotIn("Civvis_Suk_ImportFiles", player_mods.prepare_modinfo("bbs", suk_raw))


    def test_the_copy_holds_the_banner_script_under_both_names(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            copy = Path(tmp)
            script = copy / player_mods.SUKRITACT_BANNER
            script.parent.mkdir(parents=True)
            script.write_text('include("CityBannerManager.lua")\n', encoding="utf-8")
            player_mods.add_exports("bbs", copy)
            self.assertFalse((copy / player_mods.SUKRITACT_BANNER_EXPORT).exists())
            player_mods.add_exports("sukritact-simple-ui", copy)
            self.assertEqual((copy / player_mods.SUKRITACT_BANNER_EXPORT).read_bytes(),
                             script.read_bytes(), "ours, for the wrapper")
            self.assertTrue(script.is_file(), "the mod's own, for its own loader")


class DiscoveryAndSubscriptionsTest(unittest.TestCase):
    def test_subscribed_workshop_mod_ids_reads_only_enabled_workshop_entries(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            db = make_mods_sqlite(
                Path(tmp) / "Mods.sqlite",
                [
                    ("5aceed03-8639-4a81-8cbf-03f54d543502",
                     "/Steam/steamapps/workshop/content/289070/2460661464/QuickDeals.modinfo", 0),
                    ("4ecfcc62-5471-4435-b295-590df213e8d8",
                     "/Steam/steamapps/workshop/content/289070/2428969051/DMT.modinfo", 1),
                    # Absent from ModGroupItems (None): Civ VI does NOT load ungrouped mods.
                    ("8d4fa23a-ef43-440c-8422-2bec11f8f5d7",
                     "/Steam/steamapps/workshop/content/289070/873246701/BTS.modinfo", None),
                    ("c88cba8b-8311-4d35-90c3-51a4a5d66550",
                     "/Game/DLC/CivvisMod_Bbs/BBS.modinfo", 0),
                ],
            )
            active = player_mods.subscribed_workshop_mod_ids(db)
        self.assertEqual(active, {"5ACEED03-8639-4A81-8CBF-03F54D543502"})
        self.assertEqual(player_mods.subscribed_workshop_mod_ids(Path("/nonexistent/Mods.sqlite")),
                         set())

    def test_sync_skips_manual_user_copy_with_matching_mod_id(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cache = base / "cache"
            parent = base / "Mods"
            # User manually extracted Quick Deals into Mods/MyQuickDeals
            write_fake_mod(parent / "MyQuickDeals", player_mods.REGISTRY["quick-deals"].mod_id, "QD")
            write_fake_mod(cache / "quick-deals", player_mods.REGISTRY["quick-deals"].mod_id, "QD")
            write_fake_mod(cache / "bbs", player_mods.BBS_MOD.mod_id, "BBS")
            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}):
                changed, installed, skipped = player_mods.sync(
                    parent, ["quick-deals", "bbs"],
                    workshop_dirs=[base / "no-ws"], mods_db=base / "no-db.sqlite",
                )
            self.assertTrue(changed)
            self.assertEqual(installed, ["bbs"])
            self.assertEqual(skipped, ["quick-deals"])
            self.assertFalse((parent / player_mods.installed_folder("quick-deals")).exists())

    def test_find_local_source_priority_and_status_summary(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cache = base / "cache"
            ws = base / "workshop"
            db = make_mods_sqlite(
                base / "Mods.sqlite",
                [
                    (player_mods.REGISTRY["quick-deals"].mod_id,
                     "/Steam/steamapps/workshop/content/289070/2460661464/QuickDeals.modinfo", 0),
                    (player_mods.REGISTRY["extended-policy-cards"].mod_id,
                     "/Steam/steamapps/workshop/content/289070/2266952591/EPC.modinfo", 0),
                ],
            )
            # Workshop item on disk (not subscribed/enabled in Mods.sqlite)
            write_fake_mod(ws / str(player_mods.REGISTRY["detailed-map-tacks"].workshop_id),
                           player_mods.REGISTRY["detailed-map-tacks"].mod_id, "DMT")
            # Subscribed mod detected via Mods.sqlite GUID
            write_fake_mod(cache / "extended-policy-cards",
                           player_mods.REGISTRY["extended-policy-cards"].mod_id, "EPC")
            # Cached mod
            write_fake_mod(cache / "bbs", player_mods.BBS_MOD.mod_id, "BBS")

            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}):
                summary = player_mods.status_summary(
                    ["quick-deals", "detailed-map-tacks", "extended-policy-cards", "bbs", "better-trade-screen"],
                    workshop_dirs=[ws], mods_db=db,
                )
        self.assertEqual(summary["total"], 5)
        self.assertEqual(summary["ready"], 4)
        self.assertEqual(summary["missing"], 1)
        self.assertEqual(summary["items"]["quick-deals"]["state"], "subscribed")
        self.assertEqual(summary["items"]["detailed-map-tacks"]["state"], "workshop")
        self.assertEqual(summary["items"]["extended-policy-cards"]["state"], "subscribed")
        self.assertEqual(summary["items"]["bbs"]["state"], "cached")
        self.assertEqual(summary["items"]["better-trade-screen"]["state"], "missing")


class FetchAndSyncTest(unittest.TestCase):
    def test_ensure_fetched_batches_missing_items_extracts_zip_and_checks_mod_id(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cache = base / "cache"
            dl = base / "downloads"
            # Folder payload for quick-deals
            qd_dir = write_fake_mod(dl / "qd", player_mods.REGISTRY["quick-deals"].mod_id, "QD")
            # Zip payload for bbs
            bbs_zip = dl / "bbs.zip"
            dl.mkdir(parents=True, exist_ok=True)
            with zipfile.ZipFile(bbs_zip, "w") as archive:
                archive.writestr(
                    "BBS.modinfo",
                    f'<Mod id="{player_mods.BBS_MOD.mod_id}"><Properties><Name>BBS</Name></Properties></Mod>',
                )
            # Wrong ModId for better-trade-screen
            wrong_dir = write_fake_mod(dl / "wrong", "00000000-0000-0000-0000-000000000000", "Wrong")
            # Already cached detailed-map-tacks (must not be requested from Steam)
            write_fake_mod(cache / "detailed-map-tacks",
                           player_mods.REGISTRY["detailed-map-tacks"].mod_id, "DMT")

            asked: list[list[int]] = []

            def fake_downloader(item_ids, **_kwargs):
                asked.append(list(item_ids))
                return {
                    player_mods.REGISTRY["quick-deals"].workshop_id: {"folder": str(qd_dir)},
                    player_mods.BBS_MOD.workshop_id: {"folder": str(bbs_zip)},
                    player_mods.REGISTRY["better-trade-screen"].workshop_id: {"folder": str(wrong_dir)},
                }

            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}):
                ready, errors = player_mods.ensure_fetched(
                    ["detailed-map-tacks", "quick-deals", "bbs", "better-trade-screen"],
                    downloader=fake_downloader,
                    workshop_dirs=[base / "no-ws"],
                    mods_db=base / "no-db.sqlite",
                )
                self.assertEqual(asked, [[
                    player_mods.REGISTRY["quick-deals"].workshop_id,
                    player_mods.BBS_MOD.workshop_id,
                    player_mods.REGISTRY["better-trade-screen"].workshop_id,
                ]])
                self.assertEqual(ready, ["detailed-map-tacks", "quick-deals", "bbs"])
                self.assertIn("better-trade-screen", errors)
                self.assertIn("unexpected ModId", errors["better-trade-screen"])
                self.assertTrue((cache / "quick-deals" / "qd.modinfo").is_file())
                self.assertTrue((cache / "bbs" / "BBS.modinfo").is_file())

    def test_ensure_fetched_rejects_zip_path_traversal_and_handles_offline_steam(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cache = base / "cache"
            bad_zip = base / "bad.zip"
            with zipfile.ZipFile(bad_zip, "w") as archive:
                archive.writestr("../escape.txt", "nope")

            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}):
                ready, errors = player_mods.ensure_fetched(
                    ["bbs"],
                    downloader=lambda ids, **_kw: {ids[0]: {"folder": str(bad_zip)}},
                    workshop_dirs=[base / "no-ws"],
                    mods_db=base / "no-db.sqlite",
                )
                self.assertEqual(ready, [])
                self.assertIn("unsafe path", errors["bbs"])

                def offline(_ids, **_kw):
                    raise RuntimeError("SteamAPI_Init failed")

                ready2, errors2 = player_mods.ensure_fetched(
                    ["quick-deals", "bbs"],
                    downloader=offline,
                    workshop_dirs=[base / "no-ws"],
                    mods_db=base / "no-db.sqlite",
                )
                self.assertEqual(ready2, [])
                self.assertIn("SteamAPI_Init failed", errors2["quick-deals"])
                self.assertIn("SteamAPI_Init failed", errors2["bbs"])

    def test_sync_installs_skips_subscribed_is_idempotent_and_uninstalls_cleanly(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            cache = base / "cache"
            parent = base / "Mods"
            parent.mkdir()
            (parent / "UnrelatedPlayerMod").mkdir()
            (parent / "UnrelatedPlayerMod" / "keep.txt").write_text("keep")

            write_fake_mod(cache / "quick-deals", player_mods.REGISTRY["quick-deals"].mod_id,
                           "Quick Deals", enabled="0")
            write_fake_mod(cache / "bbs", player_mods.BBS_MOD.mod_id, "BBS")
            db = make_mods_sqlite(
                base / "Mods.sqlite",
                [(player_mods.REGISTRY["quick-deals"].mod_id,
                  "/Steam/steamapps/workshop/content/289070/2460661464/QuickDeals.modinfo", 0)],
            )

            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}):
                changed, installed, subscribed = player_mods.sync(
                    parent, ["quick-deals", "bbs"], workshop_dirs=[base / "no-ws"], mods_db=db)
                self.assertTrue(changed)
                self.assertEqual(installed, ["bbs"])
                self.assertEqual(subscribed, ["quick-deals"])
                bbs_dir = parent / player_mods.installed_folder("bbs")
                self.assertTrue(bbs_dir.is_dir())
                self.assertFalse((parent / player_mods.installed_folder("quick-deals")).exists(),
                                 "subscribed Workshop mod is never duplicated")
                modinfo = player_mods.find_modinfo(bbs_dir)
                self.assertIsNotNone(modinfo)
                self.assertIn("<EnabledByDefault>1</EnabledByDefault>", modinfo.read_text())

                # Second sync with same selection is a no-op
                changed2, installed2, subscribed2 = player_mods.sync(
                    parent, ["quick-deals", "bbs"], workshop_dirs=[base / "no-ws"], mods_db=db)
                self.assertFalse(changed2)
                self.assertEqual(installed2, ["bbs"])
                self.assertEqual(subscribed2, ["quick-deals"])

                # Dropping BBS removes CivvisMod_Bbs and keeps unrelated player mods
                changed3, installed3, _ = player_mods.sync(
                    parent, ["quick-deals"], workshop_dirs=[base / "no-ws"], mods_db=db)
                self.assertTrue(changed3)
                self.assertEqual(installed3, [])
                self.assertFalse(bbs_dir.exists())
                self.assertTrue((parent / "UnrelatedPlayerMod" / "keep.txt").is_file())

                # Re-install without skip_subscribed and test uninstall()
                player_mods.sync(parent, ["bbs"], skip_subscribed=False,
                                 workshop_dirs=[base / "no-ws"], mods_db=db)
                self.assertEqual(player_mods.installed_names(parent), ["bbs"])
                self.assertTrue(player_mods.uninstall(parent))
                self.assertFalse(player_mods.uninstall(parent))
                self.assertEqual(player_mods.installed_names(parent), [])
                self.assertTrue((parent / "UnrelatedPlayerMod" / "keep.txt").is_file())

    def test_install_refuses_player_mods_on_unattended_runs(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            base = Path(tmp)
            (base / "Assets" / "DLC").mkdir(parents=True)
            with mock.patch.object(modinstall.env, "assets_dir", return_value=base / "Assets"), \
                    mock.patch.object(modinstall.env, "scanned_user_mods_dir", return_value=None):
                with self.assertRaisesRegex(SystemExit, "person-facing Hot Seat"):
                    modinstall.install({"Hotseat": False, "PlayerMods": ["quick-deals"]},
                                       drop_index=False)


class CliTest(unittest.TestCase):
    def test_status_and_fetch_cli(self) -> None:
        with tempfile.TemporaryDirectory() as tmp:
            cache = Path(tmp) / "cache"
            write_fake_mod(cache / "bbs", player_mods.BBS_MOD.mod_id, "BBS")
            buf = io.StringIO()
            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}), \
                    mock.patch.object(player_mods, "workshop_content_dirs", return_value=[Path(tmp) / "none"]), \
                    mock.patch.object(player_mods, "subscribed_workshop_mod_ids", return_value=set()), \
                    redirect_stdout(buf):
                rc = player_mods.main(["status"])
            self.assertEqual(rc, 0)
            self.assertIn("bbs", buf.getvalue())
            self.assertIn("ready: 1/8", buf.getvalue())

            buf2 = io.StringIO()
            with mock.patch.dict("os.environ", {player_mods.HOME_ENV: str(cache)}), \
                    mock.patch.object(player_mods, "workshop_content_dirs", return_value=[Path(tmp) / "none"]), \
                    mock.patch.object(player_mods, "subscribed_workshop_mod_ids", return_value=set()), \
                    redirect_stdout(buf2):
                rc2 = player_mods.main(["fetch", "--bbs"])
            self.assertEqual(rc2, 0)
            self.assertIn("ready: Better Balanced Starts (BBS) (bbs)", buf2.getvalue())


if __name__ == "__main__":
    unittest.main()
