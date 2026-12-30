"""Round 4 install & manifest compatibility tests (MPH MainMenu.xml, HD LoadOrder, Solo backfill, Sukritact)."""
from __future__ import annotations

import tempfile
import unittest
import xml.etree.ElementTree as ET
from pathlib import Path
from unittest.mock import patch

from civ6_control import install, player_mods


class TestR4InstallCompat(unittest.TestCase):
    STOCK_MENU = (
        b"-- shipped\r\nfunction OnHotSeat()\r\nend\r\nfunction OnShow()\r\nend\r\n"
        b"function Initialize()\r\n\tContextPtr:SetShowHandler( OnShow );\r\nend\r\n"
        b"Initialize();\r\n"
    )

    def test_front_lobby_pairs_matching_mainmenu_xml_above_mph_loadorder(self) -> None:
        config = {
            "RequireHarness": True,
            "HarnessRun": "r4",
            "FrontLobby": True,
            "FrontLobbyAt": 1_700_000_000,
            "Hotseat": True,
            "HotseatSeats": [1, 2],
            "HotseatHumanSeats": [0],
            "RunTag": "r4",
        }
        with tempfile.TemporaryDirectory() as src_dir, tempfile.TemporaryDirectory() as out_dir:
            menu_lua = Path(src_dir) / "MainMenu.lua"
            menu_xml = Path(src_dir) / "MainMenu.xml"
            menu_lua.write_bytes(self.STOCK_MENU)
            menu_xml.write_bytes(b"<Context><Button ID='ChallengeLButton'/></Context>")
            with patch.object(install, "stock_front_menu", return_value=menu_lua), \
                 patch.object(install, "check_syntax", return_value=None):
                install._write_mod(Path(out_dir), config)
            self.assertTrue((Path(out_dir) / "MainMenu.lua").is_file())
            self.assertTrue((Path(out_dir) / "MainMenu.xml").is_file())
            tree = ET.fromstring((Path(out_dir) / "CivvisControl.modinfo").read_text(encoding="utf-8"))
            front = tree.find("./FrontEndActions/ImportFiles[@id='CivvisControlFrontLobby']")
            self.assertIsNotNone(front)
            self.assertGreater(int(front.findtext("./Properties/LoadOrder")), 9999)
            files = [f.text for f in front.findall("./File")]
            self.assertIn("MainMenu.lua", files)
            self.assertIn("MainMenu.xml", files)

    def test_solo_modinfo_includes_late_backfill_above_rhai(self) -> None:
        config = {"SoloSeats": [1, 2], "RunTag": "r4-solo", "Play": True, "CivvisDecides": True}
        with tempfile.TemporaryDirectory() as out_dir:
            with patch.object(install, "check_syntax", return_value=None):
                install._write_mod(Path(out_dir), config)
            backfill_file = Path(out_dir) / "CivvisControlSoloBackfill.sql"
            self.assertTrue(backfill_file.is_file())
            sql = backfill_file.read_text(encoding="utf-8")
            self.assertIn("CIVVIS_CONTROL_ENGINE_SEAT_PLANS", sql)
            self.assertIn("NOT EXISTS", sql)
            tree = ET.fromstring((Path(out_dir) / "CivvisControl.modinfo").read_text(encoding="utf-8"))
            act = tree.find("./InGameActions/UpdateDatabase[@id='CivvisControlSoloBackfill']")
            self.assertIsNotNone(act)
            self.assertGreater(int(act.findtext("./Properties/LoadOrder")), 100000)

    def test_manual_sukritact_preserves_city_banner_and_wonder_popup(self) -> None:
        config = {
            "RequireHarness": True,
            "HarnessRun": "r4-suk",
            "Hotseat": True,
            "HotseatSeats": [1],
            "HotseatHumanSeats": [0],
            "HotseatCover": True,
            "HotseatSeeThrough": True,
            "RunTag": "r4-suk",
        }
        with tempfile.TemporaryDirectory() as out_dir:
            with patch.object(player_mods, "subscribed_workshop_mod_ids", return_value=set()), \
                 patch.object(player_mods, "manual_installed_mod_ids", return_value={install.SUKRITACT_MOD_ID.upper()}), \
                 patch.object(install, "check_syntax", return_value=None):
                install._write_mod(Path(out_dir), config)
            tree = ET.fromstring((Path(out_dir) / "CivvisControl.modinfo").read_text(encoding="utf-8"))
            cb = tree.find("./InGameActions/ReplaceUIScript[@id='CivvisHotseatViewCityBannerManager']")
            wb = tree.find("./InGameActions/ReplaceUIScript[@id='CivvisControlAutoCloseWonderBuilt']")
            wvi = tree.find("./InGameActions/ReplaceUIScript[@id='CivvisHotseatViewWorldViewIconsManager']")
            self.assertIsNone(cb.findtext("./Properties/LoadOrder"))
            self.assertIsNone(wb.findtext("./Properties/LoadOrder"))
            self.assertGreater(int(wvi.findtext("./Properties/LoadOrder")), 150000)


if __name__ == "__main__":
    unittest.main()
